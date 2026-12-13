// What the configuration decides for the bridge (section 15): whether
// private windows are indexed, and which URL hosts are never indexed
// (section 10). The configuration file of section 15 is not built yet, so
// the bridge runs with the defaults: private windows excluded, and no host
// excluded (IMPLEMENTATION_DEVIATIONS.md, DB2).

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
 * What the bridge does with a tab's URL: excluded by a rule; unknowable,
 * wrapped too deep to tell which site it shows, so the tab is not sent at
 * all; or included, with the URL to send, if any.
 */
export type UrlVerdict =
  | { readonly verdict: "excluded" }
  | { readonly verdict: "unknowable" }
  | { readonly verdict: "included"; readonly sentUrl: string | undefined };

const excluded: UrlVerdict = { verdict: "excluded" };
const unknowable: UrlVerdict = { verdict: "unknowable" };
const keptWithoutUrl: UrlVerdict = { verdict: "included", sentUrl: undefined };

/**
 * Schemes whose host is the site shown, so the URL is judged by its host and
 * sent. Every other scheme, those with no host (`file:`, `data:`) and those
 * whose host is not a site (`chrome:`, `edge:`, `moz-extension:`), keeps
 * the tab and its title but sends no URL (DB7).
 */
const schemesJudgedByHost = new Set(["http:", "https:", "ws:", "wss:", "ftp:"]);

/** Schemes whose rest is a whole URL, the one shown: `view-source:URL` and `blob:ORIGIN/ID`. */
const wrappingSchemes = ["view-source:", "blob:"];

/** Deeper wrapping than this cannot be judged, and the tab is not sent. */
const maximumWrappingDepth = 4;

function withoutDots(host: string): string {
  return host.replace(/^\.+/, "").replace(/\.+$/, "");
}

/** A rule as a host in the form URLs give it: lower case, punycode, no outer dots. */
function ruleHost(rule: string): string | undefined {
  const trimmed = withoutDots(rule.trim());
  if (trimmed === "") {
    return undefined;
  }
  try {
    const host = withoutDots(new URL(`http://${trimmed}/`).hostname);
    return host === "" ? undefined : host;
  } catch {
    // A rule that is not a host name matches nothing.
    return undefined;
  }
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
 * The verdict on a URL wrapping others: excluded or unknowable if any
 * wrapped URL is; otherwise the wrapping URL sent whole when every wrapped
 * one would be sent as it is, and no URL when any would be changed or not
 * sent.
 */
function wrappingVerdict(url: string, wrapped: readonly string[], settings: BridgeSettings, depth: number): UrlVerdict {
  if (wrapped.length === 0) {
    return keptWithoutUrl;
  }
  const verdicts = wrapped.map((inner) => ({ inner, judged: judgeAtDepth(inner, settings, depth + 1) }));
  if (verdicts.some(({ judged }) => judged.verdict === "excluded")) {
    return excluded;
  }
  if (verdicts.some(({ judged }) => judged.verdict === "unknowable")) {
    return unknowable;
  }
  const allSentAsTheyAre = verdicts.every(
    ({ inner, judged }) => judged.verdict === "included" && judged.sentUrl === inner,
  );
  return allSentAsTheyAre ? { verdict: "included", sentUrl: url } : keptWithoutUrl;
}

function judgeAtDepth(url: string, settings: BridgeSettings, depth: number): UrlVerdict {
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
    return wrappingVerdict(url, [url.slice(scheme.length)], settings, depth);
  }
  if (scheme === "jar:") {
    // jar:ARCHIVE_URL!/PATH shows a file inside the archive at ARCHIVE_URL.
    const rest = url.slice(scheme.length);
    const separator = rest.lastIndexOf("!/");
    return wrappingVerdict(url, [separator === -1 ? rest : rest.slice(0, separator)], settings, depth);
  }
  if (scheme === "about:") {
    if (page.pathname.toLowerCase() !== "reader") {
      return { verdict: "included", sentUrl: url };
    }
    // Firefox's reader view shows the page named by its url parameter;
    // every one, whatever its case, is judged.
    const shown: string[] = [];
    page.searchParams.forEach((value, name) => {
      if (name.toLowerCase() === "url") {
        shown.push(value);
      }
    });
    return wrappingVerdict(url, shown, settings, depth);
  }
  if (!schemesJudgedByHost.has(scheme)) {
    return keptWithoutUrl;
  }
  if (isHostExcluded(page.hostname, settings)) {
    return excluded;
  }
  if (page.username !== "" || page.password !== "") {
    page.username = "";
    page.password = "";
    return { verdict: "included", sentUrl: page.href };
  }
  return { verdict: "included", sentUrl: url };
}

/**
 * Whether a tab at this URL is indexed, and the URL it is indexed with: a
 * URL wrapping another is judged by the one it wraps, a user name and
 * password are never sent, and a URL that cannot be judged safely is not
 * sent at all, though the tab and its title still are.
 */
export function judgeUrl(url: string, settings: BridgeSettings): UrlVerdict {
  return judgeAtDepth(url, settings, 0);
}

/** Whether a tab at this URL is excluded by an exclusion rule. */
export function isUrlExcluded(url: string, settings: BridgeSettings): boolean {
  return judgeUrl(url, settings).verdict === "excluded";
}
