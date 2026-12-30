// What the settings decide for the bridge (section 10): whether private
// windows are indexed, and which URL hosts are never indexed. The native
// host reads the configuration file (`shared/configuration/README.md`) and
// sends its settings in a message of its own, first and again on each
// change; the extension holds its own beside them (`extension-settings.ts`).
// The bridge reports nothing until it has both. When either was never
// written, its defaults hold: private windows excluded, no host excluded.

import { codePointCount } from "./bounded-text.js";
import { bridgeValues } from "./generated/bridge-values.js";

export interface BridgeSettings {
  /** Off unless configuration enables it (section 10). */
  readonly indexPrivateWindows: boolean;
  /**
   * Hosts whose tabs are never indexed, each matching itself and every
   * subdomain, such as a bank's domain, written in Unicode or punycode.
   */
  readonly excludedUrlHosts: readonly string[];
}

export const defaultBridgeSettings: BridgeSettings = { indexPrivateWindows: false, excludedUrlHosts: [] };

/**
 * How much of an included tab is sent: its title and its URL without its
 * query and fragment; its title and only the URL's scheme, host and port; or
 * its title alone. It never changes which tabs are included.
 */
export const sharingChoices = ["everything", "site-only", "titles-only"] as const;

export type Sharing = (typeof sharingChoices)[number];

/** Settings a URL is judged by. Those of the file say nothing of sharing, which then holds nothing back. */
export interface UrlSettings extends BridgeSettings {
  readonly sharing?: Sharing;
}

/**
 * What the bridge does with a tab's URL: excluded by a rule; unknowable,
 * wrapped too deep to tell which site it shows, so the tab is not sent at
 * all; or included, with the URL to send, if any, cut before its first `?`
 * or `#`, or to its site where only that is shared.
 */
export type UrlVerdict =
  | { readonly verdict: "excluded" }
  | { readonly verdict: "unknowable" }
  | { readonly verdict: "included"; readonly sentUrl: string | undefined };

/** A URL judged, before the choice of what to share: an included one has its cut address and its site, where it has them. */
type JudgedUrl =
  | { readonly verdict: "excluded" }
  | { readonly verdict: "unknowable" }
  | { readonly verdict: "included"; readonly address: string | undefined; readonly site: string | undefined };

const excluded: JudgedUrl = { verdict: "excluded" };
const unknowable: JudgedUrl = { verdict: "unknowable" };
const keptWithoutUrl: JudgedUrl = { verdict: "included", address: undefined, site: undefined };

/**
 * Schemes whose host is the site shown, so the URL is judged by its host and
 * sent. Every other scheme, those with no host (`file:`, `data:`) and those
 * whose host is not a site (`chrome:`, `edge:`, `moz-extension:`), keeps
 * the tab and its title but sends no URL (DB7).
 */
const schemesJudgedByHost = new Set(["http:", "https:", "ws:", "wss:", "ftp:"]);

/** Schemes whose rest is the page itself, not an address: a link written in it is not the page shown. */
const schemesOfContents = new Set(["data:", "javascript:"]);

/** Schemes whose rest is a whole URL, the one shown: `view-source:URL` and `blob:ORIGIN/ID`. */
const wrappingSchemes = ["view-source:", "blob:"];

/** Deeper wrapping than this cannot be judged, and the tab is not sent. */
const maximumWrappingDepth = 4;

function withoutDots(host: string): string {
  return host.replace(/^\.+/, "").replace(/\.+$/, "");
}

/**
 * A rule as a host in the form URLs give it: lower case, punycode, no outer
 * dots. A rule the URL parser reads as anything but a host alone, such as
 * one it maps to a host and a path or a port, is not a host name and
 * matches nothing, rather than matching the host before the cut.
 */
