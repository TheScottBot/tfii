// What the options page does (section 10, revision 47), apart from the page
// itself: it shows the extension's own settings, saves them once every line
// is a host the bridge can read, shows what the configuration file adds, and
// copies those hosts into the extension's own. It never writes over settings
// it could not read or has not shown, but for a save the page has said will
// replace ones that are damaged. The background hears of a save from the
// storage, not from here.

import type { ExtensionStorage } from "./browser-api.js";
import { isLikelyHost, rulePositionsText, type Sharing } from "./bridge-settings.js";
import {
  hostsTogether,
  readHostLines,
  readStoredSettings,
  storedSettingsFor,
  storedSettingsKey,
  type ExtensionSettings,
} from "./extension-settings.js";
import { readFileSettingsReport, type FileSettingsReport } from "./file-settings-channel.js";

/** What is typed and chosen in the page. */
export interface TypedOptions {
  readonly hostLines: string;
  readonly indexPrivateWindows: boolean;
  /** None until one is shown or chosen. */
  readonly sharing: Sharing | undefined;
}

/** What the form shows and reads, however the page draws it. */
export interface OptionsView {
  /** What is typed in the page now, saved or not. */
  typed(): TypedOptions;
  showHosts(hosts: readonly string[]): void;
  showPrivateWindows(indexPrivateWindows: boolean): void;
  showSharing(sharing: Sharing): void;
  /** Whether the typed hosts were refused. */
  showHostsRefused(refused: boolean): void;
  allowSaving(allowed: boolean): void;
  allowCopying(allowed: boolean): void;
  showFileHosts(hosts: readonly string[], note: string): void;
  showFilePrivateWindows(note: string): void;
  showOutcome(outcome: string): void;
}

const changedElsewhere = "The settings were changed elsewhere. Open this page again to see them and to change them.";

/** What the storage holds, as text to compare: the settings, whatever order their names come back in, or else as they are. */
function storedText(stored: unknown): string {
  const reading = readStoredSettings(stored);
  return JSON.stringify(reading.kind === "settings" ? storedSettingsFor(reading.settings) : { damaged: stored });
}

export class OptionsForm {
  /** The settings last read or saved; none while the stored ones are damaged. */
  private saved: ExtensionSettings | undefined;
  /** What the storage held when this page last read or wrote it; none when a save may not replace what is there. */
  private lastStored: string | undefined;
  /** Counts the changes heard, so one heard during the first read has it read again. */
  private changesHeard = 0;
  /** What the page does with the storage, one thing after another. */
  private turn: Promise<void> = Promise.resolve();
  private report: FileSettingsReport = { state: "unknown" };

  constructor(
    private readonly storage: ExtensionStorage,
    private readonly view: OptionsView,
  ) {}

  /** Reads the stored settings and shows them. */
  open(): Promise<void> {
    this.showReport();
    this.showAllowed();
    this.storage.onChanged.addListener((changes, areaName) => {
      if (areaName === "local" && changes[storedSettingsKey] !== undefined) {
        this.changesHeard += 1;
        void this.next(() => this.lookAgain());
      }
    });
    return this.next(() => this.readFirst());
  }

  /**
   * Saves what is typed when its turn comes, or says which lines are no
   * hosts. No sharing choice is made only where the saved settings could not
   * be read: what they held back is not known, so it is asked for and never
   * taken for everything.
   */
  save(): Promise<void> {
    return this.next(async () => {
      const { hostLines, indexPrivateWindows, sharing } = this.view.typed();
      const excludedUrlHosts = this.lastStored === undefined ? undefined : this.typedHosts(hostLines);
      if (excludedUrlHosts === undefined) {
        return;
      }
      if (sharing === undefined) {
        this.view.showOutcome("Not saved: choose how much of each tab to share.");
        return;
      }
      await this.store({ indexPrivateWindows, excludedUrlHosts, sharing }, "Saved.");
    });
  }

