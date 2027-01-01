// The browser bridge: a tfii provider session (section 5) carried over the
// native messaging port, which the native host relays to the daemon
// (section 10, WD14). It says hello, sends a snapshot of every window and
// tab once welcomed and given both the native host's settings from the
// configuration file and the extension's own, then the changes as the
// browser reports them, gathered over a short interval, and focuses a window
// or tab when the daemon asks. A change of either settings re-judges every
// window and tab at once.
// It corrects its copy of the browser by a periodic resync, reconnects after
// a growing wait when the host goes, and checks every message it sends or
// receives against the schema. Every failure is logged (datum 0.15).

import type { BrowserApi, ExtensionPort, NativePort } from "./browser-api.js";
import { identifyBrowser, type BrowserIdentity } from "./browser-identity.js";
import { BrowserMirror, parseLocalId } from "./browser-mirror.js";
import {
  defaultBridgeSettings,
  isSettingsMessage,
  readSettingsMessage,
  rulePositionsText,
  type BridgeSettings,
} from "./bridge-settings.js";
import {
  readStoredSettings,
  settingsTogether,
  storedSettingsKey,
  type StoredSettingsReading,
} from "./extension-settings.js";
import { isFileSettingsPort, type FileSettingsReport } from "./file-settings-channel.js";
import { bridgeValues } from "./generated/bridge-values.js";
import type {
  FocusOutcome,
  HelloParams,
  LocalId,
  Notification,
  ProvidedThing,
  ProviderStatus,
  Request,
  Response,
} from "./generated/protocol.js";
import { protocolVersion } from "./generated/protocol.js";
import { validateNotification, validateRequest, validateResponse } from "./generated/protocol-validators.js";
import { changesMessageMaximumChanges, divideForMessages, snapshotPartMaximumThings, thingChanges } from "./thing-changes.js";

/** Timers, injected so the tests move time by hand. */
export interface Scheduler {
  schedule(callback: () => void, milliseconds: number): unknown;
  cancel(timer: unknown): void;
}

export interface BridgeLog {
  error(...values: unknown[]): void;
  warn(...values: unknown[]): void;
  info(...values: unknown[]): void;
}

export interface BridgeEnvironment {
  readonly api: BrowserApi;
  readonly scheduler: Scheduler;
  readonly log: BridgeLog;
  /** The brands of a Chromium browser's user agent data; empty in Firefox. */
  readonly userAgentBrands: readonly string[];
}

export const bridgeTimings = {
  /** Changes within this interval go in one message (section 10). */
  changeCoalescingMilliseconds: 250,
  /** Below the daemon's own focus wait, so a late browser still gets an answer through. */
  focusAnswerDeadlineMilliseconds: bridgeValues.focusAnswerDeadlineMilliseconds,
  firstReconnectWaitMilliseconds: 1_000,
  longestReconnectWaitMilliseconds: 60_000,
  resyncIntervalMilliseconds: 60_000,
  /** How long the bridge waits for the daemon's answer to its hello. */
  welcomeDeadlineMilliseconds: bridgeValues.welcomeDeadlineMilliseconds,
  /**
   * How long a session waits for the native host's settings before it
   * reports with the last settings it knows, the defaults if none: a host
   * from before the configuration file sends none. The host sends them as
   * it starts, so a current host is never this slow. The extension's own
   * settings have as long; without them nothing is reported but that.
   */
  settingsDeadlineMilliseconds: 2_000,
  /** A session still open this long after its snapshot was accepted by the daemon. */
  sessionAcceptedAfterMilliseconds: 5_000,
  /**
   * Sessions in a row ending soon after their snapshot, after which the
   * bridge reports itself degraded. One the daemon never welcomed sent no
   * snapshot, so it says nothing of this: the daemon was only away.
   */
  failedSessionsBeforeDegraded: 3,
  /** How long a degraded session runs before the bridge tries a full session again. */
  degradedRetryMilliseconds: 600_000,
} as const;

const helloRequestId = 1;

