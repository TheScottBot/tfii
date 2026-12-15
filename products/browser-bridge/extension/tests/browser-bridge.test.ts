// The extension against a fake browser (WE8): the session it opens, the
// snapshot it sends, the changes for a tab added, retitled, moved and
// closed, private window exclusion, URL host exclusion, and focusing.

import * as assert from "node:assert/strict";
import { test } from "node:test";
import { protocolVersion, stringLengthBounds } from "../src/generated/protocol.js";
import {
  afterCoalescing,
  bridgeValues,
  changeMessageCount,
  currentPort,
  postedMessages,
  sentChanges,
  snapshotThings,
  startBridge,
  startWelcomedBridge,
  thingByLocalId,
  urlOf,
} from "./bridge-harness.js";
import { FakeBrowser } from "./fake-browser.js";

function browserWithOneWindow(): { browser: FakeBrowser; windowId: number; tabId: number } {
  const browser = new FakeBrowser("firefox", "mac");
  const windowId = browser.openWindow({ quietly: true });
  const tabId = browser.openTab(windowId, "StopBath / Actions", "https://example.org/stopbath/actions", {
    active: true,
    quietly: true,
  });
  return { browser, windowId, tabId };
}

test("the hello names the bridge, both kinds with session continuity, and the browser as its instance", async () => {
  const { browser } = browserWithOneWindow();
  const running = await startBridge(browser);
  assert.deepEqual(browser.connectedHostNames, [bridgeValues.nativeHostName]);
  const [hello] = postedMessages(currentPort(running));
  assert.deepEqual(hello, {
    jsonrpc: "2.0",
    id: 1,
    method: "hello",
    params: {
      role: "provider",
      // The version this build speaks, from the schema through the generator.
      protocol: { major: protocolVersion.major, minor: protocolVersion.minor },
      provider_id: bridgeValues.providerId,
      display_name: bridgeValues.providerDisplayName,
      instance_label: "Firefox",
      kinds: [
        { kind: bridgeValues.windowKind, continuity: "session", display_name: bridgeValues.windowKindDisplayName },
        { kind: bridgeValues.tabKind, continuity: "session", display_name: bridgeValues.tabKindDisplayName },
      ],
      can_focus: true,
    },
  });
});

test("nothing but the hello is sent before the welcome", async () => {
  const { browser } = browserWithOneWindow();
  const running = await startBridge(browser);
  browser.retitleTab(2, "Renamed");
  await afterCoalescing(running);
  assert.equal(postedMessages(currentPort(running)).length, 1);
});

test("after the welcome the snapshot holds each window and its tabs, then the status is healthy", async () => {
  const { browser, windowId, tabId } = browserWithOneWindow();
  const running = await startWelcomedBridge(browser);
  const messages = postedMessages(currentPort(running));
  const methods = messages.map((message) => message["method"]);
  assert.deepEqual(methods, ["hello", "provider.snapshot", "provider.status"]);
  assert.deepEqual(messages[2], { jsonrpc: "2.0", method: "provider.status", params: { status: { state: "healthy" } } });
  const application = { bundle_identifier: "org.mozilla.firefox", display_name: "Firefox" };
  assert.deepEqual(snapshotThings(currentPort(running)), [
    {
      local_id: `window-${String(windowId)}`,
      details: {
        title: "StopBath / Actions",
        kind: bridgeValues.windowKind,
        application,
        focusable: { state: "focusable" },
        anchors: { bounds: { x: 40, y: 30, width: 1200, height: 800 } },
      },
    },
    {
      local_id: `tab-${String(tabId)}`,
      parent_local_id: `window-${String(windowId)}`,
      details: {
        title: "StopBath / Actions",
        kind: bridgeValues.tabKind,
        application,
        focusable: { state: "focusable" },
        metadata: [{ name: "url", value: "https://example.org/stopbath/actions", searchable: true }],
      },
    },
  ]);
});

