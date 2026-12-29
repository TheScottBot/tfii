// A fake browser for the extension's tests (WE8: extension logic is tested
// against a fake browser API). It keeps windows and tabs, fires the events a
// real browser fires when a test opens, retitles, moves or closes them,
// numbering each window's tabs from 0 in tab strip order as a browser does, and
// hands out fake native ports a test speaks to as the native host would.

import { storedSettingsFor, storedSettingsKey } from "../src/extension-settings.js";
import type { BridgeSettings } from "../src/bridge-settings.js";
import type {
  BrowserApi,
  BrowserEvent,
  BrowserTab,
  BrowserWindow,
  ExtensionPort,
  ExtensionStorage,
  NativePort,
  StorageChange,
  TabActiveInfo,
  TabAttachInfo,
  TabDetachInfo,
  TabMoveInfo,
  TabRemoveInfo,
} from "../src/browser-api.js";
import type { BridgeEnvironment, Scheduler } from "../src/browser-bridge.js";

/** Where events wait while a test holds them back, as a real browser's queued events wait behind a resync. */
interface EventGate {
  held: (() => void)[] | undefined;
}

class FakeEvent<Arguments extends unknown[]> implements BrowserEvent<(...values: Arguments) => void> {
  private readonly listeners: ((...values: Arguments) => void)[] = [];

  constructor(private readonly gate: EventGate = { held: undefined }) {}

  addListener(listener: (...values: Arguments) => void): void {
    this.listeners.push(listener);
  }

  fire(...values: Arguments): void {
    if (this.gate.held !== undefined) {
      this.gate.held.push(() => {
        this.fire(...values);
      });
      return;
    }
    for (const listener of this.listeners) {
      listener(...values);
    }
  }
}

/** A native port; the test plays the native host on its far side. */
export class FakePort implements NativePort {
  readonly posted: unknown[] = [];
  disconnected = false;
  readonly onMessage = new FakeEvent<[unknown]>();
  readonly onDisconnect = new FakeEvent<[]>();

  postMessage(message: unknown): void {
    // The browser serialises each message, so a later change to the object
    // cannot alter what was sent.
    this.posted.push(JSON.parse(JSON.stringify(message)));
  }

  disconnect(): void {
    this.disconnected = true;
  }

  hostSends(message: unknown): void {
    this.onMessage.fire(message);
  }

  hostCloses(): void {
    this.onDisconnect.fire();
  }
}

const fakeExtensionId = "tfii-under-test";
const fakeExtensionRoot = `extension://${fakeExtensionId}/`;
export const optionsPageUrl = `${fakeExtensionRoot}pages/options.html`;

/** The background's end of a port a page opened; the test plays the page. */
export class FakeExtensionPort extends FakePort implements ExtensionPort {
  constructor(
    readonly name: string,
    readonly sender: { readonly id?: string; readonly url?: string } = { id: fakeExtensionId, url: optionsPageUrl },
  ) {
    super();
  }
}

/** What a read of the fake storage does. */
export type StorageReadBehaviour = "succeeds" | "fails" | "settles-when-released";

/** The extension's storage, holding copies as a browser does. */
export class FakeStorage implements ExtensionStorage {
  readBehaviour: StorageReadBehaviour = "succeeds";
  writesFail = false;
  /** Whether storing a value already there tells of a change: Firefox may, Chromium does not. */
  tellsOfUnchanged = true;
  /** While set, a write waits until `releaseWrites`. */
  holdsWrites = false;
  private readonly heldWrites: (() => void)[] = [];
  private values: Record<string, unknown> = {};
  private readonly heldReads: (() => void)[] = [];
  readonly onChanged = new FakeEvent<[Readonly<Record<string, StorageChange>>, string]>();