/**
 * The minor version of protocol major 0 that added a Thing's position
 * (specification revision 29). A session sends positions only once the
 * daemon answered its hello at this minor version or later, since a peer
 * never sends anything newer than the version both speak.
 */
const positionSinceProtocolMinor = 3;
const logPrefix = "tfii browser bridge:";

type SessionStage = "awaiting-welcome" | "welcomed";

interface Session {
  readonly port: NativePort;
  stage: SessionStage;
  ended: boolean;
  /** Open long enough after its snapshot that the daemon took it. */
  accepted: boolean;
  /** Reporting itself degraded, with no Things, after sessions kept failing. */
  degraded: boolean;
  /** The native host's settings arrived, or the wait for them ended. */
  settingsSettled: boolean;
  /** The snapshot, or the degraded session's empty one, has been sent. */
  snapshotSent: boolean;
  /** The status last sent in this session, as JSON. */
  sentStatus: string | undefined;
  /** The Things the daemon has, as last sent in this session. */
  sentThings: Map<LocalId, ProvidedThing>;
  /** The daemon answered at a protocol version with positions, so tabs carry them. */
  sendsPositions: boolean;
  /** The welcome deadline, the acceptance wait and the degraded retry. */
  readonly timers: unknown[];
}

/** What a thrown value is, without its message, which may quote a page. */
function failureKind(reason: unknown): string {
  return reason instanceof Error ? reason.name : typeof reason;
}

class BrowserBridge {
  private readonly mirror: BrowserMirror;
  private identity: BrowserIdentity | undefined;
  private session: Session | undefined;
  private reconnectWaitMilliseconds: number = bridgeTimings.firstReconnectWaitMilliseconds;
  /** Sessions in a row that ended before the daemon took their snapshot. */
  private failedSessionsInARow = 0;
  /** The count of tabs left out as unknowable, as last logged. */
  private unknowableTabsLogged = 0;
  private flushTimer: unknown;
  private reconnectTimer: unknown;
  /** When a full session is tried again, while the bridge reports itself degraded. */
  private degradedRetryTimer: unknown;
  /** Why the configuration file is refused, as the native host last said. */
  private configurationProblem: string | undefined;
  /** Why the native host's last settings message was refused, if it was. */
  private settingsProblem: string | undefined;
  /**
   * Whether the bridge holds settings a native host sent as good. A later
   * message beside the reason the file is refused never replaces them.
   */
  private hasGoodSettings = false;
  /** The configuration file's settings in force, the defaults until a host sends any. */
  private fileSettings: BridgeSettings = defaultBridgeSettings;
  /** Whether a host's settings were refused with no good ones held, so nothing may be reported. */
  private fileSettingsMissing = false;
  /** The extension's own settings as last read; none until the storage answers. */
  private ownSettings: StoredSettingsReading | undefined;
  /** Counts the reads and changes of the storage, so an answer older than a change is dropped. */
  private ownSettingsTurn = 0;
  /** The open options pages, each told the file's settings. */
  private readonly optionsPorts = new Set<ExtensionPort>();
  /** Rules held that are not likely to be a site's host, each probably matching nothing. */
  private doubtfulRulePositions: readonly number[] = [];

  constructor(private readonly environment: BridgeEnvironment) {
    this.mirror = new BrowserMirror();
  }

  /** Adds every listener at once, before any wait, as a service worker must. */
  start(): void {
    this.addBrowserListeners();
    this.readOwnSettings();
    this.scheduleResync();
    void this.connect();
  }

  private get api(): BrowserApi {
    return this.environment.api;
  }

  private get log(): BridgeLog {
    return this.environment.log;
  }