test("a tab added is reported as one Thing added under its window", async () => {
  const { browser, windowId } = browserWithOneWindow();
  const running = await startWelcomedBridge(browser);
  const added = browser.openTab(windowId, "New tab title", "https://example.org/new");
  await afterCoalescing(running);
  assert.deepEqual(sentChanges(currentPort(running)), [
    {
      change: "added",
      thing: {
        local_id: `tab-${String(added)}`,
        parent_local_id: `window-${String(windowId)}`,
        details: {
          title: "New tab title",
          kind: bridgeValues.tabKind,
          application: { bundle_identifier: "org.mozilla.firefox", display_name: "Firefox" },
          focusable: { state: "focusable" },
          metadata: [{ name: "url", value: "https://example.org/new", searchable: true }],
        },
      },
    },
  ]);
});

test("a tab retitled many times within one interval is reported changed once, with its window", async () => {
  const { browser, windowId, tabId } = browserWithOneWindow();
  const running = await startWelcomedBridge(browser);
  for (const title of ["Loading", "Still loading", "Loaded"]) {
    browser.retitleTab(tabId, title);
  }
  await afterCoalescing(running);
  const port = currentPort(running);
  assert.equal(changeMessageCount(port), 1);
  const changes = sentChanges(port);
  // The window takes its active tab's title, so it changes too.
  assert.deepEqual(
    changes.map((change) => [change.change, change.change === "removed" ? change.local_id : change.thing.local_id]),
    [
      ["changed", `window-${String(windowId)}`],
      ["changed", `tab-${String(tabId)}`],
    ],
  );
  for (const change of changes) {
    assert.ok(change.change === "changed" && change.thing.details.title === "Loaded");
  }
});

test("a tab moved within its window changes nothing", async () => {
  const { browser, windowId } = browserWithOneWindow();
  const second = browser.openTab(windowId, "Second", "https://example.org/second", { quietly: true });
  const running = await startWelcomedBridge(browser);
  browser.moveTabWithinItsWindow(second);
  await afterCoalescing(running);
  assert.equal(changeMessageCount(currentPort(running)), 0);
});

test("a tab moved to another window is reported changed with its new parent", async () => {
  const { browser, windowId } = browserWithOneWindow();
  const second = browser.openTab(windowId, "Second", "https://example.org/second", { quietly: true });
  const otherWindow = browser.openWindow({ quietly: true });
  browser.openTab(otherWindow, "Other", "https://example.org/other", { active: true, quietly: true });
  const running = await startWelcomedBridge(browser);
  browser.moveTabToWindow(second, otherWindow);
  await afterCoalescing(running);
  const changes = sentChanges(currentPort(running));
  assert.equal(changes.length, 1);
  const [moved] = changes;
  assert.ok(moved?.change === "changed");
  assert.equal(moved.thing.local_id, `tab-${String(second)}`);
  assert.equal(moved.thing.parent_local_id, `window-${String(otherWindow)}`);
});

test("a tab closed is reported removed, and a closed window's tabs are removed before it", async () => {
  const { browser, windowId, tabId } = browserWithOneWindow();
  const second = browser.openTab(windowId, "Second", "https://example.org/second", { quietly: true });
  const running = await startWelcomedBridge(browser);
  browser.closeTab(second);
  await afterCoalescing(running);
  assert.deepEqual(sentChanges(currentPort(running)), [{ change: "removed", local_id: `tab-${String(second)}` }]);
  browser.closeWindow(windowId);
  await afterCoalescing(running);
  assert.deepEqual(sentChanges(currentPort(running)).slice(1), [
    { change: "removed", local_id: `tab-${String(tabId)}` },
    { change: "removed", local_id: `window-${String(windowId)}` },
  ]);
});

