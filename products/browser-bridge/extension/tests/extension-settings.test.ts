// The settings the extension holds in its own storage (T71): the
// configuration file can add to what they leave out and never take from it,
// nothing is reported until both are known, and settings that cannot be read
// report nothing but the problem.

import * as assert from "node:assert/strict";
import { test } from "node:test";
import { bridgeTimings } from "../src/browser-bridge.js";
import { isUrlExcluded, settingsBounds, type BridgeSettings } from "../src/bridge-settings.js";
import {
  hostsTogether,
  readHostLines,
  readStoredSettings,
  settingsTogether,
  storedSettingsFor,
  storedSettingsKey,
} from "../src/extension-settings.js";
import { fileSettingsPortName, readFileSettingsReport } from "../src/file-settings-channel.js";
import {
  currentPort,
  lastStatus,
  methodsPosted,
  reportedThings,
  sentChanges,
  settingsMessageFor,
  snapshotThings,
  startBridge,
  startWelcomedBridge,
  welcomeFor,
  type RunningBridge,
} from "./bridge-harness.js";
import { FakeBrowser, FakeExtensionPort, optionsPageUrl, settled } from "./fake-browser.js";

const nothingExcluded: BridgeSettings = { indexPrivateWindows: false, excludedUrlHosts: [] };
const bankExcluded: BridgeSettings = { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] };
const newsExcluded: BridgeSettings = { indexPrivateWindows: false, excludedUrlHosts: ["news.example"] };
const privateAllowed: BridgeSettings = { indexPrivateWindows: true, excludedUrlHosts: [] };

/** A browser with a tab at a bank, one at a news site, one at a shop, and a private window with one tab. */
function browserWithSites(): FakeBrowser {
  const browser = new FakeBrowser("firefox", "mac");
  const windowId = browser.openWindow({ quietly: true });
  browser.openTab(windowId, "Shop", "https://shop.example/", { active: true, quietly: true });
  browser.openTab(windowId, "News", "https://news.example/", { quietly: true });
  browser.openTab(windowId, "Balance", "https://online.bank.example/", { quietly: true });
  const privateWindow = browser.openWindow({ incognito: true, quietly: true });
  browser.openTab(privateWindow, "Secret", "https://secret.example/", { active: true, quietly: true });
  return browser;
}

/** The titles of the tabs the daemon holds. */
function tabTitles(running: RunningBridge): string[] {
  return [...reportedThings(currentPort(running)).values()]
    .filter((thing) => thing.local_id.startsWith("tab-"))
    .map((thing) => thing.details.title)
    .sort();
}

function statusDetail(running: RunningBridge): string {
  const status = lastStatus(running);
  assert.equal(status?.["state"], "degraded");
  return String(status?.["detail"]);
}

test("a host is left out when the extension or the file names it", async () => {
  const browser = browserWithSites();
  browser.storage.holdSettings(bankExcluded);
  const running = await startWelcomedBridge(browser, newsExcluded);
  assert.deepEqual(tabTitles(running), ["Shop"]);
  assert.deepEqual(lastStatus(running), { state: "healthy" });
});

test("nothing the native host sends brings back a host the extension leaves out", async () => {
  const browser = browserWithSites();
  browser.storage.holdSettings(bankExcluded);
  const running = await startWelcomedBridge(browser, privateAllowed);
  assert.deepEqual(tabTitles(running), ["News", "Shop"]);
  for (const message of [
    settingsMessageFor(nothingExcluded),
    settingsMessageFor(nothingExcluded, "the file is not JSON, at line 1, column 2"),
    settingsMessageFor(privateAllowed),
  ]) {
    currentPort(running).hostSends(message);
    await settled();
    assert.deepEqual(tabTitles(running), ["News", "Shop"]);
  }
});

for (const [own, file] of [
  [false, false],
  [false, true],
  [true, false],
  [true, true],
] as const) {
  test(`with private windows ${own ? "on" : "off"} in the extension and ${file ? "on" : "off"} in the file, they are ${own && file ? "reported" : "left out"}`, async () => {
    const browser = browserWithSites();
    browser.storage.holdSettings({ indexPrivateWindows: own, excludedUrlHosts: [] });
    const running = await startWelcomedBridge(browser, { indexPrivateWindows: file, excludedUrlHosts: [] });
    assert.equal(tabTitles(running).includes("Secret"), own && file);
    assert.equal(snapshotThings(currentPort(running)).filter((thing) => thing.local_id.startsWith("window-")).length, own && file ? 2 : 1);
  });
}