  readonly local = {
    get: (key: string): Promise<Readonly<Record<string, unknown>>> => {
      const found = Object.hasOwn(this.values, key) ? { [key]: structuredClone(this.values[key]) } : {};
      switch (this.readBehaviour) {
        case "succeeds":
          return Promise.resolve(found);
        case "fails":
          return Promise.reject(new Error("the storage is damaged"));
        case "settles-when-released":
          return new Promise((resolve) => {
            this.heldReads.push(() => {
              resolve(found);
            });
          });
      }
    },
    set: (values: Readonly<Record<string, unknown>>): Promise<void> => {
      if (this.writesFail) {
        return Promise.reject(new Error("the disk is full"));
      }
      const write = (): void => {
        for (const [key, value] of Object.entries(values)) {
          this.store(key, value);
        }
      };
      if (this.holdsWrites) {
        return new Promise((resolve) => {
          this.heldWrites.push(() => {
            write();
            resolve();
          });
        });
      }
      write();
      return Promise.resolve();
    },
  };

  /** Puts a value there before the extension starts, with no event. */
  holdQuietly(key: string, value: unknown): void {
    this.values = { ...this.values, [key]: structuredClone(value) };
  }

  /** Changes a value and fires the event, as another page of the extension would. */
  store(key: string, value: unknown): void {
    const unchanged = JSON.stringify(this.values[key]) === JSON.stringify(value);
    this.holdQuietly(key, value);
    if (!unchanged || this.tellsOfUnchanged) {
      this.onChanged.fire({ [key]: { newValue: structuredClone(value) } }, "local");
    }
  }

  /** Removes a value and fires the event, which then has no new value. */
  remove(key: string): void {
    this.values = Object.fromEntries(Object.entries(this.values).filter(([held]) => held !== key));
    this.onChanged.fire({ [key]: {} }, "local");
  }

  /** Lets every write held by `holdsWrites` happen. */
  releaseWrites(): void {
    for (const release of this.heldWrites.splice(0)) {
      release();
    }
  }

  held(key: string): unknown {
    return this.values[key];
  }

  /** Holds the extension's own settings before it starts. */
  holdSettings(settings: BridgeSettings): void {
    this.holdQuietly(storedSettingsKey, storedSettingsFor(settings));
  }

  /** Changes the extension's own settings, as its options page does. */
  changeSettings(settings: BridgeSettings): void {
    this.store(storedSettingsKey, storedSettingsFor(settings));
  }

  /** Lets every read held by `settles-when-released` finish with what was there when it began. */
  releaseReads(): void {
    for (const release of this.heldReads.splice(0)) {
      release();
    }
  }
}

interface FakeWindowState {
  readonly id: number;
  readonly incognito: boolean;
  readonly bounds: { readonly left: number; readonly top: number; readonly width: number; readonly height: number };
}

interface FakeTabState {
  readonly id: number;
  windowId: number;
  title: string;
  url: string;
  status: "loading" | "complete";
  active: boolean;
  readonly incognito: boolean;
}

export type BrowserFamilyUnderTest = "firefox" | "chrome" | "edge";

/** What a focus call does in the fake. */
export type FocusCallBehaviour = "succeeds" | "never-settles" | "fails" | "settles-when-released";

export class FakeBrowser implements BrowserApi {
  readonly ports: FakePort[] = [];
  readonly connectedHostNames: string[] = [];
  readonly tabActivations: number[] = [];
  readonly windowFocuses: number[] = [];
  focusCallBehaviour: FocusCallBehaviour = "succeeds";
  private readonly windowStates = new Map<number, FakeWindowState>();
  private readonly tabStates = new Map<number, FakeTabState>();
  /** Each window's tab ids in tab strip order, so a tab's index is its place here. */
  private readonly tabOrders = new Map<number, number[]>();
  private nextId = 1;
  private readonly tabEventGate: EventGate = { held: undefined };