  private addBrowserListeners(): void {
    const { runtime, storage, tabs, windows } = this.api;
    storage.onChanged.addListener((changes, areaName) => {
      const change = areaName === "local" ? changes[storedSettingsKey] : undefined;
      if (change !== undefined) {
        this.ownSettingsTurn += 1;
        this.takeOwnSettings(
          readStoredSettings(change.newValue === undefined ? {} : { [storedSettingsKey]: change.newValue }),
        );
      }
    });
    runtime.onConnect.addListener((port) => {
      this.optionsPageOpened(port);
    });
    tabs.onCreated.addListener((tab) => {
      this.mirror.tabCreated(tab);
      this.changed();
    });
    tabs.onUpdated.addListener((_tabId, _changeInfo, tab) => {
      this.mirror.tabChanged(tab);
      this.changed();
    });
    // A move shifts the places, and so the positions, of the tabs between.
    tabs.onMoved.addListener((tabId, moveInfo) => {
      this.mirror.tabMoved(tabId, moveInfo);
      this.changed();
    });
    tabs.onDetached.addListener((tabId, detachInfo) => {
      this.mirror.tabDetached(tabId, detachInfo);
      this.changed();
    });
    tabs.onAttached.addListener((tabId, attachInfo) => {
      this.mirror.tabAttached(tabId, attachInfo.newWindowId, attachInfo.newPosition);
      this.changed();
      this.refreshTab(tabId);
    });
    tabs.onActivated.addListener((activeInfo) => {
      this.mirror.tabActivated(activeInfo.tabId, activeInfo.windowId);
      this.changed();
    });
    tabs.onRemoved.addListener((tabId) => {
      this.mirror.tabClosed(tabId);
      this.changed();
    });
    tabs.onReplaced.addListener((addedTabId, removedTabId) => {
      this.mirror.tabReplaced(removedTabId);
      this.changed();
      this.refreshTab(addedTabId);
    });
    windows.onCreated.addListener((window) => {
      this.mirror.windowOpened(window);
      this.changed();
    });
    windows.onRemoved.addListener((windowId) => {
      this.mirror.windowClosed(windowId);
      this.changed();
    });
  }

  /** Reads one tab again; a tab that has gone meanwhile is left to its own event. */
  private refreshTab(tabId: number): void {
    this.api.tabs.get(tabId).then(
      (tab) => {
        this.mirror.tabChanged(tab);
        this.changed();
      },
      (reason: unknown) => {
        this.log.info(`${logPrefix} a tab went before it could be read again`, tabId, failureKind(reason));
      },
    );
  }

  private async browserIdentity(): Promise<BrowserIdentity> {
    if (this.identity === undefined) {
      const platform = await this.api.runtime.getPlatformInfo();
      const geckoInfo = this.api.runtime.getBrowserInfo === undefined ? undefined : await this.api.runtime.getBrowserInfo();
      this.identity = identifyBrowser({
        operatingSystem: platform.os,
        geckoBrowserName: geckoInfo?.name,
        userAgentBrands: this.environment.userAgentBrands,
      });
    }
    return this.identity;
  }

  private async resync(): Promise<void> {
    this.mirror.replaceAll(await this.api.windows.getAll({ populate: true }));
  }

  /** Reads the extension's own settings; a change heard meanwhile is newer than the answer. */
  private readOwnSettings(): void {
    this.ownSettingsTurn += 1;
    const turn = this.ownSettingsTurn;
    const take = (reading: StoredSettingsReading): void => {
      if (turn === this.ownSettingsTurn) {
        this.takeOwnSettings(reading);
      }
    };
    this.api.storage.local.get(storedSettingsKey).then(
      (stored) => {
        take(readStoredSettings(stored));
      },
      () => {
        take({ kind: "refused", reason: "the browser could not read its storage" });
      },
    );
  }

  /**
   * The extension's own settings, applied at once beside the file's. Ones
   * that cannot be read withhold every window and tab: what they left out
   * is not known.
   */
  private takeOwnSettings(reading: StoredSettingsReading): void {
    const earlier = this.ownSettings;
    this.ownSettings = reading;
    if (reading.kind === "refused" && (earlier?.kind !== "refused" || earlier.reason !== reading.reason)) {
      this.log.error(
        `${logPrefix} the extension's own settings cannot be read; no window or tab is reported until they are mended`,
        reading.reason,
      );
    }
    this.settingsChanged();
  }

