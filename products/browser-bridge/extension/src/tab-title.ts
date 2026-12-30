// The title a tab is sent with (section 10). A browser titles a page that
// gives no title with an address: the page's own, the one it was on its way
// to, or the one a reader view shows, whole or shortened. What may not leave
// in an address may not leave in such a title either. So a title is judged
// by what it reads as, whatever address the tab has: one that reads as an
// address is cut as an address is, and one naming an excluded page is not
// sent. Any other title is the page's own and is sent as it is. Where less
// than everything is shared, a title that reads as an address holds back
// what the address does.

import { judgeUrl, namesHost, settingsBounds } from "./bridge-settings.js";
import type { ExtensionSettings } from "./extension-settings.js";

/** The addresses a title came with. */
export interface TitledPage {
  readonly url: string;
  /** The address the title is known to be of: another than `url` while the title may be left from the page before. */
  readonly titleUrl: string;
}

/** Schemes an address may start with that have no `//` after them. */
const startsWithScheme = /^(?:[a-z][a-z\d+.-]*:\/\/|(?:about|blob|data|file|jar|javascript|mailto):)\S/iu;

const viewSourcePrefix = /^(?:view-source:)*/iu;

/** What stands before a path: a user name and password, if any, then a host and a port, if any. */
const authorityParts = /^(?:[^\s:@]*(:[^\s@]*)?@)?(\[[\da-f:.]+\]|[^\s:@[\]]+)(?::\d+)?$/iu;

const spaceOrMark = /[\s\p{Cf}]/u;

/** Without the spaces and invisible marks at its ends; a browser puts marks round an address written right to left. */
function withoutEnds(title: string): string {
  let start = 0;
  let end = title.length;
  while (start < end && spaceOrMark.test(title.charAt(start))) {
    start += 1;
  }
  while (end > start && spaceOrMark.test(title.charAt(end - 1))) {
    end -= 1;
  }
  return title.slice(start, end);
}

/** A file's address without its scheme. */
const filePath = /^(?:\/|[a-z]:[/\\])/iu;

/** The host of a URL as the parser writes it, without the `www.` a browser leaves out of a title. */
function hostOf(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./u, "");
  } catch {
    return "";
  }
}

/** Whether a title with no scheme opens with a host, or a file's name, as an address without its scheme does. */
function readsAsHost(authority: string): boolean {
  const parts = authorityParts.exec(authority);
  if (parts === null) {
    return false;
  }
  const [, password, host = ""] = parts;
  return (
    password !== undefined ||
    host.startsWith("[") ||
    host.toLowerCase() === "localhost" ||
    /[^.]\.[^.]/u.test(host)
  );
}

/**
 * Where a title that reads as an address is to be cut, and the address it
 * reads as; undefined for a page's own title, such as `Is it n/a? Read on`.
 */
