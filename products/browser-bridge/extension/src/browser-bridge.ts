// The browser bridge: a tfii provider session (section 5) carried over the
// native messaging port, which the native host relays to the daemon
// (section 10, WD14). It says hello, sends a snapshot of every window and
// tab once welcomed, then the changes as the browser reports them, gathered
// over a short interval, and focuses a window or tab when the daemon asks.
// It corrects its copy of the browser by a periodic resync, reconnects after
// a growing wait when the host goes, and checks every message it sends or
// receives against the schema. Every failure is logged (datum 0.15).

import type { BrowserApi, NativePort } from "./browser-api.js";
import { identifyBrowser, type BrowserIdentity } from "./browser-identity.js";
import { BrowserMirror, parseLocalId } from "./browser-mirror.js";
import type { BridgeSettings } from "./bridge-settings.js";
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
  readonly settings: BridgeSettings;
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
  /** A session still open this long after its snapshot was accepted by the daemon. */
  sessionAcceptedAfterMilliseconds: 5_000,
  /** Sessions in a row ending before acceptance, after which the bridge reports itself degraded. */
  failedSessionsBeforeDegraded: 3,
  /** How long a degraded session runs before the bridge tries a full session again. */
  degradedRetryMilliseconds: 600_000,
} as const;

const helloRequestId = 1;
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
  /** The Things the daemon has, as last sent in this session. */
  sentThings: Map<LocalId, ProvidedThing>;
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

  constructor(private readonly environment: BridgeEnvironment) {
    this.mirror = new BrowserMirror(environment.settings);
  }

  /** Adds every listener at once, before any wait, as a service worker must. */
  start(): void {
    this.addBrowserListeners();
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
    const { tabs, windows } = this.api;
    tabs.onCreated.addListener((tab) => {
      this.mirror.tabChanged(tab);
      this.changed();
    });
    tabs.onUpdated.addListener((_tabId, _changeInfo, tab) => {
      this.mirror.tabChanged(tab);
      this.changed();
    });
    // A move within a window changes no Thing; the event is not needed.
    tabs.onAttached.addListener((tabId, attachInfo) => {
      this.mirror.tabAttached(tabId, attachInfo.newWindowId);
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
      this.mirror.tabClosed(removedTabId);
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

  private scheduleResync(): void {
    this.environment.scheduler.schedule(() => {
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
      sentThings: new Map(),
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
    if (!session.accepted) {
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
    if (session.stage === "awaiting-welcome") {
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
    this.log.info(`${logPrefix} session open, epoch`, result.session.epoch);
    if (this.failedSessionsInARow >= bridgeTimings.failedSessionsBeforeDegraded) {
      this.sendDegradedSession(session);
    } else {
      this.sendSnapshot(session);
    }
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
    this.scheduleFor(session, bridgeTimings.degradedRetryMilliseconds, () => {
      // One more failure returns the bridge to degraded.
      this.failedSessionsInARow = bridgeTimings.failedSessionsBeforeDegraded - 1;
      session.accepted = true;
      this.reconnectWaitMilliseconds = bridgeTimings.firstReconnectWaitMilliseconds;
      this.endSession(session, "reconnect");
    });
  }

  private sendSnapshot(session: Session): void {
    if (this.identity === undefined) {
      return;
    }
    const things = this.reportedThings(this.identity);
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
    const healthy: ProviderStatus = { state: "healthy" };
    this.send(session, { jsonrpc: "2.0", method: "provider.status", params: { status: healthy } });
  }

  /**
   * The Things to report, counting in the log any tab left out because its
   * URL is wrapped too deep to tell which site it shows.
   */
  private reportedThings(identity: BrowserIdentity): Map<LocalId, ProvidedThing> {
    const things = this.mirror.things(identity);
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
    if (session?.stage !== "welcomed" || session.degraded || this.identity === undefined) {
      return;
    }
    const things = this.reportedThings(this.identity);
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