  /**
   * Judges every window and tab by the settings now in force, those of the
   * extension and of the file together. A session already reporting sends
   * what changed straight away; one not yet reporting may now begin.
   */
  private settingsChanged(): void {
    if (this.ownSettings?.kind !== "settings" || this.fileSettingsMissing) {
      this.mirror.withholdAll();
    } else {
      this.mirror.applySettings(settingsTogether(this.ownSettings.settings, this.fileSettings));
    }
    const session = this.session;
    if (session === undefined) {
      return;
    }
    if (session.snapshotSent) {
      this.flush();
      this.sendStatusIfChanged(session);
    } else {
      this.reportWhenReady(session);
    }
  }

  /** Tells an options page the file's settings, now and at each change; any other caller is refused. */
  private optionsPageOpened(port: ExtensionPort): void {
    if (!isFileSettingsPort(port, this.api.runtime)) {
      this.log.warn(`${logPrefix} a connection that is not the options page's was refused`);
      port.disconnect();
      return;
    }
    this.optionsPorts.add(port);
    port.onDisconnect.addListener(() => {
      this.optionsPorts.delete(port);
    });
    this.tellOptionsPage(port);
  }

  private tellOptionsPage(port: ExtensionPort): void {
    try {
      port.postMessage(this.fileSettingsReport());
    } catch (reason: unknown) {
      this.log.info(`${logPrefix} an options page had already closed`, failureKind(reason));
      this.optionsPorts.delete(port);
    }
  }

  private fileSettingsReport(): FileSettingsReport {
    if (this.hasGoodSettings) {
      const fileRefused = this.configurationProblem !== undefined || this.settingsProblem !== undefined;
      return { state: "known", settings: this.fileSettings, fileRefused };
    }
    return { state: this.fileSettingsMissing ? "none-good" : "unknown" };
  }

  private scheduleResync(): void {
    this.environment.scheduler.schedule(() => {
      if (this.ownSettings?.kind === "refused") {
        this.readOwnSettings();
      }
      this.resync().then(
        () => {
          this.flush();
        },
        (reason: unknown) => {
          this.log.error(`${logPrefix} the windows could not be read for a resync`, failureKind(reason));
        },
      );
      this.scheduleResync();
    }, bridgeTimings.resyncIntervalMilliseconds);
  }

  private async connect(): Promise<void> {
    this.reconnectTimer = undefined;
    let identity: BrowserIdentity;
    try {
      identity = await this.browserIdentity();
      await this.resync();
    } catch (reason: unknown) {
      this.log.error(`${logPrefix} the browser could not be read`, failureKind(reason));
      this.scheduleReconnect();
      return;
    }
    let port: NativePort;
    try {
      port = this.api.runtime.connectNative(bridgeValues.nativeHostName);
    } catch (reason: unknown) {
      this.log.error(`${logPrefix} the native host could not be started`, failureKind(reason));
      this.scheduleReconnect();
      return;
    }
    const session: Session = {
      port,
      stage: "awaiting-welcome",
      ended: false,
      accepted: false,
      degraded: false,
      settingsSettled: false,
      snapshotSent: false,
      sentStatus: undefined,
      sentThings: new Map(),
      sendsPositions: false,
      timers: [],
    };
    this.session = session;
    port.onMessage.addListener((message) => {
      this.received(session, message);
    });
    port.onDisconnect.addListener(() => {
      if (!session.ended) {
        this.log.warn(`${logPrefix} the native host went`, this.api.runtime.lastError?.message ?? "with no reason given");
        this.endSession(session, "reconnect");
      }
    });
    const hello: HelloParams = {
      role: "provider",
      protocol: { major: protocolVersion.major, minor: protocolVersion.minor },
      provider_id: bridgeValues.providerId,
      display_name: bridgeValues.providerDisplayName,
      instance_label: identity.instanceLabel,
      kinds: [
        { kind: bridgeValues.windowKind, continuity: "session", display_name: bridgeValues.windowKindDisplayName },
        { kind: bridgeValues.tabKind, continuity: "session", display_name: bridgeValues.tabKindDisplayName },
      ],
      can_focus: true,
    };
    this.send(session, { jsonrpc: "2.0", id: helloRequestId, method: "hello", params: hello });
    this.scheduleFor(session, bridgeTimings.settingsDeadlineMilliseconds, () => {
      if (!session.settingsSettled) {
        this.log.warn(`${logPrefix} the native host sent no settings in time; reporting by the last settings known`);
        session.settingsSettled = true;
        this.reportWhenReady(session);
      }
      if (this.ownSettings === undefined) {
        // An answer that still comes is taken in its place.
        this.takeOwnSettings({ kind: "refused", reason: "the browser has not answered for its storage" });
      }
    });
    this.scheduleFor(session, bridgeTimings.welcomeDeadlineMilliseconds, () => {
      if (session.stage === "awaiting-welcome") {
        this.log.warn(`${logPrefix} no welcome came within the welcome deadline`);
        this.endSession(session, "reconnect");
      }
    });
  }

