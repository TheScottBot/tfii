// What the options page does (section 10, revision 47), apart from the page
// itself: it shows the extension's own settings, saves them once every line
// is a host the bridge can read, shows what the configuration file adds, and
// copies those hosts into the extension's own. It never writes over settings
// it could not read or has not shown, but for a save the page has said will
// replace ones that are damaged. The background hears of a save from the
// storage, not from here.

import type { ExtensionStorage, StorageChange } from "./browser-api.js";
import { ruleHost, rulePositionsText, type BridgeSettings } from "./bridge-settings.js";
import {
  hostsTogether,
  readHostLines,
  readStoredSettings,
  storedSettingsFor,
  storedSettingsKey,
} from "./extension-settings.js";
import { readFileSettingsReport, type FileSettingsReport } from "./file-settings-channel.js";

/** What the form shows and reads, however the page draws it. */
export interface OptionsView {
  /** What is typed in the page now, saved or not. */
  typed(): { readonly hostLines: string; readonly indexPrivateWindows: boolean };
  showHosts(hosts: readonly string[]): void;
  showPrivateWindows(indexPrivateWindows: boolean): void;
  /** Whether the typed hosts were refused. */
  showHostsRefused(refused: boolean): void;
  allowSaving(allowed: boolean): void;
  allowCopying(allowed: boolean): void;
  showFileHosts(hosts: readonly string[], note: string): void;
  showFilePrivateWindows(note: string): void;
  showOutcome(outcome: string): void;
}

/** A change is known by what it stores, whatever order its names come back in. */
function settingsText(settings: BridgeSettings): string {
  return JSON.stringify(storedSettingsFor(settings));
}

export class OptionsForm {
  /** The settings last read or saved; none while the stored ones are damaged. */
  private saved: BridgeSettings | undefined;
  /** Whether a save may replace what is stored. */
  private maySave = false;
  private writing = false;
  /** Saves of this page whose change the storage has still to tell. */
  private readonly ownChanges: string[] = [];
  private report: FileSettingsReport = { state: "unknown" };

  constructor(
    private readonly storage: ExtensionStorage,
    private readonly view: OptionsView,
  ) {}

  /** Reads the stored settings and shows them. */
  async open(): Promise<void> {
    this.showReport();
    this.showAllowed();
    this.storage.onChanged.addListener((changes, areaName) => {
      const change = areaName === "local" ? changes[storedSettingsKey] : undefined;
      if (change !== undefined) {
        this.storedElsewhere(change);
      }
    });
    let stored: unknown;
    try {
      stored = await this.storage.local.get(storedSettingsKey);
    } catch {
      this.view.showOutcome(
        "The browser could not read the saved settings, so nothing is reported to tfii and nothing can be saved here. Open this page again.",
      );
      return;
    }
    const reading = readStoredSettings(stored);
    this.maySave = true;
    if (reading.kind === "settings") {
      this.saved = reading.settings;
      this.view.showHosts(reading.settings.excludedUrlHosts);
      this.view.showPrivateWindows(reading.settings.indexPrivateWindows);
    } else {
      this.view.showOutcome(
        `The saved settings cannot be read, so nothing is reported to tfii: ${reading.reason}. Saving replaces them, so first write every host to leave out.`,
      );
    }
    this.showAllowed();
  }

  /** Saves what is typed, or says which lines are no hosts. */
  async save(): Promise<void> {
    const { hostLines, indexPrivateWindows } = this.view.typed();
    const excludedUrlHosts = this.maySave ? this.typedHosts(hostLines) : undefined;
    if (excludedUrlHosts !== undefined) {
      await this.store({ indexPrivateWindows, excludedUrlHosts }, "Saved.");
    }
  }

