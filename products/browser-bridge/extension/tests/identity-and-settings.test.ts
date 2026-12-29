// Which browser the extension runs in, and the exclusion rules.

import * as assert from "node:assert/strict";
import { test } from "node:test";
import { isUrlExcluded, judgeUrl, readHostRules } from "../src/bridge-settings.js";
import { identifyBrowser } from "../src/browser-identity.js";

test("each supported browser is named by its own application on each platform", () => {
  const cases = [
    { geckoName: "Firefox", brands: [], os: "mac", label: "Firefox", bundle: "org.mozilla.firefox", name: "Firefox" },
    { geckoName: "Firefox", brands: [], os: "win", label: "Firefox", bundle: "firefox.exe", name: "Firefox" },
    {
      geckoName: undefined,
      brands: ["Chromium", "Google Chrome"],
      os: "mac",
      label: "Chrome",
      bundle: "com.google.Chrome",
      name: "Google Chrome",
    },
    {
      geckoName: undefined,
      brands: ["Chromium", "Google Chrome"],
      os: "win",
      label: "Chrome",
      bundle: "chrome.exe",
      name: "Google Chrome",
    },
    {
      geckoName: undefined,
      brands: ["Chromium", "Microsoft Edge"],
      os: "mac",
      label: "Edge",
      bundle: "com.microsoft.edgemac",
      name: "Microsoft Edge",
    },
    {
      geckoName: undefined,
      brands: ["Chromium", "Microsoft Edge"],
      os: "win",
      label: "Edge",
      bundle: "msedge.exe",
      name: "Microsoft Edge",
    },
  ];
  for (const browserCase of cases) {
    assert.deepEqual(
      identifyBrowser({
        operatingSystem: browserCase.os,
        geckoBrowserName: browserCase.geckoName,
        userAgentBrands: browserCase.brands,
      }),
      {
        instanceLabel: browserCase.label,
        application: { bundle_identifier: browserCase.bundle, display_name: browserCase.name },
      },
      `${browserCase.label} on ${browserCase.os}`,
    );
  }
});

test("an unrecognised Chromium browser is named Chromium rather than as another browser", () => {
  const identity = identifyBrowser({ operatingSystem: "mac", geckoBrowserName: undefined, userAgentBrands: ["Brave"] });
  assert.equal(identity.instanceLabel, "Chromium");
  assert.equal(identity.application.display_name, "Chromium");
});

test("an excluded host matches itself and its subdomains, whatever its case, and nothing else", () => {
  const settings = { indexPrivateWindows: false, excludedUrlHosts: ["Bank.Example", ".health.example"] };
  for (const excluded of [
    "https://bank.example/",
    "https://ONLINE.bank.example/accounts?x=1",
    "http://bank.example:8443/",
    "https://records.health.example/",
    "https://health.example/",
  ]) {
    assert.ok(isUrlExcluded(excluded, settings), excluded);
  }
  for (const kept of [
    "https://notbank.example/",
    "https://bank.example.org/",
    "https://example.org/?next=bank.example",
    "about:blank",
    "not a url",
  ]) {
    assert.ok(!isUrlExcluded(kept, settings), kept);
  }
});

test("a URL that wraps another is judged by the URL it wraps", () => {
  const settings = { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] };
  for (const excluded of [
    "view-source:https://bank.example/account",
    "view-source:view-source:https://bank.example/",
    "about:reader?url=https%3A%2F%2Fbank.example%2Faccount",
    "blob:https://bank.example/0f0f",
    "blob:https://login.bank.example/0f0f",
  ]) {
    assert.deepEqual(judgeUrl(excluded, settings), { verdict: "excluded" }, excluded);
  }
  assert.deepEqual(judgeUrl("view-source:https://example.org/", settings), {
    verdict: "included",
    sentUrl: "view-source:https://example.org/",
  });
});

test("a page that shows another and names its address is judged by that address", () => {
  const settings = { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] };
  const encoded = "https%3A%2F%2Fonline.bank.example%2Faccount%3Fnumber%3D1";
  for (const viewer of [
    `read://https_online.bank.example/?url=${encoded}`,
    `chrome-distiller://0f0f_1/?title=Your%20balance&url=${encoded.toLowerCase()}`,
    "chrome-extension://0f0f/https://bank.example/statement.pdf",
    `chrome-extension://0f0f/viewer.html?file=${encoded}`,
    "moz-extension://0f0f/suspended.html#title=Your balance&uri=HTTPS://user:secret@BANK.example:8443/a",
    "filesystem:https://bank.example/temporary/statement.pdf",
  ]) {
    assert.deepEqual(judgeUrl(viewer, settings), { verdict: "excluded" }, viewer);
    assert.deepEqual(
      judgeUrl(viewer.replace(/bank\.example/giu, "news.example"), settings),
      { verdict: "included", sentUrl: undefined },
      viewer,
    );
  }
  for (const contents of ['data:text/html,<a href="https://bank.example/">a link</a>', "javascript:open('https://bank.example/')"]) {
    assert.deepEqual(judgeUrl(contents, settings), { verdict: "included", sentUrl: undefined }, contents);
  }
});

