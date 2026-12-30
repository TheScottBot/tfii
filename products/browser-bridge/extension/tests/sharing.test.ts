// How much of each tab is shared (T76): with nothing chosen exactly what
// extension 0.4.0 sent, and with less chosen no part of an address that the
// choice holds back, in the URL or in a title that is an address itself.

import * as assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { bridgeTimings } from "../src/browser-bridge.js";
import { judgeUrl, sharingChoices, type Sharing } from "../src/bridge-settings.js";
import { readStoredSettings, storedSettingsFor, storedSettingsKey } from "../src/extension-settings.js";
import type { ProvidedThing } from "../src/generated/protocol.js";
import {
  afterCoalescing,
  currentPort,
  lastStatus,
  reportedThings,
  sentChanges,
  snapshotThings,
  startWelcomedBridge,
  urlOf,
} from "./bridge-harness.js";
import { FakeBrowser } from "./fake-browser.js";

const nothingExcluded = { indexPrivateWindows: false, excludedUrlHosts: [] };

/** Tabs and the Things the extension's build of commit c93413b, version 0.4.0, sent for them. Not to be written afresh. */
const recorded = JSON.parse(
  readFileSync(new URL("../../../tests/fixtures/sharing-everything.json", import.meta.url), "utf8"),
) as {
  readonly tabs: readonly (readonly [title: string, url: string])[];
  readonly excludedUrlHosts: readonly string[];
  readonly things: readonly ProvidedThing[];
};

for (const [what, stored] of [
  ["nothing stored", undefined],
  ["settings stored by extension 0.4.0", { format_version: 1, index_private_windows: false, excluded_url_hosts: [] }],
  ["everything chosen", storedSettingsFor({ ...nothingExcluded, sharing: "everything" })],
] as const) {
  test(`with ${what}, what is sent is byte for byte what extension 0.4.0 sent`, async () => {
    const browser = new FakeBrowser("firefox", "mac");
    if (stored !== undefined) {
      browser.storage.holdQuietly(storedSettingsKey, stored);
    }
    const windowId = browser.openWindow({ quietly: true });
    recorded.tabs.forEach(([title, url], index) => {
      browser.openTab(windowId, title, url, { active: index === 0, quietly: true });
    });
    const running = await startWelcomedBridge(browser, { ...nothingExcluded, excludedUrlHosts: recorded.excludedUrlHosts });
    assert.equal(JSON.stringify(snapshotThings(currentPort(running))), JSON.stringify(recorded.things));
  });
}

test("the choice is stored only when it is not everything, so extension 0.4.0 still reads the rest", () => {
  const former = { format_version: 1, index_private_windows: false, excluded_url_hosts: [] };
  assert.deepEqual(storedSettingsFor({ ...nothingExcluded, sharing: "everything" }), former);
  assert.deepEqual(storedSettingsFor({ ...nothingExcluded, sharing: "site-only" }), { ...former, sharing: "site_only" });
  for (const sharing of sharingChoices) {
    const settings = { ...nothingExcluded, sharing };
    assert.deepEqual(readStoredSettings({ [storedSettingsKey]: storedSettingsFor(settings) }), { kind: "settings", settings });
  }
  const reading = readStoredSettings({ [storedSettingsKey]: { ...former, sharing: undefined } });
  assert.equal(reading.kind, "refused");
});

/** Addresses, and the site each is sent as where only the site is shared. */
const sites: readonly (readonly [url: string, site: string | undefined])[] = [
  ["https://example.org/a/b?q=secret#secret", "https://example.org/"],
  ["https://example.org", "https://example.org/"],
  ["HTTP://Example.org:8080/a", "http://example.org:8080/"],
  ["https://example.org:443/a", "https://example.org/"],
  ["http://[::1]:3000/a", "http://[::1]:3000/"],
  ["https://someone:secret@example.org/a", "https://example.org/"],
  ["https://bücher.example/a", new URL("https://bücher.example/").href],
  ["wss://example.org/socket", "wss://example.org/"],
  ["ftp://example.org/file", "ftp://example.org/"],
  ["view-source:view-source:https://example.org/a", "https://example.org/"],
  ["blob:https://example.org/0f0f", "https://example.org/"],
  ["jar:https://example.org/x.jar!/y", "https://example.org/"],
  // The archive is at the host before the `!/`, which a host may itself hold.
  ["jar:https://example.org!/secret", "https://example.org/"],
  ["about:reader?url=https%3A%2F%2Fexample.org%2Fa", "https://example.org/"],
  ["about:reader?url=https%3A%2F%2Fexample.org%2Fa&url=https%3A%2F%2Fother.example%2F", undefined],
  ["about:config", undefined],
  ["file:///Users/a/b.html", undefined],
  ["data:text/html,x", undefined],
  ["chrome-extension://abc/v.html?file=https%3A%2F%2Fexample.org%2Fx.pdf", undefined],
  ["not a url", undefined],
];