  /**
   * Saves the file's hosts beside those typed and those saved, so it only
   * ever adds: a host taken out of the page, or private windows ticked, but
   * not saved, are left to a save.
   */
  async copyFileHosts(): Promise<void> {
    if (!this.maySave || this.saved === undefined || this.report.state !== "known") {
      return;
    }
    const typed = this.typedHosts(this.view.typed().hostLines);
    if (typed === undefined) {
      return;
    }
    const fileHosts = this.report.settings.excludedUrlHosts;
    const unreadable = fileHosts.flatMap((rule, index) => (ruleHost(rule) === undefined ? [index + 1] : []));
    const readable = fileHosts.filter((rule) => ruleHost(rule) !== undefined);
    const together = this.typedHosts(hostsTogether(typed, this.saved.excludedUrlHosts, readable).join("\n"));
    if (together === undefined) {
      return;
    }
    const leftOut =
      unreadable.length === 0 ? "" : ` The file's ${rulePositionsText(unreadable)} cannot be read as a host, so not copied.`;
    await this.store(
      { indexPrivateWindows: this.saved.indexPrivateWindows, excludedUrlHosts: together },
      `Saved, with the file's hosts among the extension's own.${leftOut}`,
    );
  }

  /** Takes the background's word of the file's settings; anything else is passed over. */
  fileSettingsReceived(message: unknown): void {
    const report = readFileSettingsReport(message);
    if (report !== undefined) {
      this.report = report;
      this.showReport();
      this.showAllowed();
    }
  }

  /** The background went, so the file's settings are no longer known. */
  fileSettingsLost(): void {
    this.report = { state: "unknown" };
    this.view.showFileHosts([], "This page lost touch with the extension. Open this page again to see the file's hosts.");
    this.view.showFilePrivateWindows("");
    this.showAllowed();
  }

  private typedHosts(hostLines: string): readonly string[] | undefined {
    const reading = readHostLines(hostLines);
    this.view.showHostsRefused(reading.kind === "refused");
    if (reading.kind === "refused") {
      this.view.showOutcome(`Not saved: ${reading.reason}`);
      return undefined;
    }
    return reading.hosts;
  }

  private async store(settings: BridgeSettings, outcome: string): Promise<void> {
    if (this.writing) {
      return;
    }
    this.writing = true;
    const ownChange = settingsText(settings);
    this.ownChanges.push(ownChange);
    try {
      await this.storage.local.set({ [storedSettingsKey]: storedSettingsFor(settings) });
      this.saved = settings;
      this.view.showHosts(settings.excludedUrlHosts);
      this.view.showOutcome(outcome);
    } catch {
      this.forgetOwnChange(ownChange);
      this.view.showOutcome("Not saved: the browser could not store the settings. The former ones stay.");
    } finally {
      this.writing = false;
      this.showAllowed();
    }
  }

  private forgetOwnChange(ownChange: string): boolean {
    const place = this.ownChanges.indexOf(ownChange);
    if (place === -1) {
      return false;
    }
    this.ownChanges.splice(place, 1);
    return true;
  }

  /** A change this page did not make: what it shows is old, so it saves nothing more. */
  private storedElsewhere(change: StorageChange): void {
    const reading = readStoredSettings(change.newValue === undefined ? {} : { [storedSettingsKey]: change.newValue });
    if (reading.kind === "settings") {
      const changed = settingsText(reading.settings);
      if (this.forgetOwnChange(changed) || (this.saved !== undefined && settingsText(this.saved) === changed)) {
        return;
      }
    }
    this.maySave = false;
    this.view.showOutcome("The settings were changed elsewhere. Open this page again to see them and to change them.");
    this.showAllowed();
  }

  private showAllowed(): void {
    this.view.allowSaving(this.maySave);
    this.view.allowCopying(
      this.maySave &&
        this.saved !== undefined &&
        this.report.state === "known" &&
        this.report.settings.excludedUrlHosts.length > 0,
    );
  }

  private showReport(): void {
    const { report } = this;
    if (report.state !== "known") {
      this.view.showFileHosts(
        [],
        report.state === "unknown"
          ? "The extension has not been told the file's settings yet."
          : "The file is refused and no earlier good one is known, so nothing is listed by tfii until it is mended.",
      );
      this.view.showFilePrivateWindows("");
      return;
    }
    const { excludedUrlHosts, indexPrivateWindows } = report.settings;
    const refusedNow = report.fileRefused ? " The file is refused at the moment, so these are its last good settings." : "";
    this.view.showFileHosts(
      excludedUrlHosts,
      (excludedUrlHosts.length === 0
        ? "The file leaves out no hosts."
        : "These are left out too, for as long as the file names them.") + refusedNow,
    );
    this.view.showFilePrivateWindows(
      indexPrivateWindows
        ? "At the moment the file allows private windows."
        : "At the moment the file does not allow private windows.",
    );
  }
}
