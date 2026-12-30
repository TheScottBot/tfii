// The extension's copy of the browser's windows and tabs, kept current by
// the browser's events and replaced whole by each resync, and the Things it
// stands for (section 10). Building the Things from the whole copy each time,
// rather than from each event, means a lost or reordered event is put right
// by the next resync. Each tab's place in its window's tab strip is kept as
// the browser numbers it, and sent as the Thing's position (protocol 0.3):
// opening, closing, moving, attaching or detaching a tab shifts the places
// of the tabs after it, so each of those tabs is reported changed too.

import type { BrowserTab, BrowserWindow, TabDetachInfo, TabMoveInfo } from "./browser-api.js";
import type { BrowserIdentity } from "./browser-identity.js";
import { judgeUrl } from "./bridge-settings.js";
import { protocolText } from "./bounded-text.js";
import { defaultExtensionSettings, type ExtensionSettings } from "./extension-settings.js";
import { bridgeValues } from "./generated/bridge-values.js";
import { sendableTitle } from "./tab-title.js";
import type { Bounds, LocalId, ProvidedThing } from "./generated/protocol.js";
import { integerBounds, stringLengthBounds } from "./generated/protocol.js";

interface MirroredWindow {
  readonly incognito: boolean;
  readonly bounds: Bounds | undefined;
}

interface MirroredTab {
  readonly windowId: number;
  readonly index: number;
  readonly title: string;
  /**
   * The address of the page the title is known to be of. A browser tells of
   * a new address before the new title, so until the page has loaded an
   * unchanged title may still be that of the page before.
   */
  readonly titleUrl: string;
  readonly url: string;
  readonly active: boolean;
  readonly incognito: boolean;
}

/** The place of a tab detached from its window and not yet attached to another. */
const detachedIndex = -1;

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

/** The title sent for a tab that shows no page of its own. */
const blankTabTitle = "New tab";

/**
 * The title a tab is sent with. While Firefox opens a page in a new tab, the
 * tab's URL is `about:blank` and its title is the address it is going to. So
 * the title of a tab with no URL, or a blank one, is never sent. Nor is one
 * that may still be an excluded page's, or is an excluded page's address, or
 * is an address when no address is shared.
 */