  /**
   * Saves the file's hosts beside those typed and those saved, so it only
   * ever adds: a host taken out of the page, private windows ticked, or
   * another choice of what to share, but not saved, are left to a save.
   */
  copyFileHosts(): Promise<void> {
    return this.next(async () => {
      if (this.lastStored === undefined || this.saved === undefined || this.report.state !== "known") {
        return;
      }
      const { hostLines, indexPrivateWindows, sharing } = this.view.typed();
      const typed = this.typedHosts(hostLines);
      if (typed === undefined) {
        return;
      }
      const fileHosts = this.report.settings.excludedUrlHosts;
      const doubtful = fileHosts.flatMap((rule, index) => (isLikelyHost(rule) ? [] : [index + 1]));
      const together = this.typedHosts(
        hostsTogether(typed, this.saved.excludedUrlHosts, fileHosts.filter(isLikelyHost)).join("\n"),
      );
      if (together === undefined) {
        return;
      }
      const leftOut =
        doubtful.length === 0 ? "" : ` Not copied, as not likely to be a site's host name: the file's ${rulePositionsText(doubtful)}.`;
      const choiceUnsaved =
        indexPrivateWindows === this.saved.indexPrivateWindows ? "" : " The choice for private windows is not saved yet.";
      const sharingUnsaved = sharing === this.saved.sharing ? "" : " The choice of how much to share is not saved yet.";
      await this.store(
        { ...this.saved, excludedUrlHosts: together },
        `Saved, with the file's hosts among the extension's own.${leftOut}${choiceUnsaved}${sharingUnsaved}`,
      );
    });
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

  /** Does one thing with the storage once all before it are done; none of them throws. */
  private next(act: () => Promise<void>): Promise<void> {
    this.turn = this.turn.then(act);
    return this.turn;
  }

  private async readFirst(): Promise<void> {
    let stored: unknown;
    let heardBefore: number;
    try {
      do {
        heardBefore = this.changesHeard;
        stored = await this.storage.local.get(storedSettingsKey);
      } while (heardBefore !== this.changesHeard);
    } catch {
      this.view.showOutcome(
        "The browser could not read the saved settings, so nothing is reported to tfii and nothing can be saved here. Open this page again.",
      );
      return;
    }
    this.lastStored = storedText(stored);
    const reading = readStoredSettings(stored);
    if (reading.kind === "settings") {
      this.saved = reading.settings;
      this.view.showHosts(reading.settings.excludedUrlHosts);
      this.view.showPrivateWindows(reading.settings.indexPrivateWindows);
      this.view.showSharing(reading.settings.sharing);
    } else {
      this.view.showOutcome(
        `The saved settings cannot be read, so nothing is reported to tfii: ${reading.reason}. Saving replaces them, so first write every host to leave out and choose how much to share.`,
      );
    }
    this.showAllowed();
  }

  /**
   * Stores the settings, if the storage still holds what this page last
   * knew. What is typed meanwhile stays as it is, and is said not to be saved.
   */
  private async store(settings: ExtensionSettings, outcome: string): Promise<void> {
    const before = this.view.typed();
    try {
      if (storedText(await this.storage.local.get(storedSettingsKey)) !== this.lastStored) {
        this.stopSaving();
        return;
      }
    } catch {
      this.view.showOutcome("Not saved: the browser could not read what is stored now. The former settings stay.");
      return;
    }
    const values = { [storedSettingsKey]: storedSettingsFor(settings) };
    try {
      await this.storage.local.set(values);
    } catch {
      this.view.showOutcome("Not saved: the browser could not store the settings. The former ones stay.");
      return;
    }
    this.saved = settings;
    this.lastStored = storedText(values);
    const after = this.view.typed();
    if (
      after.hostLines === before.hostLines &&
      after.indexPrivateWindows === before.indexPrivateWindows &&
      after.sharing === before.sharing
    ) {
      this.view.showHosts(settings.excludedUrlHosts);
      this.view.showOutcome(outcome);
    } else {
      this.view.showOutcome("What was changed on this page since the save began is not saved yet.");
    }
    this.showAllowed();
  }

  /**
   * After a change is heard, this page's own or another's: when the storage
   * no longer holds what this page last knew, what it shows is old, and it
   * saves nothing more.
   */
  private async lookAgain(): Promise<void> {
    if (this.lastStored === undefined) {
      return;
    }
    let held: string | undefined;
    try {
      held = storedText(await this.storage.local.get(storedSettingsKey));
    } catch {
      // What is there now is not known, so it is not to be written over.
    }
    if (held !== this.lastStored) {
      this.stopSaving();
    }
  }

  private stopSaving(): void {
    this.lastStored = undefined;
    this.view.showOutcome(changedElsewhere);
    this.showAllowed();
  }

  private showAllowed(): void {
    this.view.allowSaving(this.lastStored !== undefined);
    this.view.allowCopying(
      this.lastStored !== undefined &&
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