test("an extension whose options were never set leaves the file's rules as they were", async () => {
  const running = await startWelcomedBridge(browserWithSites(), bankExcluded);
  assert.deepEqual(tabTitles(running), ["News", "Shop"]);
});

test("nothing is reported until the extension's own settings are read, though the host's have come", async () => {
  const browser = browserWithSites();
  browser.storage.holdSettings(bankExcluded);
  browser.storage.readBehaviour = "settles-when-released";
  const running = await startWelcomedBridge(browser, nothingExcluded);
  assert.deepEqual(methodsPosted(running), ["hello"]);
  browser.storage.releaseReads();
  await settled();
  assert.deepEqual(methodsPosted(running), ["hello", "provider.snapshot", "provider.status"]);
  assert.deepEqual(tabTitles(running), ["News", "Shop"]);
});

test("a host that sends no settings still leaves the extension's own in force", async () => {
  const browser = browserWithSites();
  browser.storage.holdSettings({ indexPrivateWindows: true, excludedUrlHosts: ["bank.example"] });
  const running = await startBridge(browser);
  currentPort(running).hostSends(welcomeFor(7));
  await settled();
  assert.deepEqual(methodsPosted(running), ["hello"]);
  await running.scheduler.advance(bridgeTimings.settingsDeadlineMilliseconds);
  assert.deepEqual(tabTitles(running), ["News", "Shop"]);
});

test("a storage that never answers is shown as a problem, and its answer taken when it comes", async () => {
  const browser = browserWithSites();
  browser.storage.holdSettings(bankExcluded);
  browser.storage.readBehaviour = "settles-when-released";
  const running = await startWelcomedBridge(browser, nothingExcluded);
  await running.scheduler.advance(bridgeTimings.settingsDeadlineMilliseconds);
  assert.deepEqual(snapshotThings(currentPort(running)), []);
  assert.ok(statusDetail(running).includes("extension's own settings"));
  browser.storage.releaseReads();
  await settled();
  assert.deepEqual(tabTitles(running), ["News", "Shop"]);
  assert.deepEqual(lastStatus(running), { state: "healthy" });
});

test("a storage that cannot be read reports nothing but the problem, and is read again at the next resync", async () => {
  const browser = browserWithSites();
  browser.storage.holdSettings(bankExcluded);
  browser.storage.readBehaviour = "fails";
  const running = await startWelcomedBridge(browser, nothingExcluded);
  assert.deepEqual(snapshotThings(currentPort(running)), []);
  assert.ok(statusDetail(running).includes("no window or tab is reported"));
  assert.ok(running.log.lines.some((line) => line[0] === "error" && String(line[1]).includes("own settings")));
  browser.storage.readBehaviour = "succeeds";
  await running.scheduler.advance(bridgeTimings.resyncIntervalMilliseconds);
  assert.deepEqual(tabTitles(running), ["News", "Shop"]);
  assert.deepEqual(lastStatus(running), { state: "healthy" });
});

const validStored = storedSettingsFor(bankExcluded) as Record<string, unknown>;

/** Values the storage may hold that are no settings, each with what it is. */
const invalidStored: readonly (readonly [string, unknown])[] = [
  ["null", null],
  ["text", "bank.example"],
  ["an empty record", {}],
  ["a later version", { ...validStored, format_version: 2 }],
  ["a name it does not have", { ...validStored, extra: true }],
  ["private windows as text", { ...validStored, index_private_windows: "false" }],
  ["a sharing choice it does not know", { ...validStored, sharing: "secret" }],
  ["a sharing choice that is null", { ...validStored, sharing: null }],
  ["a sharing choice as a list", { ...validStored, sharing: ["everything"] }],
  ["hosts as text", { ...validStored, excluded_url_hosts: "secret-bank.example" }],
  ["a host that is a number", { ...validStored, excluded_url_hosts: ["bank.example", 7] }],
  ["a host the browser cannot read", { ...validStored, excluded_url_hosts: ["bank.example", "secret bank.example"] }],
  ["a host with a wildcard", { ...validStored, excluded_url_hosts: ["*.secret-bank.example"] }],
  [
    "too many hosts",
    {
      ...validStored,
      excluded_url_hosts: Array.from({ length: settingsBounds.maximumExcludedUrlHosts + 1 }, (_, index) => `h${String(index)}.example`),
    },
  ],
];