  /** A timer that belongs to a session and is cancelled when it ends. */
  private scheduleFor(session: Session, milliseconds: number, callback: () => void): void {
    session.timers.push(
      this.environment.scheduler.schedule(() => {
        if (!session.ended) {
          callback();
        }
      }, milliseconds),
    );
  }

  /** Ends a session; the host is told nothing more, and the next is tried after a wait. */
  private endSession(session: Session, next: "reconnect" | "wait-longest"): void {
    if (session.ended) {
      return;
    }
    session.ended = true;
    if (this.session === session) {
      this.session = undefined;
    }
    for (const timer of session.timers) {
      this.environment.scheduler.cancel(timer);
    }
    if (session.snapshotSent && !session.accepted) {
      this.failedSessionsInARow += 1;
    }
    try {
      session.port.disconnect();
    } catch (reason: unknown) {
      this.log.info(`${logPrefix} the port was already closed`, failureKind(reason));
    }
    if (next === "wait-longest") {
      this.reconnectWaitMilliseconds = bridgeTimings.longestReconnectWaitMilliseconds;
    }
    this.scheduleReconnect();
  }

  private scheduleReconnect(): void {
    if (this.reconnectTimer !== undefined) {
      return;
    }
    const wait = this.reconnectWaitMilliseconds;
    this.reconnectWaitMilliseconds = Math.min(wait * 2, bridgeTimings.longestReconnectWaitMilliseconds);
    this.reconnectTimer = this.environment.scheduler.schedule(() => {
      void this.connect();
    }, wait);
  }

  private send(session: Session, message: Request | Notification | Response): boolean {
    if (session.ended) {
      return false;
    }
    const valid = validateRequest(message) || validateNotification(message) || validateResponse(message);
    if (!valid) {
      // A message the schema refuses is a fault in the bridge; the daemon
      // would end the session for it, so the bridge ends it first.
      const reasons = [validateRequest, validateNotification, validateResponse]
        .flatMap((validator) => validator.errors ?? [])
        .map((error) => `${error.instancePath} ${error.keyword}`);
      this.log.error(`${logPrefix} an outgoing message breaks the schema`, reasons);
      this.endSession(session, "reconnect");
      return false;
    }
    try {
      session.port.postMessage(message);
      return true;
    } catch (reason: unknown) {
      this.log.error(`${logPrefix} a message could not be sent to the native host`, failureKind(reason));
      this.endSession(session, "reconnect");
      return false;
    }
  }

  private received(session: Session, message: unknown): void {
    if (session.ended) {
      return;
    }
    if (isSettingsMessage(message)) {
      this.receivedSettings(session, message);
    } else if (session.stage === "awaiting-welcome") {
      this.receivedHelloAnswer(session, message);
    } else if (validateRequest(message) && message.method === "provider.focus") {
      void this.focus(session, message.id, message.params.local_id);
    } else {
      this.log.error(`${logPrefix} the native host sent a message a provider does not expect`);
      this.endSession(session, "reconnect");
    }
  }