test("a private window and its tabs are never reported by default", async () => {
  const { browser } = browserWithOneWindow();
  const privateWindow = browser.openWindow({ incognito: true, quietly: true });
  browser.openTab(privateWindow, "Private page", "https://example.org/private", { active: true, quietly: true });
  const running = await startWelcomedBridge(browser);
  const reported = snapshotThings(currentPort(running)).map((thing) => thing.local_id);
  assert.equal(reported.length, 2);
  assert.ok(!reported.some((localId) => localId.endsWith(`-${String(privateWindow)}`)));
  const laterWindow = browser.openWindow({ incognito: true });
  browser.openTab(laterWindow, "Another private page", "https://example.org/private-two", { active: true });
  await afterCoalescing(running);
  assert.equal(changeMessageCount(currentPort(running)), 0);
});

test("a private window is reported when the configuration enables it", async () => {
  const browser = new FakeBrowser("chrome", "mac");
  const privateWindow = browser.openWindow({ incognito: true, quietly: true });
  browser.openTab(privateWindow, "Private page", "https://example.org/private", { active: true, quietly: true });
  const running = await startWelcomedBridge(browser, { indexPrivateWindows: true, excludedUrlHosts: [] });
  assert.equal(snapshotThings(currentPort(running)).length, 2);
});

test("a tab on an excluded host is not reported, and its title does not become its window's", async () => {
  const browser = new FakeBrowser("edge", "win");
  const windowId = browser.openWindow({ quietly: true });
  const bankTab = browser.openTab(windowId, "Your balance", "https://online.bank.example/accounts", {
    active: true,
    quietly: true,
  });
  browser.openTab(windowId, "News", "https://news.example/", { quietly: true });
  const running = await startWelcomedBridge(browser, { indexPrivateWindows: false, excludedUrlHosts: ["Bank.Example"] });
  const things = snapshotThings(currentPort(running));
  assert.equal(thingByLocalId(things, `tab-${String(bankTab)}`), undefined);
  const window = thingByLocalId(things, `window-${String(windowId)}`);
  assert.ok(window !== undefined);
  assert.notEqual(window.details.title, "Your balance");
  assert.equal(window.details.title, "Edge window");
});

test("a tab navigating to an excluded host is reported removed, and back again added", async () => {
  const { browser, tabId } = browserWithOneWindow();
  const second = browser.openTab(1, "Second", "https://example.org/second", { quietly: true });
  const running = await startWelcomedBridge(browser, { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] });
  browser.navigateTab(second, "https://bank.example/login");
  await afterCoalescing(running);
  assert.deepEqual(sentChanges(currentPort(running)), [{ change: "removed", local_id: `tab-${String(second)}` }]);
  browser.navigateTab(second, "https://example.org/after");
  await afterCoalescing(running);
  const [, readded] = sentChanges(currentPort(running));
  assert.ok(readded?.change === "added");
  assert.equal(urlOf(readded.thing), "https://example.org/after");
  assert.ok(tabId !== second);
});

test("a title or URL longer than the schema allows is cut to its bound, not refused", async () => {
  const browser = new FakeBrowser("firefox", "mac");
  const windowId = browser.openWindow({ quietly: true });
  const longTitle = "\u{1F600}".repeat(stringLengthBounds.Title.maximum + 10);
  const longUrl = `https://example.org/${"p".repeat(stringLengthBounds.MetadataValue.maximum)}`;
  browser.openTab(windowId, longTitle, longUrl, { active: true, quietly: true });
  const running = await startWelcomedBridge(browser);
  const tab = snapshotThings(currentPort(running))[1];
  assert.ok(tab !== undefined);
  assert.equal(Array.from(tab.details.title).length, stringLengthBounds.Title.maximum);
  assert.equal(urlOf(tab)?.length, stringLengthBounds.MetadataValue.maximum);
});

test("Edge on Windows names its executable as the application", async () => {
  const browser = new FakeBrowser("edge", "win");
  const windowId = browser.openWindow({ quietly: true });
  browser.openTab(windowId, "Page", "https://example.org/", { active: true, quietly: true });
  const running = await startWelcomedBridge(browser);
  const [hello] = postedMessages(currentPort(running));
  assert.equal((hello?.["params"] as Record<string, unknown>)["instance_label"], "Edge");
  assert.deepEqual(snapshotThings(currentPort(running))[0]?.details.application, {
    bundle_identifier: "msedge.exe",
    display_name: "Microsoft Edge",
  });
});