for (const [what, value] of invalidStored) {
  test(`stored settings that are ${what} report nothing but the problem, with no rule's text`, async () => {
    const browser = browserWithSites();
    browser.storage.holdQuietly(storedSettingsKey, value);
    const running = await startWelcomedBridge(browser, nothingExcluded);
    assert.deepEqual(snapshotThings(currentPort(running)), []);
    const shown = statusDetail(running) + JSON.stringify(running.log.lines);
    assert.ok(shown.includes("no window or tab is reported"), shown);
    assert.ok(!/secret|bank/u.test(shown), shown);
  });
}

test("a stored rule that cannot be read is named by its position", () => {
  const reading = readStoredSettings({ [storedSettingsKey]: { ...validStored, excluded_url_hosts: ["bank.example", "a b"] } });
  assert.ok(reading.kind === "refused");
  assert.match(reading.reason, /rule 2/u);
});

test("a change of the extension's settings re-judges every window and tab at once", async () => {
  const browser = browserWithSites();
  const running = await startWelcomedBridge(browser, privateAllowed);
  assert.deepEqual(tabTitles(running), ["Balance", "News", "Shop"]);
  browser.storage.changeSettings(bankExcluded);
  // With no turn of the event loop between: the change is sent as it is heard.
  assert.deepEqual(tabTitles(running), ["News", "Shop"]);
  browser.storage.changeSettings(privateAllowed);
  assert.deepEqual(tabTitles(running), ["Balance", "News", "Secret", "Shop"]);
  browser.storage.store(storedSettingsKey, "damaged");
  assert.deepEqual([...reportedThings(currentPort(running)).keys()], []);
  assert.ok(statusDetail(running).includes("extension's own settings"));
  browser.storage.changeSettings(nothingExcluded);
  assert.deepEqual(tabTitles(running), ["Balance", "News", "Shop"]);
  assert.deepEqual(lastStatus(running), { state: "healthy" });
});

test("the stored settings removed are the defaults at once, beside the file's", async () => {
  const browser = browserWithSites();
  browser.storage.holdSettings({ indexPrivateWindows: true, excludedUrlHosts: ["bank.example"] });
  const running = await startWelcomedBridge(browser, { indexPrivateWindows: true, excludedUrlHosts: ["news.example"] });
  assert.deepEqual(tabTitles(running), ["Secret", "Shop"]);
  browser.storage.remove(storedSettingsKey);
  assert.deepEqual(tabTitles(running), ["Balance", "Shop"]);
  assert.deepEqual(lastStatus(running), { state: "healthy" });
});

test("a change heard while the storage is still being read is not undone by the older answer", async () => {
  const browser = browserWithSites();
  browser.storage.readBehaviour = "settles-when-released";
  const running = await startWelcomedBridge(browser, nothingExcluded);
  browser.storage.changeSettings(bankExcluded);
  browser.storage.releaseReads();
  await settled();
  assert.deepEqual(tabTitles(running), ["News", "Shop"]);
});

test("a change of another value, or in another storage area, changes nothing", async () => {
  const browser = browserWithSites();
  browser.storage.holdSettings(bankExcluded);
  const running = await startWelcomedBridge(browser, nothingExcluded);
  browser.storage.store("other", 1);
  browser.storage.onChanged.fire({ [storedSettingsKey]: { newValue: storedSettingsFor(nothingExcluded) } }, "sync");
  await settled();
  assert.deepEqual(sentChanges(currentPort(running)), []);
});

test("good settings of the extension do not bring back what a refused file with no good copy withholds", async () => {
  const browser = browserWithSites();
  const running = await startBridge(browser);
  currentPort(running).hostSends({
    jsonrpc: "2.0",
    method: "bridge.settings",
    params: { version: { major: 1, minor: 0 }, configuration_problem: "the file is not JSON, at line 1, column 2" },
  });
  currentPort(running).hostSends(welcomeFor(7));
  await settled();
  browser.storage.changeSettings(bankExcluded);
  await settled();
  assert.deepEqual([...reportedThings(currentPort(running)).keys()], []);
  assert.ok(statusDetail(running).includes("configuration file is refused"));
});

test("hosts from both are held once, however they are written, and both still match", () => {
  const together = settingsTogether(
    { indexPrivateWindows: true, excludedUrlHosts: ["Bank.example", "bänk.example"], sharing: "site-only" },
    { indexPrivateWindows: true, excludedUrlHosts: [".bank.example", new URL("https://bänk.example/").hostname, "news.example"] },
  );
  assert.deepEqual(together, {
    indexPrivateWindows: true,
    excludedUrlHosts: ["Bank.example", "bänk.example", "news.example"],
    sharing: "site-only",
  });
  assert.ok(isUrlExcluded("https://online.bank.example/", together));
  assert.deepEqual(hostsTogether(["a b", "a b"], ["c.example"]), ["a b", "c.example"]);
});

