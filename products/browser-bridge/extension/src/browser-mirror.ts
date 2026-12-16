// The extension's copy of the browser's windows and tabs, kept current by
// the browser's events and replaced whole by each resync, and the Things it
// stands for (section 10). Building the Things from the whole copy each time,
// rather than from each event, means a lost or reordered event is put right
// by the next resync, and a tab moved within its window, whose order is not
// part of any Thing, changes nothing.

import type { BrowserTab, BrowserWindow } from "./browser-api.js";
import type { BrowserIdentity } from "./browser-identity.js";
import { judgeUrl, type BridgeSettings } from "./bridge-settings.js";
import { protocolText } from "./bounded-text.js";
import { bridgeValues } from "./generated/bridge-values.js";
import type { Bounds, LocalId, ProvidedThing } from "./generated/protocol.js";
import { integerBounds, stringLengthBounds } from "./generated/protocol.js";

interface MirroredWindow {
  readonly incognito: boolean;
  readonly bounds: Bounds | undefined;
}

interface MirroredTab {
  readonly windowId: number;
  readonly title: string;
  readonly url: string;
  readonly active: boolean;
  readonly incognito: boolean;
}

const windowPrefix = "window-";
const tabPrefix = "tab-";

/** The local id the bridge gives a browser window. */
export function windowLocalId(windowId: number): LocalId {
  return `${windowPrefix}${String(windowId)}`;
}

/** The local id the bridge gives a browser tab. */
export function tabLocalId(tabId: number): LocalId {
  return `${tabPrefix}${String(tabId)}`;
}

/** What a local id names, or undefined when the bridge never gives it. */
export type LocalIdTarget =
  | { readonly target: "window"; readonly windowId: number }
  | { readonly target: "tab"; readonly tabId: number };

export function parseLocalId(localId: LocalId): LocalIdTarget | undefined {
  const parsed = /^(window|tab)-(\d{1,15})$/.exec(localId);
  if (parsed === null) {
    return undefined;
  }
  const browserId = Number(parsed[2]);
  return parsed[1] === "window" ? { target: "window", windowId: browserId } : { target: "tab", tabId: browserId };
}

function isWithin(value: number | undefined, bounds: { readonly minimum: number; readonly maximum: number }): boolean {
  return value !== undefined && Number.isInteger(value) && value >= bounds.minimum && value <= bounds.maximum;
}

/** The window's bounds, when the browser gave all four and each is within the schema's bounds. */
function boundsOf(window: BrowserWindow): Bounds | undefined {
  const { left, top, width, height } = window;
  if (
    left === undefined ||
    top === undefined ||
    width === undefined ||
    height === undefined ||
    !isWithin(left, integerBounds.Coordinate) ||
    !isWithin(top, integerBounds.Coordinate) ||
    !isWithin(width, integerBounds.Extent) ||
    !isWithin(height, integerBounds.Extent)
  ) {
    return undefined;
  }
  return { x: left, y: top, width, height };
}

export class BrowserMirror {
  private readonly windows = new Map<number, MirroredWindow>();
  private readonly tabs = new Map<number, MirroredTab>();
  private unknowableTabs = 0;

  constructor(private settings: BridgeSettings) {}

  /** The settings every window and tab is judged by from now on; the copy itself is unchanged. */
  applySettings(settings: BridgeSettings): void {
    this.settings = settings;
  }

  /** Replaces the whole copy with what the browser reports now. */
  replaceAll(windows: readonly BrowserWindow[]): void {
    this.windows.clear();
    this.tabs.clear();
    for (const window of windows) {
      this.windowOpened(window);
      for (const tab of window.tabs ?? []) {
        this.tabChanged(tab);
      }
    }
  }

  windowOpened(window: BrowserWindow): void {
    if (window.id === undefined) {
      return;
    }
    this.windows.set(window.id, { incognito: window.incognito, bounds: boundsOf(window) });
  }

  windowClosed(windowId: number): void {
    this.windows.delete(windowId);
    for (const [tabId, tab] of this.tabs) {
      if (tab.windowId === windowId) {
        this.tabs.delete(tabId);
      }
    }
  }