  private receivedHelloAnswer(session: Session, message: unknown): void {
    if (!validateResponse(message) || message.id !== helloRequestId) {
      this.log.error(`${logPrefix} the native host answered the hello with something else`);
      this.endSession(session, "reconnect");
      return;
    }
    if ("error" in message) {
      this.log.error(`${logPrefix} the daemon refused the session`, message.error.data?.reason ?? "no reason given");
      this.endSession(session, "wait-longest");
      return;
    }
    const { result } = message;
    if (result.method !== "hello" || result.session.role !== "provider") {
      this.log.error(`${logPrefix} the hello was answered as something other than a provider hello`);
      this.endSession(session, "reconnect");
      return;
    }
    session.stage = "welcomed";
    session.sendsPositions = result.protocol.major === 0 && result.protocol.minor >= positionSinceProtocolMinor;
    this.log.info(`${logPrefix} session open, epoch`, result.session.epoch);
    this.reportWhenReady(session);
  }

  /**
   * The settings from the configuration file, which the native host sends
   * as it starts and again on each change. They are applied to every
   * window and tab at once, beside the extension's own, which they can add
   * to and never loosen. Settings
   * the bridge cannot read leave the last ones in force, and so does the
   * reason a file is refused: the last good settings it comes with are
   * taken only by a bridge holding none, so a new native host whose file
   * is broken never undoes the rules an earlier one sent. A bridge holding
   * none reports no window or tab until good settings come: the file may
   * exclude a site, and which one cannot be read.
   */
  private receivedSettings(session: Session, message: unknown): void {
    const reading = readSettingsMessage(message);
    if (reading.kind === "settings") {
      const takesSettings = reading.configurationProblem === undefined || !this.hasGoodSettings;
      if (reading.settings !== undefined && takesSettings) {
        this.fileSettings = reading.settings;
        this.hasGoodSettings = true;
        this.doubtfulRulePositions = reading.doubtfulRulePositions;
        if (reading.doubtfulRulePositions.length > 0) {
          this.log.warn(
            `${logPrefix} excluded_url_hosts: ${rulePositionsText(reading.doubtfulRulePositions)} not likely to be the host name of a site, so probably matching nothing`,
          );
        }
      }
      this.settingsProblem = undefined;
      this.configurationProblem = reading.configurationProblem;
      if (reading.configurationProblem !== undefined) {
        this.log.warn(`${logPrefix} the configuration file is refused; ${this.settingsInForce()}`, reading.configurationProblem);
      }
    } else if (reading.kind === "unsupported-version") {
      this.settingsProblem = `The native host's settings are of a version this extension does not read, so ${this.settingsInForce()}`;
      this.log.warn(`${logPrefix} the native host's settings are of a version this extension does not read`);
    } else {
      this.settingsProblem = `The native host's settings were refused, so ${this.settingsInForce()}: ${reading.reason}`;
      this.log.error(`${logPrefix} the native host's settings were refused`, reading.reason);
    }
    this.fileSettingsMissing = !this.hasGoodSettings;
    session.settingsSettled = true;
    this.settingsChanged();
    for (const port of this.optionsPorts) {
      this.tellOptionsPage(port);
    }
  }

  /** What the bridge does while the file or the host's settings are refused. */
  private settingsInForce(): string {
    return this.hasGoodSettings ? "the last good settings stay" : "no window or tab is reported until it is mended";
  }

  /** Sends the first report once the session is welcomed and the settings are known, and never before. */
  private reportWhenReady(session: Session): void {
    const settingsKnown = session.settingsSettled && this.ownSettings !== undefined;
    if (session.ended || session.stage !== "welcomed" || !settingsKnown || session.snapshotSent) {
      return;
    }
    session.snapshotSent = true;
    // The welcome alone does not show the daemon took the snapshot: a
    // snapshot it cannot read ends the session at once. A session still
    // open a while after its snapshot is counted a success.
    this.scheduleFor(session, bridgeTimings.sessionAcceptedAfterMilliseconds, () => {
      session.accepted = true;
      this.reconnectWaitMilliseconds = bridgeTimings.firstReconnectWaitMilliseconds;
      if (!session.degraded) {
        this.failedSessionsInARow = 0;
      }
    });
    if (this.failedSessionsInARow >= bridgeTimings.failedSessionsBeforeDegraded) {
      this.sendDegradedSession(session);
    } else {
      this.sendSnapshot(session);
    }
  }