test("a URL of a scheme that cannot be read safely is kept but sent without its URL", () => {
  const settings = { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] };
  for (const unreadable of [
    "data:text/html,bank.example",
    "javascript:alert(1)",
    "about:reader",
    "about:reader?url=not%20a%20url",
    "not a url",
    "file:///Users/someone/notes.txt",
    "chrome://settings/",
    "edge://settings/",
    "moz-extension://0f0f/page.html",
    "chrome-extension://abc/page.html",
  ]) {
    assert.deepEqual(judgeUrl(unreadable, settings), { verdict: "included", sentUrl: undefined }, unreadable);
  }
  for (const kept of ["about:blank", "https://example.org/a", "wss://example.org/socket"]) {
    assert.deepEqual(judgeUrl(kept, settings), { verdict: "included", sentUrl: kept }, kept);
  }
});

test("a rule the file accepts keeps its effect though no site is likely to have its host, and is named", () => {
  // The browser reads the superscript plus as `+`, as a page's address may too.
  for (const [rule, page] of [
    ["a⁺b.example", "https://a+b.example/"],
    ["a⁺b.example", "https://online.a⁺b.example/"],
    ["a‼b.example", "https://a!!b.example/"],
  ] as const) {
    assert.ok(isUrlExcluded(page, { indexPrivateWindows: false, excludedUrlHosts: [rule] }), rule);
    const rules = readHostRules(["bank.example", rule]);
    assert.deepEqual(rules.kind === "rules" ? rules.doubtfulPositions : rules, [2]);
  }
});

test("a list of rules is refused by a rule's position, never by its text", () => {
  for (const rule of ["secret".repeat(60), { secret: "secret" }, ["secret"]]) {
    const rules = readHostRules(["bank.example", rule]);
    assert.ok(rules.kind === "refused");
    assert.ok(rules.reason.includes("rule 2 ") && !rules.reason.includes("secret"), rules.reason);
  }
});

test("rules and hosts written in Unicode or punycode match each other", () => {
  // The punycode form, read from the URL parser rather than written here,
  // since it holds a run of hyphens the typography check refuses in text.
  const punycodeHost = new URL("https://bänk.de/").hostname;
  assert.ok(punycodeHost.startsWith("xn"), punycodeHost);
  const unicodeRule = { indexPrivateWindows: false, excludedUrlHosts: ["bänk.de"] };
  const punycodeRule = { indexPrivateWindows: false, excludedUrlHosts: [punycodeHost] };
  for (const settings of [unicodeRule, punycodeRule]) {
    for (const url of ["https://bänk.de/", `https://${punycodeHost}/`, "https://online.BÄNK.de/"]) {
      assert.ok(isUrlExcluded(url, settings), `${url} under ${settings.excludedUrlHosts.join()}`);
    }
    assert.ok(!isUrlExcluded("https://bank.de/", settings));
  }
});

test("a user name and password in a URL are never sent", () => {
  const settings = { indexPrivateWindows: false, excludedUrlHosts: [] };
  assert.deepEqual(judgeUrl("https://someone:secret@example.org/path", settings), {
    verdict: "included",
    sentUrl: "https://example.org/path",
  });
});

/** Probes from test-T8's second round: each URL here must exclude the tab. */
const excludingForms = [
  "VIEW-SOURCE:https://bank.example/",
  "View-Source:HTTPS://BANK.EXAMPLE/",
  "view-source:blob:https://bank.example/x",
  "blob:view-source:https://bank.example/",
  "ABOUT:READER?url=https%3A%2F%2Fbank.example%2F",
  "about:Reader?url=https%3A%2F%2Fbank.example%2F",
  "about:reader?url=https%3A%2F%2Fsafe.example%2F&url=https%3A%2F%2Fbank.example%2F",
  "about:reader?foo=1&url=https%3A%2F%2Fbank.example%2F",
  "about:reader?URL=https%3A%2F%2Fbank.example%2F",
  "about:reader?url=about%3Areader%3Furl%3Dhttps%253A%252F%252Fbank.example%252F",
  "about:reader?url=view-source%3Ahttps%3A%2F%2Fbank.example%2F",
  "about:reader?url=https://bank.example/#frag",
  "jar:https://bank.example/x.jar!/y",
  "JAR:https://bank.example/x.jar!/y",
  "jar:view-source:https://bank.example/x.jar!/y",
  "https://user:pw@login.bank.example/",
  "wss://BANK.example:443/",
];

test("a wrapped, mixed case or repeated form of an excluded URL excludes the tab", () => {
  const settings = { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] };
  for (const url of excludingForms) {
    assert.deepEqual(judgeUrl(url, settings), { verdict: "excluded" }, url);
  }
});