  /** A tab opened, or changed in any way the browser reports with the whole tab. */
  tabChanged(tab: BrowserTab): void {
    if (tab.id === undefined) {
      return;
    }
    if (tab.active) {
      this.deactivateTabsOf(tab.windowId);
    }
    this.tabs.set(tab.id, {
      windowId: tab.windowId,
      title: tab.title ?? "",
      url: tab.url ?? "",
      active: tab.active,
      incognito: tab.incognito,
    });
  }

  tabActivated(tabId: number, windowId: number): void {
    const tab = this.tabs.get(tabId);
    if (tab === undefined) {
      return;
    }
    this.deactivateTabsOf(windowId);
    this.tabs.set(tabId, { ...tab, windowId, active: true });
  }

  tabAttached(tabId: number, newWindowId: number): void {
    const tab = this.tabs.get(tabId);
    if (tab !== undefined) {
      this.tabs.set(tabId, { ...tab, windowId: newWindowId, active: false });
    }
  }

  tabClosed(tabId: number): void {
    this.tabs.delete(tabId);
  }

  /** The window a tab is in, if the copy knows the tab. */
  windowOfTab(tabId: number): number | undefined {
    return this.tabs.get(tabId)?.windowId;
  }

  private deactivateTabsOf(windowId: number): void {
    for (const [tabId, tab] of this.tabs) {
      if (tab.windowId === windowId && tab.active) {
        this.tabs.set(tabId, { ...tab, active: false });
      }
    }
  }

  private isWindowIncluded(window: MirroredWindow): boolean {
    return !window.incognito || this.settings.indexPrivateWindows;
  }

  /** The URL a tab is sent with, `undefined` for none, or `false` when the tab is not sent at all. */
  private sentUrlOf(tab: MirroredTab): string | undefined | false {
    const window = this.windows.get(tab.windowId);
    if (window === undefined || !this.isWindowIncluded(window) || (tab.incognito && !this.settings.indexPrivateWindows)) {
      return false;
    }
    const judged = judgeUrl(tab.url, this.settings);
    if (judged.verdict === "unknowable") {
      this.unknowableTabs += 1;
      return false;
    }
    return judged.verdict === "excluded" ? false : judged.sentUrl;
  }

  /** Tabs left out of the last `things` because their URL was wrapped too deep to judge. */
  unknowableTabCount(): number {
    return this.unknowableTabs;
  }

  /** The Things the copy stands for: windows first, then tabs, each in id order. */
  things(identity: BrowserIdentity): Map<LocalId, ProvidedThing> {
    const things = new Map<LocalId, ProvidedThing>();
    this.unknowableTabs = 0;
    const includedTabs = [...this.tabs]
      .map(([tabId, tab]) => ({ tabId, tab, sentUrl: this.sentUrlOf(tab) }))
      .filter(
        (included): included is { tabId: number; tab: MirroredTab; sentUrl: string | undefined } =>
          included.sentUrl !== false,
      )
      .sort((first, second) => first.tabId - second.tabId);
    const windows = [...this.windows]
      .filter(([, window]) => this.isWindowIncluded(window))
      .sort(([firstId], [secondId]) => firstId - secondId);
    const focusable = { state: "focusable" } as const;
    for (const [windowId, window] of windows) {
      const activeTab = includedTabs.find(({ tab }) => tab.windowId === windowId && tab.active);
      const title = activeTab === undefined ? `${identity.instanceLabel} window` : activeTab.tab.title;
      things.set(windowLocalId(windowId), {
        local_id: windowLocalId(windowId),
        details: {
          title: protocolText(title, stringLengthBounds.Title.maximum),
          kind: bridgeValues.windowKind,
          application: identity.application,
          focusable,
          ...(window.bounds === undefined ? {} : { anchors: { bounds: window.bounds } }),
        },
      });
    }
    for (const { tabId, tab, sentUrl } of includedTabs) {
      const url = protocolText(sentUrl ?? "", stringLengthBounds.MetadataValue.maximum);
      things.set(tabLocalId(tabId), {
        local_id: tabLocalId(tabId),
        parent_local_id: windowLocalId(tab.windowId),
        details: {
          title: protocolText(tab.title, stringLengthBounds.Title.maximum),
          kind: bridgeValues.tabKind,
          application: identity.application,
          focusable,
          ...(url === "" ? {} : { metadata: [{ name: "url", value: url, searchable: true }] }),
        },
      });
    }
    return things;
  }
}
