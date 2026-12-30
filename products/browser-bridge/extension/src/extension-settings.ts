// The settings the extension holds in its own storage (section 10, revision
// 47): the hosts it never reports, whether it may report private windows, and
// how much of each tab it shares, all set on its options page. The
// configuration file, which the native host sends, can only add to what is
// left out: a host either names is left out, and private windows are reported
// only when both allow it. It says nothing of sharing. What is
// stored is read as strictly as the host's message, and whatever cannot be
// read is a problem to show, never taken for nothing excluded.

import { codePointCount } from "./bounded-text.js";
import {
  defaultBridgeSettings,
  hasOnly,
  isRecord,
  readHostRules,
  isLikelyHost,
  ruleHost,
  rulePositionsText,
  settingsBounds,
  type BridgeSettings,
  type Sharing,
  type UrlSettings,
} from "./bridge-settings.js";

/** What the extension's own options page sets. */
export interface ExtensionSettings extends BridgeSettings {
  readonly sharing: Sharing;
}

/** What holds until the options page is first saved: how much is shared is as it was before there was a choice. */
export const defaultExtensionSettings: ExtensionSettings = { ...defaultBridgeSettings, sharing: "everything" };

/** The one name the settings are stored under. */
export const storedSettingsKey = "settings";

const storedFormatVersion = 1;

/** The name of the sharing choice in the stored record, and how each choice is written there. */
const storedSharingName = "sharing";
const storedSharingValues: ReadonlyMap<unknown, Sharing> = new Map<unknown, Sharing>([
  ["everything", "everything"],
  ["site_only", "site-only"],
  ["titles_only", "titles-only"],
]);

/** What the extension makes of its stored settings; a reason names a rule by its position, never its text. */
export type StoredSettingsReading =
  | { readonly kind: "settings"; readonly settings: ExtensionSettings }
  | { readonly kind: "refused"; readonly reason: string };

function refused(reason: string): { readonly kind: "refused"; readonly reason: string } {
  return { kind: "refused", reason };
}

/**
 * The settings as they are stored, with the configuration file's names. The
 * sharing choice is written only when it is not the default: extension 0.4.0
 * refuses a record with a name it does not know and then reports nothing, so
 * going back to it works for everyone who holds nothing back, and for anyone
 * else it never sends more than they chose.
 */
export function storedSettingsFor(settings: UrlSettings): unknown {
  const sharing = [...storedSharingValues].find(([, choice]) => choice === settings.sharing)?.[0];
  return {
    format_version: storedFormatVersion,
    index_private_windows: settings.indexPrivateWindows,
    excluded_url_hosts: [...settings.excludedUrlHosts],
    ...(sharing === undefined || sharing === "everything" ? {} : { [storedSharingName]: sharing }),
  };
}

/**
 * Reads what the storage gave for `storedSettingsKey`. Nothing stored under
 * it means the options page was never used, so the defaults hold. A record
 * with no sharing choice, as extension 0.4.0 wrote it, shares everything; a
 * choice that cannot be read refuses the whole. A rule
 * that is not likely to be a site's host refuses the whole, since the options page stores
 * none.
 */
export function readStoredSettings(stored: unknown): StoredSettingsReading {
  if (!isRecord(stored)) {
    return refused("the storage gave no record");
  }
  if (!Object.hasOwn(stored, storedSettingsKey)) {
    return { kind: "settings", settings: defaultExtensionSettings };
  }
  const value = stored[storedSettingsKey];
  if (!isRecord(value) || !hasOnly(value, ["format_version", "index_private_windows", "excluded_url_hosts", storedSharingName])) {
    return refused("they are not a settings record");
  }
  if (value["format_version"] !== storedFormatVersion) {
    return refused("they are of a version this extension does not read");
  }
  const indexPrivateWindows = value["index_private_windows"];
  if (typeof indexPrivateWindows !== "boolean") {
    return refused("index_private_windows is not true or false");
  }
  const sharing = Object.hasOwn(value, storedSharingName) ? storedSharingValues.get(value[storedSharingName]) : "everything";
  if (sharing === undefined) {
    return refused("sharing is not a choice this extension knows");
  }
  const rules = readHostRules(value["excluded_url_hosts"]);
  if (rules.kind === "refused") {
    return rules;
  }
  if (rules.doubtfulPositions.length > 0) {
    return refused(`excluded_url_hosts: ${rulePositionsText(rules.doubtfulPositions)} not a host name`);
  }
  return { kind: "settings", settings: { indexPrivateWindows, excludedUrlHosts: rules.hosts, sharing } };
}

/** The lists one after another, each host once, however it is written. A rule no browser reads is left as it is. */
export function hostsTogether(...lists: readonly (readonly string[])[]): string[] {
  const byHost = new Map<string, string>();
  for (const rule of lists.flat()) {
    const host = ruleHost(rule) ?? rule;
    if (!byHost.has(host)) {
      byHost.set(host, rule);
    }
  }
  return [...byHost.values()];
}

/** The settings in force: what either leaves out is left out, and what is shared is the extension's own choice. */
export function settingsTogether(own: ExtensionSettings, file: BridgeSettings): ExtensionSettings {
  return {
    indexPrivateWindows: own.indexPrivateWindows && file.indexPrivateWindows,
    excludedUrlHosts: hostsTogether(own.excludedUrlHosts, file.excludedUrlHosts),
    sharing: own.sharing,
  };
}

/** The hosts typed on the options page, or why they are refused. */
export type HostLinesReading =
  | { readonly kind: "hosts"; readonly hosts: readonly string[] }
  | { readonly kind: "refused"; readonly reason: string };

/** Reads hosts typed one per line; blank lines are passed over, and a refusal names lines by number. */
export function readHostLines(text: string): HostLinesReading {
  const typed = text
    .split(/\r\n|\r|\n/u)
    .map((line, index) => ({ host: line.trim(), lineNumber: index + 1 }))
    .filter(({ host }) => host !== "");
  const unreadable = typed
    .filter(({ host }) => codePointCount(host) > settingsBounds.maximumHostRuleScalars || !isLikelyHost(host))
    .map(({ lineNumber }) => lineNumber);
  if (unreadable.length > 0) {
    const verb = unreadable.length === 1 ? "is not a host name" : "are not host names";
    return refused(
      `${rulePositionsText(unreadable, "line")} ${verb}. Write a host alone, such as bank.example, with no https://, port, path or *.`,
    );
  }
  const hosts = hostsTogether(typed.map(({ host }) => host));
  return hosts.length > settingsBounds.maximumExcludedUrlHosts
    ? refused(`there are ${String(hosts.length)} hosts, and at most ${String(settingsBounds.maximumExcludedUrlHosts)} can be held.`)
    : { kind: "hosts", hosts };
}