  readonly tabs = {
    onCreated: new FakeEvent<[BrowserTab]>(this.tabEventGate),
    onUpdated: new FakeEvent<[number, object, BrowserTab]>(this.tabEventGate),
    onMoved: new FakeEvent<[number, TabMoveInfo]>(this.tabEventGate),
    onAttached: new FakeEvent<[number, TabAttachInfo]>(this.tabEventGate),
    onDetached: new FakeEvent<[number, TabDetachInfo]>(this.tabEventGate),
    onActivated: new FakeEvent<[TabActiveInfo]>(this.tabEventGate),
    onRemoved: new FakeEvent<[number, TabRemoveInfo]>(this.tabEventGate),
    onReplaced: new FakeEvent<[number, number]>(this.tabEventGate),
    get: (tabId: number): Promise<BrowserTab> => {
      const tab = this.tabStates.get(tabId);
      return tab === undefined ? Promise.reject(new Error("no such tab")) : Promise.resolve(this.describeTab(tab));
    },
    update: (tabId: number, properties: { readonly active: true }): Promise<unknown> => {
      this.tabActivations.push(tabId);
      return this.focusCall(properties);
    },
  };

  readonly windows = {
    onCreated: new FakeEvent<[BrowserWindow]>(),
    onRemoved: new FakeEvent<[number]>(),
    getAll: (): Promise<BrowserWindow[]> => {
      const windows = [...this.windowStates.values()].map((window) => ({
        ...this.describeWindow(window),
        tabs: this.tabsOf(window.id).map((tab) => this.describeTab(tab)),
      }));
      return Promise.resolve(windows);
    },
    update: (windowId: number, properties: { readonly focused: true }): Promise<unknown> => {
      this.windowFocuses.push(windowId);
      return this.focusCall(properties);
    },
  };

  readonly storage = new FakeStorage();
  readonly onConnect = new FakeEvent<[ExtensionPort]>();
  readonly runtime: BrowserApi["runtime"];

  constructor(
    readonly family: BrowserFamilyUnderTest,
    readonly operatingSystem: "mac" | "win",
  ) {
    const common = {
      id: fakeExtensionId,
      getURL: (path: string): string => `${fakeExtensionRoot}${path}`,
      onConnect: this.onConnect,
      connectNative: (application: string): NativePort => {
        this.connectedHostNames.push(application);
        const port = new FakePort();
        this.ports.push(port);
        return port;
      },
      getPlatformInfo: () => Promise.resolve({ os: this.operatingSystem }),
    };
    this.runtime =
      family === "firefox" ? { ...common, getBrowserInfo: () => Promise.resolve({ name: "Firefox" }) } : common;
  }

  /** The brands a Chromium browser reports in its user agent data. */
  userAgentBrands(): readonly string[] {
    switch (this.family) {
      case "chrome":
        return ["Chromium", "Google Chrome", "Not=A?Brand"];
      case "edge":
        return ["Chromium", "Microsoft Edge", "Not=A?Brand"];
      case "firefox":
        return [];
    }
  }

  private readonly heldFocusCalls: (() => void)[] = [];

  /** Lets every focus call held by `settles-when-released` succeed now. */
  releaseFocusCalls(): void {
    for (const release of this.heldFocusCalls.splice(0)) {
      release();
    }
  }

  private focusCall(properties: object): Promise<unknown> {
    switch (this.focusCallBehaviour) {
      case "settles-when-released":
        return new Promise((resolve) => {
          this.heldFocusCalls.push(() => {
            resolve(properties);
          });
        });
      case "succeeds":
        return Promise.resolve(properties);
      case "never-settles":
        return new Promise(() => undefined);
      case "fails":
        return Promise.reject(new Error("refused"));
    }
  }

  /** Tab events from now on wait until `releaseTabEvents`, while the windows and tabs change at once. */
  holdTabEvents(): void {
    this.tabEventGate.held ??= [];
  }

  /** Fires, in order, the tab events held since `holdTabEvents`. */
  releaseTabEvents(): void {
    const held = this.tabEventGate.held ?? [];
    this.tabEventGate.held = undefined;
    for (const fire of held) {
      fire();
    }
  }

  private takeId(): number {
    const id = this.nextId;
    this.nextId += 1;
    return id;
  }