test("hosts typed one per line are read by the bridge's own rule, and a refusal names lines and no host", () => {
  assert.deepEqual(readHostLines(" bank.example \r\n\n\tBänk.example\rnews.example\nBANK.example."), {
    kind: "hosts",
    hosts: ["bank.example", "Bänk.example", "news.example"],
  });
  assert.deepEqual(readHostLines("\n \n"), { kind: "hosts", hosts: [] });
  for (const unreadable of [
    "https://bank.example",
    "bank.example/account",
    "bank.example:443",
    "*.bank.example",
    "bank.example, news.example",
    "bank.example,news.example",
    "someone@bank.example",
    "bank..example",
    "a⁺b.example",
    "a".repeat(settingsBounds.maximumHostRuleScalars + 1),
  ]) {
    const reading = readHostLines(`good.example\n\n${unreadable}\n`);
    assert.ok(reading.kind === "refused", unreadable);
    assert.ok(reading.reason.startsWith("line 3 is not a host name"), reading.reason);
  }
  const several = readHostLines("a b\ngood.example\nc d");
  assert.ok(several.kind === "refused" && several.reason.startsWith("lines 1, 3 are not host names"));
  const lines = (count: number): string => Array.from({ length: count }, (_, index) => `h${String(index)}.example`).join("\n");
  assert.equal(readHostLines(lines(settingsBounds.maximumExcludedUrlHosts)).kind, "hosts");
  assert.equal(readHostLines(lines(settingsBounds.maximumExcludedUrlHosts + 1)).kind, "refused");
});

test("the options page is told the file's settings as it connects and at each change", async () => {
  const browser = browserWithSites();
  const running = await startBridge(browser);
  const page = new FakeExtensionPort(fileSettingsPortName);
  browser.onConnect.fire(page);
  currentPort(running).hostSends(settingsMessageFor(bankExcluded));
  currentPort(running).hostSends(settingsMessageFor(nothingExcluded, "the file is not JSON, at line 1, column 2"));
  assert.deepEqual(page.posted, [
    { state: "unknown" },
    { state: "known", settings: bankExcluded, fileRefused: false },
    { state: "known", settings: bankExcluded, fileRefused: true },
  ]);
  for (const message of page.posted) {
    assert.deepEqual(readFileSettingsReport(message), message);
  }
  page.hostCloses();
  currentPort(running).hostSends(settingsMessageFor(newsExcluded));
  assert.equal(page.posted.length, 3);
});

test("only the extension's own pages are told anything, and nothing they send is taken", async () => {
  const browser = browserWithSites();
  const running = await startWelcomedBridge(browser, bankExcluded);
  for (const port of [
    new FakeExtensionPort(fileSettingsPortName, { id: "another", url: optionsPageUrl }),
    new FakeExtensionPort(fileSettingsPortName, { id: browser.runtime.id, url: "https://page.example/" }),
    new FakeExtensionPort(fileSettingsPortName, {}),
    new FakeExtensionPort("another-name"),
  ]) {
    browser.onConnect.fire(port);
    assert.deepEqual(port.posted, []);
    assert.ok(port.disconnected);
  }
  const page = new FakeExtensionPort(fileSettingsPortName);
  browser.onConnect.fire(page);
  page.hostSends(settingsMessageFor(nothingExcluded));
  await settled();
  assert.deepEqual(tabTitles(running), ["News", "Shop"]);
  assert.equal(page.posted.length, 1);
});

test("a report the page cannot read whole is refused", () => {
  const known = { state: "known", settings: bankExcluded, fileRefused: false };
  assert.deepEqual(readFileSettingsReport(known), known);
  for (const message of [
    undefined,
    null,
    "known",
    [],
    { state: "other" },
    { state: "unknown", extra: 1 },
    { ...known, extra: 1 },
    { ...known, fileRefused: "no" },
    { ...known, settings: undefined },
    { ...known, settings: { ...bankExcluded, extra: 1 } },
    { ...known, settings: { indexPrivateWindows: 1, excludedUrlHosts: [] } },
    { ...known, settings: { indexPrivateWindows: false, excludedUrlHosts: [7] } },
    { ...known, settings: { indexPrivateWindows: false, excludedUrlHosts: ["a".repeat(settingsBounds.maximumHostRuleScalars + 1)] } },
  ]) {
    assert.equal(readFileSettingsReport(message), undefined, JSON.stringify(message));
  }
});