function readAsAddress(title: string, pageUrl: string): { readonly address: string; readonly cutAt: number } | undefined {
  const firstWord = /^\S*/u.exec(title)?.[0] ?? "";
  const firstMark = title.search(/[?#]/u);
  const wholeCut = firstMark === -1 ? title.length : firstMark;
  if (startsWithScheme.test(title)) {
    return { address: firstWord, cutAt: wholeCut };
  }
  if (/^file:/iu.test(pageUrl) && filePath.test(title)) {
    return { address: `file://${firstWord}`, cutAt: wholeCut };
  }
  const authority = /^[^/?#]*/u.exec(firstWord)?.[0] ?? "";
  const address = `https://${firstWord}`;
  const pageHost = hostOf(pageUrl);
  const isPageHost = pageHost !== "" && authorityParts.test(authority) && hostOf(`https://${authority}/`) === pageHost;
  if (!isPageHost && !readsAsHost(authority)) {
    return undefined;
  }
  // After the page's own host and a `/`, a space is one decoded in the path.
  if (isPageHost && firstWord.charAt(authority.length) === "/") {
    return { address, cutAt: wholeCut };
  }
  // `Node.js? What it is` and `Node.js in 2026` only begin as an address does.
  const goesOn = /^[/?#]\S/u.test(firstWord.slice(authority.length));
  if (!goesOn && firstWord.length !== title.length) {
    return undefined;
  }
  // A mark that ends the word, as in `ASP.NET/C# guide`, has nothing after it to hold back.
  const mark = firstWord.search(/[?#]\S/u);
  return { address, cutAt: mark === -1 ? title.length : mark };
}

/**
 * Whether a title with no scheme that reads as an address is the page's own
 * after all, such as `Node.js`, `report.pdf` or `ASP.NET/C# guide`: a name
 * alone, or one with more words after it, that the page's address does not
 * hold as a host. A title that may be left from an earlier address is never
 * taken for the page's own, nor is one with a port, nor one longer than any
 * host, which also bounds the work of looking for it.
 */
function isPagesOwnName(title: string, page: TitledPage): boolean {
  const firstWord = /^\S*/u.exec(title)?.[0] ?? "";
  const pathStart = firstWord.search(/[/\\]/u);
  const authority = pathStart === -1 ? firstWord : firstWord.slice(0, pathStart);
  const isNameOrWords = pathStart === -1 || firstWord.length < title.length;
  const host = hostWritten(authority).replace(/^www\./iu, "");
  return (
    page.titleUrl === page.url &&
    isNameOrWords &&
    !/[:[]/u.test(authority) &&
    host.length <= settingsBounds.maximumHostRuleScalars &&
    !namesHost(page.url, host)
  );
}

/** The host and port as a title writes them, without a user name. */
function hostWritten(authority: string): string {
  return authority.slice(authority.lastIndexOf("@") + 1);
}

/**
 * What a title reads as beside the tab's address or beside the address it is
 * known to be of, whichever cuts it sooner, and, where less than everything
 * is shared, beside the site shown there. A host of one label, such as
 * `intranet`, and a file's path read as an address only beside their own, so
 * a title left from the page before stays cut as it was there.
 */
function readBeside(title: string, page: TitledPage, settings: ExtensionSettings): ReturnType<typeof readAsAddress> {
  const read = readAsAddress(title, page.url.replace(viewSourcePrefix, ""));
  if (page.titleUrl !== page.url) {
    const former = readAsAddress(title, page.titleUrl.replace(viewSourcePrefix, ""));
    if (former !== undefined && (read === undefined || former.cutAt < read.cutAt)) {
      return former;
    }
  }
  if (read !== undefined || settings.sharing === "everything") {
    return read;
  }
  const judged = judgeUrl(page.titleUrl, { ...settings, sharing: "site-only" });
  const site = judged.verdict === "included" ? judged.sentUrl : undefined;
  return readAsAddress(title, site ?? "");
}

/**
 * What is sent of a title that reads as an address, and is sent as `cut`
 * when everything is shared: its site alone, as it writes it, or nothing
 * where no address is shared or it has no site, as a file's has none.
 */
function reducedTitle(prefix: string, cut: string, page: TitledPage, settings: ExtensionSettings): string | undefined {
  const hasScheme = startsWithScheme.test(cut);
  const isFile = !hasScheme && filePath.test(cut);
  if (prefix === "" && !hasScheme && !isFile && isPagesOwnName(cut, page)) {
    return cut;
  }
  if (settings.sharing === "titles-only" || isFile) {
    return undefined;
  }
  if (hasScheme) {
    const judged = judgeUrl(/^\S*/u.exec(cut)?.[0] ?? "", settings);
    return judged.verdict === "included" && judged.sentUrl !== undefined ? `${prefix}${judged.sentUrl}` : undefined;
  }
  const pathStart = cut.search(/[/\\]/u);
  return `${prefix}${hostWritten(pathStart === -1 ? cut : cut.slice(0, pathStart))}`;
}

/**
 * The title as it may be sent, or undefined when it is the address of a
 * page an exclusion rule leaves out, of one that cannot be judged, or of any
 * page where the choice of what is shared leaves nothing of it.
 */
export function sendableTitle(title: string, page: TitledPage, settings: ExtensionSettings): string | undefined {
  const trimmed = withoutEnds(title);
  const prefix = viewSourcePrefix.exec(trimmed)?.[0] ?? "";
  const shown = trimmed.slice(prefix.length);
  const read = readBeside(shown, page, settings);
  if (read === undefined) {
    return title;
  }
  if (judgeUrl(read.address, settings).verdict !== "included") {
    return undefined;
  }
  const kept = shown.slice(0, read.cutAt);
  const withoutPassword = startsWithScheme.test(kept)
    ? kept.replace(/(:\/\/)[^/?#]*@/gu, "$1")
    : kept.replace(/^[^\s:@/]*:[^\s@/]*@/u, "");
  return settings.sharing === "everything"
    ? `${prefix}${withoutPassword}`
    : reducedTitle(prefix, withoutPassword, page, settings);
}