  /** Healthy, or degraded while the extension's own settings, the configuration file or the host's settings are refused. */
  private currentStatus(): ProviderStatus {
    const ownProblem =
      this.ownSettings?.kind === "refused"
        ? `The extension's own settings cannot be read, so no window or tab is reported until they are mended on its options page: ${this.ownSettings.reason}`
        : undefined;
    const configurationProblem =
      this.configurationProblem === undefined
        ? undefined
        : `The configuration file is refused, so ${this.settingsInForce()}: ${this.configurationProblem}`;
    const doubtfulRules =
      this.doubtfulRulePositions.length === 0
        ? undefined
        : `The configuration's excluded_url_hosts: ${rulePositionsText(this.doubtfulRulePositions)} not likely to be the host name of a site, so probably matching nothing`;
    const detail = ownProblem ?? this.settingsProblem ?? configurationProblem ?? doubtfulRules;
    return detail === undefined ? { state: "healthy" } : { state: "degraded", reason: "other", detail };
  }

  /** Sends the status when it differs from the last this session sent. */
  private sendStatusIfChanged(session: Session): void {
    if (session.degraded) {
      return;
    }
    const status = this.currentStatus();
    const key = JSON.stringify(status);
    if (key !== session.sentStatus && this.send(session, { jsonrpc: "2.0", method: "provider.status", params: { status } })) {
      session.sentStatus = key;
    }
  }

  /**
   * After sessions kept ending once their snapshot was sent, an empty
   * snapshot and a degraded status, so the daemon shows the bridge as
   * failing rather than the bridge reconnecting unseen. A full session is
   * tried again later.
   */
  private sendDegradedSession(session: Session): void {
    session.degraded = true;
    this.log.error(
      `${logPrefix} sessions keep ending after their snapshot; reporting degraded with no Things`,
      this.failedSessionsInARow,
    );
    this.send(session, { jsonrpc: "2.0", method: "provider.snapshot", params: { part: 0, last: true, things: [] } });
    const degraded: ProviderStatus = {
      state: "degraded",
      reason: "internal_error",
      detail: "The browser bridge's sessions keep ending after their snapshot",
    };
    this.send(session, { jsonrpc: "2.0", method: "provider.status", params: { status: degraded } });
    // Counted from the first degraded session, whatever becomes of it, so a
    // daemon that restarts meanwhile does not put the full session off.
    this.degradedRetryTimer ??= this.environment.scheduler.schedule(() => {
      this.tryFullSession();
    }, bridgeTimings.degradedRetryMilliseconds);
  }

  /** Lets the next session be a full one, ending a degraded one still open. */
  private tryFullSession(): void {
    this.degradedRetryTimer = undefined;
    // One more failure returns the bridge to degraded.
    this.failedSessionsInARow = bridgeTimings.failedSessionsBeforeDegraded - 1;
    const { session } = this;
    if (session?.degraded === true) {
      session.accepted = true;
      this.reconnectWaitMilliseconds = bridgeTimings.firstReconnectWaitMilliseconds;
      this.endSession(session, "reconnect");
    }
  }

  private sendSnapshot(session: Session): void {
    if (this.identity === undefined) {
      return;
    }
    const things = this.reportedThings(this.identity, session);
    const parts = divideForMessages([...things.values()], snapshotPartMaximumThings);
    for (const [part, partThings] of parts.entries()) {
      const sent = this.send(session, {
        jsonrpc: "2.0",
        method: "provider.snapshot",
        params: { part, last: part === parts.length - 1, things: partThings },
      });
      if (!sent) {
        return;
      }
    }
    session.sentThings = things;
    this.sendStatusIfChanged(session);
  }