function sentTitleOf(tab: MirroredTab, settings: ExtensionSettings): string {
  if (tab.url === "" || /^about:blank(?:[?#]|$)/iu.test(tab.url)) {
    return blankTabTitle;
  }
  if (tab.titleUrl !== tab.url && judgeUrl(tab.titleUrl, settings).verdict !== "included") {
    return blankTabTitle;
  }
  return sendableTitle(tab.title, tab, settings) ?? blankTabTitle;
}

export class BrowserMirror {
  private readonly windows = new Map<number, MirroredWindow>();
  private readonly tabs = new Map<number, MirroredTab>();
  private unknowableTabs = 0;
  private settings: ExtensionSettings = defaultExtensionSettings;
  /** Everything is left out until settings are first applied. */
  private withholdsAll = true;

  /** The settings every window and tab is judged by from now on; the copy itself is unchanged. */
  applySettings(settings: ExtensionSettings): void {
    this.settings = settings;
    this.withholdsAll = false;
  }

  /** Every window and tab is left out until settings are next applied: the rules for them are not known. */
  withholdAll(): void {
    this.withholdsAll = true;
  }

  /** Replaces the whole copy with what the browser reports now. */
  replaceAll(windows: readonly BrowserWindow[]): void {
    const earlierTabs = new Map(this.tabs);
    this.windows.clear();
    this.tabs.clear();
    for (const window of windows) {
      this.windowOpened(window);
      for (const tab of window.tabs ?? []) {
        this.tabRead(tab, tab.id === undefined ? undefined : earlierTabs.get(tab.id));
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

  /**
   * A tab opened: the tabs at and after its place in its window move along
   * one. A tab the copy already holds, read by a resync after it opened, is
   * only updated, since the resync read the other places already shifted.
   */
  tabCreated(tab: BrowserTab): void {
    if (tab.id === undefined) {
      return;
    }
    if (!this.tabs.has(tab.id)) {
      this.shiftTabsOf(tab.windowId, (index) => index >= tab.index, 1);
    }
    this.tabChanged(tab);
  }

  /** A tab opened, or changed in any way the browser reports with the whole tab. */
  tabChanged(tab: BrowserTab): void {
    this.tabRead(tab, tab.id === undefined ? undefined : this.tabs.get(tab.id));
  }

  private tabRead(tab: BrowserTab, earlier: MirroredTab | undefined): void {
    if (tab.id === undefined) {
      return;
    }
    const title = tab.title ?? "";
    const url = tab.url ?? "";
    if (tab.active) {
      this.deactivateTabsOf(tab.windowId);
    }
    this.tabs.set(tab.id, {
      windowId: tab.windowId,
      index: tab.index,
      title,
      titleUrl: earlier?.title === title && tab.status !== "complete" ? earlier.titleUrl : url,
      url,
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

  /**
   * A tab moved within its window: the tabs it passed move one place
   * towards where it was. A tab the copy already holds at its new place,
   * read by a resync after it moved, moves no other tab, since the resync
   * read their places already shifted.
   */
  tabMoved(tabId: number, moveInfo: TabMoveInfo): void {
    const tab = this.tabs.get(tabId);
    if (tab === undefined) {
      return;
    }
    const { windowId, fromIndex, toIndex } = moveInfo;
    if (tab.windowId === windowId && tab.index === toIndex) {
      return;
    }
    if (fromIndex < toIndex) {
      this.shiftTabsOf(windowId, (index) => index > fromIndex && index <= toIndex, -1);
    } else {
      this.shiftTabsOf(windowId, (index) => index >= toIndex && index < fromIndex, 1);
    }
    this.tabs.set(tabId, { ...tab, windowId, index: toIndex });
  }

  /**
   * A tab left its window, on its way to another: the tabs after it move
   * back one. A tab the copy no longer holds at its old place, read by a
   * resync after it left, moves no other tab.
   */
  tabDetached(tabId: number, detachInfo: TabDetachInfo): void {
    const tab = this.tabs.get(tabId);
    if (tab?.windowId !== detachInfo.oldWindowId || tab.index !== detachInfo.oldPosition) {
      return;
    }
    this.shiftTabsOf(detachInfo.oldWindowId, (index) => index > detachInfo.oldPosition, -1, tabId);
    // Between windows the tab has no place, so an attach back to the same
    // window and place still moves the tabs after it along.
    this.tabs.set(tabId, { ...tab, index: detachedIndex });
  }

  /**
   * A tab joined a window at `newPosition`: the tabs at and after it move
   * along one. A tab the copy already holds there, read by a resync after
   * it joined, moves no other tab.
   */
  tabAttached(tabId: number, newWindowId: number, newPosition: number): void {
    const tab = this.tabs.get(tabId);
    if (tab !== undefined && (tab.windowId !== newWindowId || tab.index !== newPosition)) {
      this.shiftTabsOf(newWindowId, (index) => index >= newPosition, 1, tabId);
      this.tabs.set(tabId, { ...tab, windowId: newWindowId, index: newPosition, active: false });
    }
  }

  /** A tab closed: the tabs after it in its window move back one. */
  tabClosed(tabId: number): void {
    const tab = this.tabs.get(tabId);
    if (tab === undefined) {
      return;
    }
    this.tabs.delete(tabId);
    this.shiftTabsOf(tab.windowId, (index) => index > tab.index, -1);
  }

  /**
   * A tab replaced by another in its place, as a prerendered page is: the
   * new tab, read next, takes the same place, so no other tab moves.
   */
  tabReplaced(removedTabId: number): void {
    this.tabs.delete(removedTabId);
  }

  /** Moves by `step` the place of every tab of a window whose place `moves` holds, but `except`. */
  private shiftTabsOf(windowId: number, moves: (index: number) => boolean, step: 1 | -1, except?: number): void {
    for (const [tabId, tab] of this.tabs) {
      if (tab.windowId === windowId && tabId !== except && moves(tab.index)) {
        this.tabs.set(tabId, { ...tab, index: tab.index + step });
      }
    }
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
    return !this.withholdsAll && (!window.incognito || this.settings.indexPrivateWindows);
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

  /**
   * The Things the copy stands for: windows first, then tabs, each in id
   * order. Each tab carries its place as its position when `sendsPositions`,
   * which a session sets only once the daemon answered at protocol 0.3 or
   * later, and when the place is within the schema's bound. A tab left out,
   * private or excluded, leaves a gap in the positions, so the daemon never
   * learns of it and never names it.
   */
  things(identity: BrowserIdentity, sendsPositions: boolean): Map<LocalId, ProvidedThing> {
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
      const title = activeTab === undefined ? `${identity.instanceLabel} window` : sentTitleOf(activeTab.tab, this.settings);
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
          title: protocolText(sentTitleOf(tab, this.settings), stringLengthBounds.Title.maximum),
          kind: bridgeValues.tabKind,
          application: identity.application,
          focusable,
          ...(url === "" ? {} : { metadata: [{ name: "url", value: url, searchable: true }] }),
          ...(sendsPositions && isWithin(tab.index, integerBounds.Position) ? { position: tab.index } : {}),
        },
      });
    }
    return things;
  }
}