  /** A window's tabs in tab strip order. */
  private tabsOf(windowId: number): FakeTabState[] {
    return this.orderOf(windowId).map((tabId) => this.existingTab(tabId));
  }

  private orderOf(windowId: number): number[] {
    const order = this.tabOrders.get(windowId);
    if (order === undefined) {
      throw new Error(`no window ${String(windowId)}`);
    }
    return order;
  }

  /** A tab's place in its window's tab strip. */
  indexOfTab(tabId: number): number {
    return this.orderOf(this.existingTab(tabId).windowId).indexOf(tabId);
  }

  private takeOutOfOrder(tab: FakeTabState): number {
    const order = this.orderOf(tab.windowId);
    const index = order.indexOf(tab.id);
    order.splice(index, 1);
    return index;
  }

  private describeWindow(window: FakeWindowState): BrowserWindow {
    return { id: window.id, incognito: window.incognito, ...window.bounds };
  }

  private describeTab(tab: FakeTabState): BrowserTab {
    return { ...tab, index: this.orderOf(tab.windowId).indexOf(tab.id) };
  }

  /** Opens a window, firing the event unless the browser has not started the extension yet. */
  openWindow(options: { readonly incognito?: boolean; readonly quietly?: boolean } = {}): number {
    const window: FakeWindowState = {
      id: this.takeId(),
      incognito: options.incognito ?? false,
      bounds: { left: 40, top: 30, width: 1200, height: 800 },
    };
    this.windowStates.set(window.id, window);
    this.tabOrders.set(window.id, []);
    if (options.quietly !== true) {
      this.windows.onCreated.fire(this.describeWindow(window));
    }
    return window.id;
  }

  openTab(
    windowId: number,
    title: string,
    url: string,
    options: {
      readonly active?: boolean;
      readonly quietly?: boolean;
      readonly incognito?: boolean;
      /** Where in the tab strip it opens; the end by default. */
      readonly index?: number;
    } = {},
  ): number {
    const window = this.windowStates.get(windowId);
    if (window === undefined) {
      throw new Error(`no window ${String(windowId)}`);
    }
    const tab: FakeTabState = {
      id: this.takeId(),
      windowId,
      title,
      url,
      status: "complete",
      active: options.active ?? false,
      incognito: options.incognito ?? window.incognito,
    };
    if (tab.active) {
      for (const sibling of this.tabsOf(windowId)) {
        sibling.active = false;
      }
    }
    this.tabStates.set(tab.id, tab);
    const order = this.orderOf(windowId);
    order.splice(options.index ?? order.length, 0, tab.id);
    if (options.quietly !== true) {
      this.tabs.onCreated.fire(this.describeTab(tab));
    }
    return tab.id;
  }

  private existingTab(tabId: number): FakeTabState {
    const tab = this.tabStates.get(tabId);
    if (tab === undefined) {
      throw new Error(`no tab ${String(tabId)}`);
    }
    return tab;
  }

  retitleTab(tabId: number, title: string): void {
    const tab = this.existingTab(tabId);
    tab.title = title;
    this.tabs.onUpdated.fire(tabId, { title }, this.describeTab(tab));
  }

  /** Moves a tab to an address; its page is loading until `finishLoading`. */
  navigateTab(tabId: number, url: string): void {
    const tab = this.existingTab(tabId);
    tab.url = url;
    tab.status = "loading";
    this.tabs.onUpdated.fire(tabId, { url, status: tab.status }, this.describeTab(tab));
  }

  finishLoading(tabId: number): void {
    const tab = this.existingTab(tabId);
    tab.status = "complete";
    this.tabs.onUpdated.fire(tabId, { status: tab.status }, this.describeTab(tab));
  }

  activateTab(tabId: number): void {
    const tab = this.existingTab(tabId);
    for (const sibling of this.tabsOf(tab.windowId)) {
      sibling.active = false;
    }
    tab.active = true;
    this.tabs.onActivated.fire({ tabId, windowId: tab.windowId });
  }