test("an address is sent as its site alone, or not at all, by the choice", () => {
  for (const [url, site] of sites) {
    assert.deepEqual(judgeUrl(url, { ...nothingExcluded, sharing: "site-only" }), { verdict: "included", sentUrl: site }, url);
    assert.deepEqual(judgeUrl(url, { ...nothingExcluded, sharing: "titles-only" }), { verdict: "included", sentUrl: undefined }, url);
  }
});

test("what is left out is judged on the whole address, whatever is shared", () => {
  for (const url of [
    "https://online.bank.example/a",
    "about:reader?url=https%3A%2F%2Fbank.example%2Fa",
    "chrome-extension://abc/v.html?file=https%3A%2F%2Fbank.example%2Fx.pdf",
    "jar:https://bank.example!/a",
  ]) {
    for (const sharing of sharingChoices) {
      assert.deepEqual(judgeUrl(url, { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"], sharing }), { verdict: "excluded" }, url);
    }
  }
  for (const sharing of sharingChoices) {
    assert.deepEqual(judgeUrl(`${"view-source:".repeat(5)}https://e.example/`, { ...nothingExcluded, sharing }), { verdict: "unknowable" });
  }
});

/** Titles, the address of the tab, and what is sent for each where only the site, and only titles, are shared. */
const titles: readonly (readonly [title: string, url: string, siteOnly: string, titlesOnly: string])[] = [
  // Titles that are addresses.
  ["example.org/secret/a?token=secret", "https://example.org/secret/a?token=secret", "example.org", "New tab"],
  ["example.org/my secret.txt", "https://www.example.org/my%20secret.txt", "example.org", "New tab"],
  ["example.org", "https://www.example.org/", "example.org", "New tab"],
  ["www.example.org", "https://example.org/", "www.example.org", "New tab"],
  ["example.org:8080/my secret.txt", "https://example.org:8080/my%20secret.txt", "example.org:8080", "New tab"],
  ["https://example.org/secret", "https://example.org/secret", "https://example.org/", "New tab"],
  ["https://someone:s secret@example.org/secret", "https://someone:s%20secret@example.org/secret", "https://example.org/", "New tab"],
  ["someone:secret@example.org/secret", "https://someone:secret@example.org/secret", "example.org", "New tab"],
  ["bücher.example/my secret.txt", new URL("https://bücher.example/my%20secret.txt").href, "bücher.example", "New tab"],
  ["\u202aexample.org/secret א\u202c", "https://example.org/secret%20%D7%90", "example.org", "New tab"],
  ["someone@example.org", "https://someone@example.org/", "example.org", "New tab"],
  ["someone@example.org/secret", "https://someone@example.org/secret", "example.org", "New tab"],
  ["example.org\\secret", "https://example.org/secret", "example.org", "New tab"],
  ["intranet/secret", "http://intranet/secret", "intranet", "New tab"],
  ["intranet/secret", "jar:http://intranet/secret", "intranet", "New tab"],
  ["localhost:8080", "http://localhost:8080/", "localhost:8080", "New tab"],
  ["[::1]:80/secret", "http://[::1]:80/secret", "[::1]:80", "New tab"],
  ["other.example/secret", "https://example.org/", "other.example", "New tab"],
  ["view-source:https://example.org/secret", "view-source:https://example.org/secret", "view-source:https://example.org/", "New tab"],
  ["view-source:example.org/a secret", "view-source:https://example.org/a%20secret", "view-source:example.org", "New tab"],
  ["e.example/my secret", "about:reader?url=https%3A%2F%2Fe.example%2Fmy%2520secret", "e.example", "New tab"],
  ["e.example/my secret.pdf", "chrome-extension://abc/v.html?file=https%3A%2F%2Fe.example%2Fmy%20secret.pdf", "e.example", "New tab"],
  ["blob:https://e.example/secret", "blob:https://e.example/secret", "https://e.example/", "New tab"],
  ["jar:https://e.example/a.jar!/secret", "jar:https://e.example/a.jar!/secret", "https://e.example/", "New tab"],
  // Addresses with no site.
  ["about:config", "about:config", "New tab", "New tab"],
  ["file:///Users/a/secret.html", "file:///Users/a/secret.html", "New tab", "New tab"],
  ["/Users/a/my secret.html", "file:///Users/a/my%20secret.html", "New tab", "New tab"],
  ["C:/a/secret.html", "file:///C:/a/secret.html", "New tab", "New tab"],
  // Titles a page or a file has of its own, which only read as addresses.
  ["Node.js", "https://nodejs.example/en", "Node.js", "Node.js"],
  ["report.pdf", "https://example.org/files/report.pdf", "report.pdf", "report.pdf"],
  ["notes.html", "file:///Users/a/notes.html", "notes.html", "notes.html"],
  ["ASP.NET/C# developer guide", "https://example.org/a", "ASP.NET/C# developer guide", "ASP.NET/C# developer guide"],
  ["1.5/2.0 review, part #3", "https://example.org/a", "1.5/2.0 review, part #3", "1.5/2.0 review, part #3"],
  ["java.util.List#add", "https://example.org/a", "java.util.List", "java.util.List"],
  ["Your order / example.org", "https://example.org/orders/1", "Your order / example.org", "Your order / example.org"],
];

const siteOnly = { ...nothingExcluded, sharing: "site-only" } as const;
const titlesOnly = { ...nothingExcluded, sharing: "titles-only" } as const;

for (const [title, url, siteTitle, bareTitle] of titles) {
  test(`a tab at ${url} titled ${JSON.stringify(title)} is titled by the choice`, async () => {
    for (const [settings, sentTitle] of [
      [siteOnly, siteTitle],
      [titlesOnly, bareTitle],
    ] as const) {
      const browser = new FakeBrowser("firefox", "mac");
      browser.storage.holdSettings(settings);
      const windowId = browser.openWindow({ quietly: true });
      browser.openTab(windowId, title, url, { active: true, quietly: true });
      const running = await startWelcomedBridge(browser);
      const things = snapshotThings(currentPort(running));
      assert.deepEqual(things.map((thing) => thing.details.title), [sentTitle, sentTitle]);
      assert.equal(sentTitle === title || !JSON.stringify(things).includes("secret"), true);
    }
  });
}

/** Everything the current port was sent, as text. */
function postedText(running: Awaited<ReturnType<typeof startWelcomedBridge>>): string {
  return JSON.stringify(currentPort(running).posted);
}

test("a name that may be the address of the page before is held back until the next page has loaded", async () => {
  const browser = new FakeBrowser("firefox", "mac");
  browser.storage.holdSettings(titlesOnly);
  const windowId = browser.openWindow({ quietly: true });
  const moving = browser.openTab(windowId, "before.example", "https://before.example/", { active: true, quietly: true });
  const running = await startWelcomedBridge(browser);
  browser.navigateTab(moving, "https://next.example/");
  await afterCoalescing(running);
  assert.ok(!postedText(running).includes("before.example"));
  browser.finishLoading(moving);
  await afterCoalescing(running);
  assert.equal(reportedThings(currentPort(running)).get(`tab-${String(moving)}`)?.details.title, "before.example");
});

/** The bridge once a tab titled with its address has gone on to another page that has given no title yet. */
async function movedOnFrom(
  title: string,
  url: string,
  settings: Parameters<FakeBrowser["storage"]["holdSettings"]>[0],
): Promise<{ readonly running: Awaited<ReturnType<typeof startWelcomedBridge>>; readonly sentTitle: string | undefined }> {
  const browser = new FakeBrowser("firefox", "mac");
  browser.storage.holdSettings(settings);
  const windowId = browser.openWindow({ quietly: true });
  const moving = browser.openTab(windowId, title, url, { active: true, quietly: true });
  const running = await startWelcomedBridge(browser);
  browser.navigateTab(moving, "https://next.example/");
  await afterCoalescing(running);
  return { running, sentTitle: reportedThings(currentPort(running)).get(`tab-${String(moving)}`)?.details.title };
}

for (const [title, url] of [
  ["intranet/secret", "http://intranet/secret"],
  ["/Users/a/my secret.html", "file:///Users/a/my%20secret.html"],
] as const) {
  test(`the title ${JSON.stringify(title)}, left from the page before, gives none of its path`, async () => {
    for (const settings of [siteOnly, titlesOnly]) {
      const { running } = await movedOnFrom(title, url, settings);
      assert.ok(!postedText(running).includes("secret"), settings.sharing);
    }
  });
}

test("a changed choice sends every tab it touches again at once, and choosing everything brings all back", async () => {
  const browser = new FakeBrowser("firefox", "mac");
  const windowId = browser.openWindow({ quietly: true });
  const page = browser.openTab(windowId, "Docs", "https://example.org/secret", { active: true, quietly: true });
  const untitled = browser.openTab(windowId, "example.org/secret", "https://example.org/secret", { quietly: true });
  const running = await startWelcomedBridge(browser);
  const shown = (): (string | undefined)[][] =>
    [page, untitled].map((tabId) => {
      const thing = reportedThings(currentPort(running)).get(`tab-${String(tabId)}`);
      return [thing?.details.title, urlOf(thing)];
    });
  const before = JSON.stringify([...reportedThings(currentPort(running))]);
  const steps: readonly (readonly [Sharing, (string | undefined)[][]])[] = [
    ["site-only", [["Docs", "https://example.org/"], ["example.org", "https://example.org/"]]],
    ["titles-only", [["Docs", undefined], ["New tab", undefined]]],
  ];
  for (const [sharing, expected] of steps) {
    const sentBefore = sentChanges(currentPort(running)).length;
    browser.storage.changeSettings({ ...nothingExcluded, sharing });
    // With no turn of the event loop between: the change is sent as it is heard.
    assert.deepEqual(shown(), expected, sharing);
    const sent = sentChanges(currentPort(running)).slice(sentBefore);
    assert.deepEqual(sent.map((change) => change.change), ["changed", "changed"]);
    assert.ok(!JSON.stringify(sent).includes("secret"));
  }
  assert.equal(reportedThings(currentPort(running)).get(`tab-${String(page)}`)?.details.metadata, undefined);
  browser.storage.changeSettings(nothingExcluded);
  assert.equal(JSON.stringify([...reportedThings(currentPort(running))]), before);
  assert.deepEqual(lastStatus(running), { state: "healthy" });
});

test("where only the site is shared, a tab that moves within it sends nothing", async () => {
  const browser = new FakeBrowser("firefox", "mac");
  browser.storage.holdSettings(siteOnly);
  const windowId = browser.openWindow({ quietly: true });
  const moving = browser.openTab(windowId, "Docs", "https://example.org/a", { active: true, quietly: true });
  const running = await startWelcomedBridge(browser);
  browser.navigateTab(moving, "https://example.org/secret");
  await running.scheduler.advance(bridgeTimings.resyncIntervalMilliseconds);
  assert.deepEqual(sentChanges(currentPort(running)), []);
  assert.ok(!postedText(running).includes("secret"));
});

for (const [title, url, cut] of [
  ["intranet/a?token=secret", "http://intranet/a?token=secret", "intranet/a"],
  ["old.example/my page?token=secret", "https://old.example/my%20page?token=secret", "old.example/my page"],
  ["/Users/a/page?token=secret", "file:///Users/a/page?token=secret", "/Users/a/page"],
] as const) {
  test(`with everything shared, the title ${JSON.stringify(title)} stays cut while the next page loads`, async () => {
    const { running, sentTitle } = await movedOnFrom(title, url, nothingExcluded);
    assert.equal(sentTitle, cut);
    assert.ok(!postedText(running).includes("secret"));
  });
}