  /**
   * The Things to report, counting in the log any tab left out because its
   * URL is wrapped too deep to tell which site it shows.
   */
  private reportedThings(identity: BrowserIdentity, session: Session): Map<LocalId, ProvidedThing> {
    const things = this.mirror.things(identity, session.sendsPositions);
    const unknowable = this.mirror.unknowableTabCount();
    if (unknowable !== this.unknowableTabsLogged) {
      this.unknowableTabsLogged = unknowable;
      if (unknowable > 0) {
        this.log.warn(`${logPrefix} tabs left out, their URL too deeply wrapped to judge`, unknowable);
      }
    }
    return things;
  }

  /** The copy changed: send what changed once the coalescing interval passes. */
  private changed(): void {
    if (this.flushTimer !== undefined) {
      return;
    }
    this.flushTimer = this.environment.scheduler.schedule(() => {
      this.flushTimer = undefined;
      this.flush();
    }, bridgeTimings.changeCoalescingMilliseconds);
  }

  /** Sends the changes since the last message, if a welcomed session is open. */
  private flush(): void {
    const session = this.session;
    if (session?.stage !== "welcomed" || !session.snapshotSent || session.degraded || this.identity === undefined) {
      return;
    }
    const things = this.reportedThings(this.identity, session);
    const changes = thingChanges(session.sentThings, things);
    if (changes.length === 0) {
      return;
    }
    for (const group of divideForMessages(changes, changesMessageMaximumChanges)) {
      if (!this.send(session, { jsonrpc: "2.0", method: "provider.changes", params: { changes: group } })) {
        return;
      }
    }
    session.sentThings = things;
  }

  private async focus(session: Session, requestId: number, localId: LocalId): Promise<void> {
    let answered = false;
    const answer = (outcome: FocusOutcome): void => {
      if (answered) {
        return;
      }
      answered = true;
      this.environment.scheduler.cancel(deadline);
      this.send(session, { jsonrpc: "2.0", id: requestId, result: { method: "provider.focus", outcome } });
    };
    const deadline = this.environment.scheduler.schedule(() => {
      this.log.warn(`${logPrefix} the browser did not focus in time`, localId);
      answer({ result: "failed", reason: "timed_out" });
    }, bridgeTimings.focusAnswerDeadlineMilliseconds);
    answer(await this.focusOutcome(session, localId));
  }

  private async focusOutcome(session: Session, localId: LocalId): Promise<FocusOutcome> {
    const target = parseLocalId(localId);
    // Only what this session has reported can be asked for.
    if (target === undefined || !session.sentThings.has(localId)) {
      return { result: "not_found" };
    }
    try {
      if (target.target === "tab") {
        const windowId = this.mirror.windowOfTab(target.tabId);
        await this.api.tabs.update(target.tabId, { active: true });
        if (windowId !== undefined) {
          await this.api.windows.update(windowId, { focused: true });
        }
      } else {
        await this.api.windows.update(target.windowId, { focused: true });
      }
      return { result: "focused" };
    } catch (reason: unknown) {
      const stillThere = await this.stillExists(target);
      this.log.warn(`${logPrefix} the browser refused to focus`, localId, failureKind(reason));
      return stillThere ? { result: "failed", reason: "other" } : { result: "not_found" };
    }
  }

  private async stillExists(target: NonNullable<ReturnType<typeof parseLocalId>>): Promise<boolean> {
    try {
      if (target.target === "tab") {
        await this.api.tabs.get(target.tabId);
        return true;
      }
      const windows = await this.api.windows.getAll({ populate: true });
      return windows.some((window) => window.id === target.windowId);
    } catch {
      return false;
    }
  }
}

/** Starts the bridge; it runs for as long as the extension does. */
export function startBrowserBridge(environment: BridgeEnvironment): void {
  new BrowserBridge(environment).start();
}
