// The part of the WebExtension API the bridge uses, declared by hand: the
// tab and window events and calls of section 10, the native port, the
// extension's own storage, and the port to its options page. Both
// browser families offer it with promises in Manifest V3, as `browser` in
// Firefox and `chrome` in Chromium browsers (Plan record, browser reading,
// section 10). Declaring only these keeps the extension from reaching for
// anything else, such as page content, which section 10 forbids, and lets
// the tests stand a fake browser in for the real one. These are the
// browser's types, not the tfii protocol's, which are generated.

/** A browser event a listener is added to. */
export interface BrowserEvent<Listener> {
  addListener(listener: Listener): void;
}

/** A tab, as the browser describes it. */
export interface BrowserTab {
  readonly id?: number;
  readonly windowId: number;
  /** Its place in its window's tab strip, from 0. */
  readonly index: number;
  readonly title?: string;
  readonly url?: string;
  /** `loading` until its page has loaded, then `complete`. */
  readonly status?: string;
  readonly active: boolean;
  readonly incognito: boolean;
}

/** A window, as the browser describes it, with its tabs when asked. */
export interface BrowserWindow {
  readonly id?: number;
  readonly incognito: boolean;
  readonly left?: number;
  readonly top?: number;
  readonly width?: number;
  readonly height?: number;
  readonly tabs?: readonly BrowserTab[];
}

export interface TabMoveInfo {
  readonly windowId: number;
  readonly fromIndex: number;
  readonly toIndex: number;
}

export interface TabAttachInfo {
  readonly newWindowId: number;
  readonly newPosition: number;
}

export interface TabDetachInfo {
  readonly oldWindowId: number;
  readonly oldPosition: number;
}

export interface TabActiveInfo {
  readonly tabId: number;
  readonly windowId: number;
}

export interface TabRemoveInfo {
  readonly windowId: number;
  readonly isWindowClosing: boolean;
}

/** The connection to the native host. */
export interface NativePort {
  postMessage(message: unknown): void;
  disconnect(): void;
  readonly onMessage: BrowserEvent<(message: unknown) => void>;
  readonly onDisconnect: BrowserEvent<() => void>;
}

/** The change of one stored value; one removed has no new value. */
export interface StorageChange {
  readonly newValue?: unknown;
}

/** The extension's own storage, which outlives the browser's session. */
export interface ExtensionStorage {
  readonly local: {
    /** The value under `key`, by its name; nothing when none was ever stored. */
    get(key: string): Promise<Readonly<Record<string, unknown>>>;
    set(values: Readonly<Record<string, unknown>>): Promise<void>;
  };
  readonly onChanged: BrowserEvent<(changes: Readonly<Record<string, StorageChange>>, areaName: string) => void>;
}

/** A connection between the extension's own background and its options page. */
export interface ExtensionPort extends NativePort {
  readonly name: string;
  /** Who opened it, as the browser says; given only to the side it was opened to. */
  readonly sender?: { readonly id?: string; readonly url?: string };
}

/** What the options page uses. */
export interface OptionsPageApi {
  readonly storage: ExtensionStorage;
  readonly runtime: { connect(options: { readonly name: string }): ExtensionPort };
}

export interface BrowserApi {
  readonly storage: ExtensionStorage;
  readonly tabs: {
    readonly onCreated: BrowserEvent<(tab: BrowserTab) => void>;
    readonly onUpdated: BrowserEvent<(tabId: number, changeInfo: object, tab: BrowserTab) => void>;
    readonly onMoved: BrowserEvent<(tabId: number, moveInfo: TabMoveInfo) => void>;
    readonly onAttached: BrowserEvent<(tabId: number, attachInfo: TabAttachInfo) => void>;
    readonly onDetached: BrowserEvent<(tabId: number, detachInfo: TabDetachInfo) => void>;
    readonly onActivated: BrowserEvent<(activeInfo: TabActiveInfo) => void>;
    readonly onRemoved: BrowserEvent<(tabId: number, removeInfo: TabRemoveInfo) => void>;
    readonly onReplaced: BrowserEvent<(addedTabId: number, removedTabId: number) => void>;
    get(tabId: number): Promise<BrowserTab>;
    update(tabId: number, properties: { readonly active: true }): Promise<unknown>;
  };
  readonly windows: {
    readonly onCreated: BrowserEvent<(window: BrowserWindow) => void>;
    readonly onRemoved: BrowserEvent<(windowId: number) => void>;
    getAll(query: { readonly populate: true }): Promise<BrowserWindow[]>;
    update(windowId: number, properties: { readonly focused: true }): Promise<unknown>;
  };
  readonly runtime: {
    /** This extension's own id. */
    readonly id: string;
    /** The whole address of one of the extension's own files. */
    getURL(path: string): string;
    readonly onConnect: BrowserEvent<(port: ExtensionPort) => void>;
    connectNative(application: string): NativePort;
    getPlatformInfo(): Promise<{ readonly os: string }>;
    /** Firefox only. */
    getBrowserInfo?: () => Promise<{ readonly name: string }>;
    /** Why a port closed, read in its disconnect listener; Chromium only. */
    readonly lastError?: { readonly message?: string } | null;
  };
}