/** Each form judgeUrl can send, holding a secret after a `?` or `#`, and what is sent of it. */
const trimmedForms: readonly (readonly [url: string, sentUrl: string | undefined])[] = [
  ["https://safe.example/search?q=secret", "https://safe.example/search"],
  ["https://safe.example/a#access_token=secret", "https://safe.example/a"],
  ["https://safe.example/a?q=secret#secret", "https://safe.example/a"],
  ["https://safe.example/a#secret?q=secret", "https://safe.example/a"],
  ["https://safe.example?q=secret", "https://safe.example"],
  ["https://safe.example/a?", "https://safe.example/a"],
  ["https://safe.example/a?q=\nsecret", "https://safe.example/a"],
  ["https://safe.example/a#", "https://safe.example/a"],
  ["wss://safe.example/socket?token=secret", "wss://safe.example/socket"],
  ["ftp://safe.example/file?secret", "ftp://safe.example/file"],
  ["https://someone:secret@safe.example/a?q=secret", "https://safe.example/a"],
  ["view-source:https://safe.example/a?q=secret#secret", "view-source:https://safe.example/a"],
  ["VIEW-SOURCE:https://safe.example/a?q=secret", "view-source:https://safe.example/a"],
  ["view-source:view-source:https://safe.example/?secret", "view-source:view-source:https://safe.example/"],
  ["view-source:https://someone:secret@safe.example/a?q=secret", "view-source:https://safe.example/a"],
  ["blob:https://safe.example/0f0f#secret", "blob:https://safe.example/0f0f"],
  ["blob:https://safe.example/0f0f?secret", "blob:https://safe.example/0f0f"],
  ["about:reader?url=https%3A%2F%2Fsafe.example%2Fa%3Fq%3Dsecret%23secret", "https://safe.example/a"],
  ["about:reader?url=https%3A%2F%2Fsomeone%3Asecret%40safe.example%2Fa", "https://safe.example/a"],
  ["about:reader?url=https%3A%2F%2Fsafe.example%2F&theme=secret#secret", "https://safe.example/"],
  ["about:reader?url=https%3A%2F%2Fsafe.example%2F&url=https%3A%2F%2Fother.example%2Fsecret", undefined],
  ["view-source:about:reader?url=https%3A%2F%2Fsafe.example%2F%3Fsecret", "view-source:https://safe.example/"],
  ["about:neterror?e=dnsNotFound&u=https%3A//safe.example/secret", "about:neterror"],
  ["about:blank#secret", "about:blank"],
  ["about:preferences#secret", "about:preferences"],
  ["jar:https://safe.example/x.jar!/y", "jar:https://safe.example/x.jar!/y"],
  ["jar:https://safe.example/x.jar!/y?secret", "jar:https://safe.example/x.jar!/y"],
  ["jar:https://safe.example/x.jar!/y#secret", "jar:https://safe.example/x.jar!/y"],
  // What follows the last separator is only the file while nothing before it opened a query.
  ["jar:https://safe.example/x.jar?token=secret!/secret", "jar:https://safe.example/x.jar"],
  ["jar:https://safe.example/x.jar!/y?next=!/secret", "jar:https://safe.example/x.jar!/y"],
  ["jar:jar:https://safe.example/x.jar?secret!/b!/secret", "jar:jar:https://safe.example/x.jar"],
  ["jar:https://someone:secret@safe.example/x.jar!/y", "jar:https://safe.example/x.jar!/y"],
];

test("no form of address is sent with anything after its ? or #, nor with the mark itself", () => {
  const settings = { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] };
  for (const [url, sentUrl] of trimmedForms) {
    assert.deepEqual(judgeUrl(url, settings), { verdict: "included", sentUrl }, url);
    assert.ok(sentUrl === undefined || !/[?#]|secret/u.test(sentUrl), url);
  }
});

test("an address naming an excluded page only after its ? is still excluded, not trimmed and sent", () => {
  const settings = { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] };
  for (const url of [
    "about:reader?url=https%3A%2F%2Fbank.example%2Fa%3Fq%3D1",
    "view-source:about:reader?url=https%3A%2F%2Fbank.example%2F",
    "chrome-extension://0f0f/viewer.html?file=https://bank.example/statement.pdf",
    "moz-extension://0f0f/suspended.html#uri=https://bank.example/",
  ]) {
    assert.deepEqual(judgeUrl(url, settings), { verdict: "excluded" }, url);
  }
});

test("a URL wrapped past the deepest the bridge unwraps drops the tab, title and all", () => {
  const settings = { indexPrivateWindows: false, excludedUrlHosts: [] };
  const wrapped = (depth: number): string => "view-source:".repeat(depth) + "https://safe.example/";
  assert.deepEqual(judgeUrl(wrapped(4), settings), { verdict: "included", sentUrl: wrapped(4) });
  for (const depth of [5, 9]) {
    assert.deepEqual(judgeUrl(wrapped(depth), settings), { verdict: "unknowable" }, String(depth));
  }
});