test("a title or URL holding lone surrogates is sent well formed, with each replaced", async () => {
  const browser = new FakeBrowser("firefox", "mac");
  const windowId = browser.openWindow({ quietly: true });
  browser.openTab(windowId, "Lone \uD800 high, \uDC00 low", "https://example.org/\uDBFF", {
    active: true,
    quietly: true,
  });
  const running = await startWelcomedBridge(browser);
  const [window, tab] = snapshotThings(currentPort(running));
  assert.equal(tab?.details.title, "Lone � high, � low");
  assert.equal(window?.details.title, "Lone � high, � low");
  assert.ok(urlOf(tab)?.isWellFormed());
  for (const message of currentPort(running).posted) {
    assert.ok(!/\\u[dD][89abAB]/.test(JSON.stringify(message)), JSON.stringify(message));
  }
});

test("a private tab in a window not marked private is never reported", async () => {
  const browser = new FakeBrowser("firefox", "mac");
  const windowId = browser.openWindow({ quietly: true });
  browser.openTab(windowId, "Normal", "https://normal.example/", { active: true, quietly: true });
  const privateTab = browser.openTab(windowId, "Private", "https://private.example/", {
    quietly: true,
    incognito: true,
  });
  const running = await startWelcomedBridge(browser);
  const things = snapshotThings(currentPort(running));
  assert.equal(thingByLocalId(things, `tab-${String(privateTab)}`), undefined);
  assert.equal(things.length, 2);
});

test("a tab whose URL wraps an excluded one is not reported", async () => {
  const browser = new FakeBrowser("firefox", "mac");
  const windowId = browser.openWindow({ quietly: true });
  browser.openTab(windowId, "Kept", "https://example.org/", { active: true, quietly: true });
  for (const wrapped of [
    "view-source:https://bank.example/account",
    "about:reader?url=https%3A%2F%2Fbank.example%2Faccount",
    "blob:https://bank.example/0f0f",
  ]) {
    browser.openTab(windowId, "Wrapped", wrapped, { quietly: true });
  }
  const running = await startWelcomedBridge(browser, { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] });
  const titles = snapshotThings(currentPort(running)).map((thing) => thing.details.title);
  assert.deepEqual(titles, ["Kept", "Kept"]);
});

test("a tab whose URL cannot be read safely keeps its title and is sent with no URL", async () => {
  const browser = new FakeBrowser("chrome", "mac");
  const windowId = browser.openWindow({ quietly: true });
  browser.openTab(windowId, "Data page", "data:text/html,<title>x</title>", { active: true, quietly: true });
  const running = await startWelcomedBridge(browser);
  const tab = snapshotThings(currentPort(running))[1];
  assert.equal(tab?.details.title, "Data page");
  assert.equal(urlOf(tab), undefined);
  assert.equal(tab?.details.metadata, undefined);
});

test("a tab whose URL is wrapped too deep to judge is not reported, and is counted in the log", async () => {
  const browser = new FakeBrowser("firefox", "mac");
  const windowId = browser.openWindow({ quietly: true });
  browser.openTab(windowId, "Kept", "https://example.org/", { active: true, quietly: true });
  const deep = browser.openTab(windowId, "Deep secret", "view-source:".repeat(5) + "https://example.org/", {
    quietly: true,
  });
  const running = await startWelcomedBridge(browser);
  const things = snapshotThings(currentPort(running));
  assert.equal(thingByLocalId(things, `tab-${String(deep)}`), undefined);
  assert.ok(!JSON.stringify(currentPort(running).posted).includes("Deep secret"));
  assert.ok(
    running.log.lines.some((line) => line[0] === "warn" && String(line[1]).includes("too deeply wrapped") && line[2] === 1),
    JSON.stringify(running.log.lines),
  );
});
