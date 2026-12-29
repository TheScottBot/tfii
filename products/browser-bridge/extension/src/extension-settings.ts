// The settings the extension holds in its own storage (section 10, revision
// 47): the hosts it never reports and whether it may report private windows,
// both set on its options page. The configuration file, which the native
// host sends, can only add to what is left out: a host either names is left
// out, and private windows are reported only when both allow it. What is
// stored is read as strictly as the host's message, and whatever cannot be
// read is a problem to show, never taken for nothing excluded.

import { codePointCount } from "./bounded-text.js";
import {
  defaultBridgeSettings,
  hasOnly,
  isRecord,
  readHostRules,
  ruleHost,
  rulePositionsText,
  settingsBounds,
  type BridgeSettings,
} from "./bridge-settings.js";

/** The one name the settings are stored under. */
export const storedSettingsKey = "settings";

const storedFormatVersion = 1;

/** What the extension makes of its stored settings; a reason names a rule by its position, never its text. */
export type StoredSettingsReading =
  | { readonly kind: "settings"; readonly settings: BridgeSettings }
  | { readonly kind: "refused"; readonly reason: string };

function refused(reason: string): { readonly kind: "refused"; readonly reason: string } {
  return { kind: "refused", reason };
}

/** The settings as they are stored, with the configuration file's names. */
export function storedSettingsFor(settings: BridgeSettings): unknown {
  return {
    format_version: storedFormatVersion,
    index_private_windows: settings.indexPrivateWindows,
    excluded_url_hosts: [...settings.excludedUrlHosts],
  };
}

/**
 * Reads what the storage gave for `storedSettingsKey`. Nothing stored under
 * it means the options page was never used, so the defaults hold. A rule
 * the browser cannot read refuses the whole, since the options page stores
 * none.
 */
export function readStoredSettings(stored: unknown): StoredSettingsReading {
  if (!isRecord(stored)) {
    return refused("the storage gave no record");
  }
  if (!Object.hasOwn(stored, storedSettingsKey)) {
    return { kind: "settings", settings: defaultBridgeSettings };
  }
  const value = stored[storedSettingsKey];
  if (!isRecord(value) || !hasOnly(value, ["format_version", "index_private_windows", "excluded_url_hosts"])) {
    return refused("they are not a settings record");
  }
  if (value["format_version"] !== storedFormatVersion) {
    return refused("they are of a version this extension does not read");
  }
  const indexPrivateWindows = value["index_private_windows"];
  if (typeof indexPrivateWindows !== "boolean") {
    return refused("index_private_windows is not true or false");
  }
  const rules = readHostRules(value["excluded_url_hosts"]);
  if (rules.kind === "refused") {
    return rules;
  }
  if (rules.unreadablePositions.length > 0) {
    return refused(`excluded_url_hosts: ${rulePositionsText(rules.unreadablePositions)} not a host name the browser reads`);
  }
  return { kind: "settings", settings: { indexPrivateWindows, excludedUrlHosts: rules.hosts } };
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

/** The settings in force: what either leaves out is left out. */
export function settingsTogether(own: BridgeSettings, file: BridgeSettings): BridgeSettings {
  return {
    indexPrivateWindows: own.indexPrivateWindows && file.indexPrivateWindows,
    excludedUrlHosts: hostsTogether(own.excludedUrlHosts, file.excludedUrlHosts),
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
    .filter(({ host }) => codePointCount(host) > settingsBounds.maximumHostRuleScalars || ruleHost(host) === undefined)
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