  moveTabWithinItsWindow(tabId: number, toIndex: number): void {
    const tab = this.existingTab(tabId);
    const fromIndex = this.takeOutOfOrder(tab);
    this.orderOf(tab.windowId).splice(toIndex, 0, tabId);
    this.tabs.onMoved.fire(tabId, { windowId: tab.windowId, fromIndex, toIndex });
  }

  /** Moves a tab to another window, at its end by default, firing detached then attached as a browser does. */
  moveTabToWindow(tabId: number, newWindowId: number, newPosition?: number): void {
    const tab = this.existingTab(tabId);
    const oldWindowId = tab.windowId;
    const oldPosition = this.takeOutOfOrder(tab);
    this.tabs.onDetached.fire(tabId, { oldWindowId, oldPosition });
    const order = this.orderOf(newWindowId);
    const position = newPosition ?? order.length;
    order.splice(position, 0, tabId);
    tab.windowId = newWindowId;
    tab.active = false;
    this.tabs.onAttached.fire(tabId, { newWindowId, newPosition: position });
  }

  closeTab(tabId: number): void {
    const tab = this.existingTab(tabId);
    this.takeOutOfOrder(tab);
    this.tabStates.delete(tabId);
    this.tabs.onRemoved.fire(tabId, { windowId: tab.windowId, isWindowClosing: false });
  }

  /** Closes a tab without its event, as when an event is lost. */
  closeTabSilently(tabId: number): void {
    this.takeOutOfOrder(this.existingTab(tabId));
    this.tabStates.delete(tabId);
  }

  closeWindow(windowId: number): void {
    for (const tab of this.tabsOf(windowId)) {
      this.takeOutOfOrder(tab);
      this.tabStates.delete(tab.id);
      this.tabs.onRemoved.fire(tab.id, { windowId, isWindowClosing: true });
    }
    this.windowStates.delete(windowId);
    this.tabOrders.delete(windowId);
    this.windows.onRemoved.fire(windowId);
  }
}

interface ScheduledCallback {
  readonly dueAt: number;
  readonly order: number;
  readonly callback: () => void;
}

/** A clock the test moves by hand, so no test waits in real time. */
export class ManualScheduler implements Scheduler {
  private now = 0;
  private order = 0;
  private readonly waiting = new Map<number, ScheduledCallback>();

  schedule(callback: () => void, milliseconds: number): unknown {
    this.order += 1;
    this.waiting.set(this.order, { dueAt: this.now + milliseconds, order: this.order, callback });
    return this.order;
  }

  cancel(timer: unknown): void {
    if (typeof timer === "number") {
      this.waiting.delete(timer);
    }
  }

  /** Moves the clock on, running each callback that falls due, in order. */
  async advance(milliseconds: number): Promise<void> {
    const until = this.now + milliseconds;
    for (;;) {
      const due = [...this.waiting.values()]
        .filter((scheduled) => scheduled.dueAt <= until)
        .sort((first, second) => first.dueAt - second.dueAt || first.order - second.order)[0];
      if (due === undefined) {
        break;
      }
      this.waiting.delete(due.order);
      this.now = due.dueAt;
      due.callback();
      await settled();
    }
    this.now = until;
  }

  pendingCount(): number {
    return this.waiting.size;
  }
}

/** Lets every promise already resolved run its continuations. */
export function settled(): Promise<void> {
  return new Promise((resolve) => {
    setTimeout(resolve, 0);
  });
}

/** What the bridge logged, so a test can see a failure was reported. */
export class RecordingLog {
  readonly lines: unknown[][] = [];

  error(...values: unknown[]): void {
    this.lines.push(["error", ...values]);
  }

  warn(...values: unknown[]): void {
    this.lines.push(["warn", ...values]);
  }

  info(...values: unknown[]): void {
    this.lines.push(["info", ...values]);
  }
}

export function environmentFor(
  browser: FakeBrowser,
  scheduler: ManualScheduler,
  log: RecordingLog,
): BridgeEnvironment {
  return { api: browser, scheduler, log, userAgentBrands: browser.userAgentBrands() };
}