export function ruleHost(rule: string): string | undefined {
  const trimmed = withoutDots(rule.trim());
  if (trimmed === "") {
    return undefined;
  }
  try {
    const url = new URL(`http://${trimmed}/`);
    const host = withoutDots(url.hostname);
    const hostAlone = url.href === `http://${url.hostname}/` && !/[:/?#@\\%]/u.test(trimmed);
    return host === "" || !hostAlone ? undefined : host;
  } catch {
    // A rule that is not a host name matches nothing.
    return undefined;
  }
}

/**
 * Whether a rule reads as a host a site is likely to have: labels of
 * letters, digits, hyphens and underscores. The URL parser lets more
 * through, such as `*.bank.example` or two hosts with a comma between, which
 * would leave out nothing its writer meant. The options page refuses such a
 * rule, and one from the file is named as doubtful; it still matches
 * whatever the parser makes of it, so no rule of the file loses its effect.
 */
export function isLikelyHost(rule: string): boolean {
  return /^[a-z0-9_-]+(?:\.[a-z0-9_-]+)*$/u.test(ruleHost(rule) ?? "");
}

function isHostExcluded(host: string, settings: BridgeSettings): boolean {
  const pageHost = withoutDots(host);
  if (pageHost === "") {
    return false;
  }
  return settings.excludedUrlHosts.some((rule) => {
    const excludedHost = ruleHost(rule);
    return excludedHost !== undefined && (pageHost === excludedHost || pageHost.endsWith(`.${excludedHost}`));
  });
}

function parsed(url: string): URL | undefined {
  try {
    return new URL(url);
  } catch {
    return undefined;
  }
}

/**
 * Whether a URL whose own host is no site holds the address of a page on an
 * excluded host, as written or percent encoded. A browser's reader view and
 * an extension's viewer name the page they show so (`read:`,
 * `chrome-distiller:`, `chrome-extension:`), and give the tab its title.
 */
function namesExcludedPage(url: string, settings: BridgeSettings): boolean {
  const readable = url.replace(/%(?:3a|2f|40)/giu, (encoded) => decodeURIComponent(encoded));
  for (const [address] of readable.matchAll(/(?:https?|wss?|ftp):\/\/[^\s/?#&]+/giu)) {
    const page = parsed(address);
    if (page !== undefined && isHostExcluded(page.hostname, settings)) {
      return true;
    }
  }
  return false;
}

/**
 * An address without its query and fragment, the `?` or `#` included: what
 * follows them may be a search or a sign in token, and never leaves the
 * browser.
 */
function withoutQueryAndFragment(address: string): string {
  return address.replace(/[?#].*$/su, "");
}

/**
 * The verdict on a URL wrapping others: excluded or unknowable if any
 * wrapped URL is, each judged whole; otherwise, when it wraps exactly one
 * that is itself sent, what `sentFor` makes of that one's sent address, with
 * that one's site, and no URL when it wraps none, several, or one that is
 * not sent.
 */
function wrappingVerdict(
  wrapped: readonly string[],
  sentFor: (sentAddress: string) => string,
  settings: BridgeSettings,
  depth: number,
): JudgedUrl {
  const verdicts = wrapped.map((inner) => judgeAtDepth(inner, settings, depth + 1));
  if (verdicts.some((judged) => judged.verdict === "excluded")) {
    return excluded;
  }
  if (verdicts.some((judged) => judged.verdict === "unknowable")) {
    return unknowable;
  }
  const [only] = verdicts;
  return verdicts.length === 1 && only?.verdict === "included" && only.address !== undefined
    ? { verdict: "included", address: sentFor(only.address), site: only.site }
    : keptWithoutUrl;
}

function judgeAtDepth(url: string, settings: BridgeSettings, depth: number): JudgedUrl {
  if (depth > maximumWrappingDepth) {
    return unknowable;
  }
  const page = parsed(url);
  if (page === undefined) {
    return keptWithoutUrl;
  }
  // The parser gives the scheme in lower case; the rest is compared so too.
  const scheme = page.protocol;
  if (wrappingSchemes.includes(scheme)) {
    return wrappingVerdict([url.slice(scheme.length)], (address) => `${scheme}${address}`, settings, depth);
  }
  if (scheme === "jar:") {
    // jar:ARCHIVE_URL!/PATH shows a file inside the archive at ARCHIVE_URL.
    const rest = url.slice(scheme.length);
    const separator = rest.lastIndexOf("!/");
    const archive = separator === -1 ? rest : rest.slice(0, separator);
    // After a `?` or `#` in the archive's URL, a later `!/` may be part of
    // the query, so what follows it is sent only when there is none.
    const file = /[?#]/u.test(archive) ? "" : withoutQueryAndFragment(rest.slice(archive.length));
    return wrappingVerdict([archive], (address) => `${scheme}${address}${file}`, settings, depth);
  }
  if (scheme === "about:") {
    if (page.pathname.toLowerCase() !== "reader") {
      return { verdict: "included", address: withoutQueryAndFragment(url), site: undefined };
    }
    // Firefox's reader view shows the page named by its url parameter;
    // every one, whatever its case, is judged. The parameter is in the
    // query, so the page's own address is sent in the reader view's place.
    const shown: string[] = [];
    page.searchParams.forEach((value, name) => {
      if (name.toLowerCase() === "url") {
        shown.push(value);
      }
    });
    return wrappingVerdict(shown, (address) => address, settings, depth);
  }
  if (!schemesJudgedByHost.has(scheme)) {
    return !schemesOfContents.has(scheme) && namesExcludedPage(url, settings) ? excluded : keptWithoutUrl;
  }
  if (isHostExcluded(page.hostname, settings)) {
    return excluded;
  }
  const site = `${scheme}//${page.host}/`;
  if (page.username !== "" || page.password !== "") {
    page.username = "";
    page.password = "";
    return { verdict: "included", address: withoutQueryAndFragment(page.href), site };
  }
  return { verdict: "included", address: withoutQueryAndFragment(url), site };
}

/**
 * Whether a tab at this URL is indexed, and the URL it is indexed with: a
 * URL wrapping another is judged by the one it wraps, and always whole. A
 * user name and password, and anything from the first `?` or `#` on, are
 * never sent, and a URL that cannot be judged or cut safely is not sent at
 * all, though the tab and its title still are. Where only the site is
 * shared, a wrapped page is sent as its own site, and an address with no
 * site, such as `about:config`, is not sent.
 */
export function judgeUrl(url: string, settings: UrlSettings): UrlVerdict {
  const judged = judgeAtDepth(url, settings, 0);
  if (judged.verdict !== "included") {
    return judged;
  }
  switch (settings.sharing ?? "everything") {
    case "everything":
      return { verdict: "included", sentUrl: judged.address };
    case "site-only":
      return { verdict: "included", sentUrl: judged.site };
    case "titles-only":
      return { verdict: "included", sentUrl: undefined };
  }
}

/** Whether a URL is a host's, a subdomain's of it, or names the address of a page there, as a viewer's does. */
export function namesHost(url: string, host: string): boolean {
  return judgeUrl(url, { indexPrivateWindows: false, excludedUrlHosts: [host] }).verdict !== "included";
}

/** Whether a tab at this URL is excluded by an exclusion rule. */
export function isUrlExcluded(url: string, settings: BridgeSettings): boolean {
  return judgeUrl(url, settings).verdict === "excluded";
}

/**
 * The bounds a settings message is read by: the configuration format's own
 * (`shared/configuration/tfii-configuration.schema.json`, which a test
 * holds these to), and room for the host's short reason that the file was
 * refused inside the protocol's 512 character status detail.
 */
export const settingsBounds = {
  maximumExcludedUrlHosts: 256,
  maximumHostRuleScalars: 253,
  maximumConfigurationProblemLength: 400,
} as const;

/** What the bridge makes of a settings message from the native host. */
export type SettingsMessageReading =
  | {
      readonly kind: "settings";
      /** Absent when the file is refused and the host has no good settings. */
      readonly settings: BridgeSettings | undefined;
      /** Why the configuration file was refused, while it is; any settings are then the last good ones. */
      readonly configurationProblem: string | undefined;
      /** Rules, counting from 1, not likely to be a site's host: each probably matches nothing. */
      readonly doubtfulRulePositions: readonly number[];
    }
  | { readonly kind: "unsupported-version" }
  /** The reason names a field and a rule's position, never a rule. */
  | { readonly kind: "refused"; readonly reason: string };

export function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function hasOnly(record: Readonly<Record<string, unknown>>, names: readonly string[]): boolean {
  return Object.keys(record).every((name) => names.includes(name));
}

function isWholeNumber(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 0;
}

/** Whether a message from the native host is its settings message, rather than the daemon's. */
export function isSettingsMessage(message: unknown): boolean {
  return isRecord(message) && message["method"] === bridgeValues.settingsMessageMethod;
}

/** A list of host rules within its bounds, with the positions, counting from 1, of any not likely to be a site's host. */
export type HostRulesReading =
  | { readonly kind: "rules"; readonly hosts: readonly string[]; readonly doubtfulPositions: readonly number[] }
  | { readonly kind: "refused"; readonly reason: string };

/** Reads a list of host rules strictly; a refusal names a rule by its position alone. */
export function readHostRules(rules: unknown): HostRulesReading {
  if (!Array.isArray(rules) || rules.length > settingsBounds.maximumExcludedUrlHosts) {
    return { kind: "refused", reason: "excluded_url_hosts is not a list within its bound" };
  }
  const hosts: string[] = [];
  const doubtfulPositions: number[] = [];
  for (const [index, rule] of (rules as unknown[]).entries()) {
    if (typeof rule !== "string" || codePointCount(rule) > settingsBounds.maximumHostRuleScalars) {
      return { kind: "refused", reason: `excluded_url_hosts: rule ${String(index + 1)} is not text within its bound` };
    }
    if (!isLikelyHost(rule)) {
      doubtfulPositions.push(index + 1);
    }
    hosts.push(rule);
  }
  return { kind: "rules", hosts, doubtfulPositions };
}

function refusedSettings(reason: string): SettingsMessageReading {
  return { kind: "refused", reason };
}

/**
 * Reads the native host's settings message strictly, as the host reads the
 * configuration file: every object closed, every value of its type and
 * within its bound. A host rule that is not likely to be a site's host,
 * which the format, having no Unicode tables, may still accept, is kept to
 * match whatever the browser's URL parser reads it as, if anything, and its
 * position given, so the rules around it still apply. The settings are absent only beside the reason the file is
 * refused, when the host has no good settings to send. A major version
 * other than this bridge's is reported as such, whatever else it holds.
 */
export function readSettingsMessage(message: unknown): SettingsMessageReading {
  if (!isRecord(message) || !hasOnly(message, ["jsonrpc", "method", "params"]) || message["jsonrpc"] !== "2.0") {
    return refusedSettings("the message is not a settings message");
  }
  const params = message["params"];
  if (!isRecord(params)) {
    return refusedSettings("params is not an object");
  }
  const version = params["version"];
  if (!isRecord(version) || !hasOnly(version, ["major", "minor"]) || !isWholeNumber(version["major"]) || !isWholeNumber(version["minor"])) {
    return refusedSettings("version is not a major and minor version");
  }
  if (version["major"] !== bridgeValues.settingsMessageMajorVersion) {
    return { kind: "unsupported-version" };
  }
  if (!hasOnly(params, ["version", "index_private_windows", "excluded_url_hosts", "configuration_problem"])) {
    return refusedSettings("params holds a name the message does not have");
  }
  const problem = params["configuration_problem"];
  if (problem !== undefined && (typeof problem !== "string" || codePointCount(problem) > settingsBounds.maximumConfigurationProblemLength)) {
    return refusedSettings("configuration_problem is not text within its bound");
  }
  const indexPrivateWindows = params["index_private_windows"];
  const listedHosts = params["excluded_url_hosts"];
  if (problem !== undefined && indexPrivateWindows === undefined && listedHosts === undefined) {
    return { kind: "settings", settings: undefined, configurationProblem: problem, doubtfulRulePositions: [] };
  }
  if (typeof indexPrivateWindows !== "boolean") {
    return refusedSettings("index_private_windows is not true or false");
  }
  const rules = readHostRules(listedHosts);
  if (rules.kind === "refused") {
    return rules;
  }
  return {
    kind: "settings",
    settings: { indexPrivateWindows, excludedUrlHosts: rules.hosts },
    configurationProblem: problem,
    doubtfulRulePositions: rules.doubtfulPositions,
  };
}

/** Rule positions named in a status detail; past this many, only how many more. */
const maximumPositionsNamed = 20;

/** Names rules, or the lines they are typed on, by position counting from 1 alone, never by the rule. */
export function rulePositionsText(positions: readonly number[], counted: "rule" | "line" = "rule"): string {
  const named = positions.slice(0, maximumPositionsNamed).map(String).join(", ");
  const more = positions.length - maximumPositionsNamed;
  const word = positions.length === 1 ? counted : `${counted}s`;
  return more > 0 ? `${word} ${named} and ${String(more)} more` : `${word} ${named}`;
}
