// The extension against a fake browser (WE8): the session it opens, the
// snapshot it sends, the changes for a tab added, retitled, moved and
// closed, private window exclusion, URL host exclusion, and focusing.

import * as assert from "node:assert/strict";
import { test } from "node:test";
import { bridgeTimings } from "../src/browser-bridge.js";
import { BrowserMirror } from "../src/browser-mirror.js";
import { defaultExtensionSettings } from "../src/extension-settings.js";
import { protocolVersion, stringLengthBounds } from "../src/generated/protocol.js";
import {
  afterCoalescing,
  bridgeValues,
  changeMessageCount,
  currentPort,
  hostWelcomes,
  postedMessages,
  reportedThings,
  sentChanges,
  snapshotThings,
  startBridge,
  startWelcomedBridge,
  thingByLocalId,
  urlOf,
} from "./bridge-harness.js";
import { FakeBrowser, settled } from "./fake-browser.js";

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
        position: 0,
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
          position: 1,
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

test("a tab moved within its window is reported at its new position, with each tab it passed", async () => {
  const { browser, windowId, tabId } = browserWithOneWindow();
  const second = browser.openTab(windowId, "Second", "https://example.org/second", { quietly: true });
  const third = browser.openTab(windowId, "Third", "https://example.org/third", { quietly: true });
  const running = await startWelcomedBridge(browser);
  browser.moveTabWithinItsWindow(third, 0);
  await afterCoalescing(running);
  assert.deepEqual(
    sentChanges(currentPort(running)).map((change) =>
      change.change === "removed" ? [change.local_id] : [change.thing.local_id, change.thing.details.position],
    ),
    [
      [`tab-${String(tabId)}`, 1],
      [`tab-${String(second)}`, 2],
      [`tab-${String(third)}`, 0],
    ],
  );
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
  assert.equal(moved.thing.details.position, 1, "at the end of its new window");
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

test("a private window is reported when the extension and the configuration both enable it", async () => {
  const browser = new FakeBrowser("chrome", "mac");
  browser.storage.holdSettings({ indexPrivateWindows: true, excludedUrlHosts: [] });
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

// Firefox gives a tab whose first page is still loading the URL `about:blank`
// and the address it is going to as its title.
const loadingAddress = "user:secret@online.bank.example/accounts?number=1234";

for (const blankUrl of ["about:blank", "about:blank#blocked", "ABOUT:BLANK", ""]) {
  test(`a tab at ${JSON.stringify(blankUrl)} is sent without the address it is titled with`, async () => {
    const browser = new FakeBrowser("firefox", "mac");
    const windowId = browser.openWindow({ quietly: true });
    const loading = browser.openTab(windowId, loadingAddress, blankUrl, { active: true, quietly: true });
    const running = await startWelcomedBridge(browser, { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] });
    const things = snapshotThings(currentPort(running));
    assert.equal(thingByLocalId(things, `tab-${String(loading)}`)?.details.title, "New tab");
    assert.equal(thingByLocalId(things, `window-${String(windowId)}`)?.details.title, "New tab");
    assert.ok(!JSON.stringify(postedMessages(currentPort(running))).includes("bank.example"));
  });
}

test("a tab opened on an excluded host never has its address sent, while it loads or after", async () => {
  const { browser, windowId } = browserWithOneWindow();
  const running = await startWelcomedBridge(browser, { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] });
  const loading = browser.openTab(windowId, loadingAddress, "about:blank", { active: true });
  await afterCoalescing(running);
  browser.navigateTab(loading, "https://online.bank.example/accounts?number=1234");
  browser.retitleTab(loading, "Your balance");
  await afterCoalescing(running);
  const sent = JSON.stringify(postedMessages(currentPort(running)));
  assert.ok(!sent.includes("bank.example") && !sent.includes("Your balance"), sent);
  assert.deepEqual(sentChanges(currentPort(running)).at(-1), { change: "removed", local_id: `tab-${String(loading)}` });
});

test("a tab whose page has loaded is sent with the page's title", async () => {
  const { browser, windowId } = browserWithOneWindow();
  const running = await startWelcomedBridge(browser);
  const loading = browser.openTab(windowId, "news.example/today", "about:blank");
  await afterCoalescing(running);
  browser.navigateTab(loading, "https://news.example/today");
  browser.retitleTab(loading, "Today's news");
  await afterCoalescing(running);
  const last = sentChanges(currentPort(running)).at(-1);
  assert.ok(last?.change === "changed");
  assert.equal(last.thing.details.title, "Today's news");
});

test("a tab that moves only within its query or fragment sends no change", async () => {
  const { browser, windowId } = browserWithOneWindow();
  const results = browser.openTab(windowId, "Results", "https://example.org/search?q=first", { quietly: true });
  const running = await startWelcomedBridge(browser);
  for (const url of ["https://example.org/search?q=second", "https://example.org/search?q=second#third", "https://example.org/search"]) {
    browser.navigateTab(results, url);
    await afterCoalescing(running);
  }
  assert.equal(changeMessageCount(currentPort(running)), 0);
  assert.equal(urlOf(reportedThings(currentPort(running)).get(`tab-${String(results)}`)), "https://example.org/search");
  assert.ok(!JSON.stringify(currentPort(running).posted).includes("q="));
});

// A browser titles a page that gives no title with the page's own address,
// written in one of several ways.
const readerView = "about:reader?url=https%3A%2F%2Fe.example%2Fp%3Fq%3Dsecret";
const addressTitles: readonly (readonly [title: string, url: string, sentTitle: string])[] = [
  ["example.org/a?token=secret", "https://example.org/a?token=secret", "example.org/a"],
  ["https://example.org/a?token=secret#secret", "https://example.org/a?token=secret#secret", "https://example.org/a"],
  ["example.org/#secret", "https://www.example.org/#secret", "example.org/"],
  ["example.org?q=secret", "https://example.org/?q=secret", "example.org"],
  ["example.org#secret", "https://example.org/#secret", "example.org"],
  ["app.example/#/reset/secret/?next=1", "https://app.example/#/reset/secret/?next=1", "app.example/"],
  ["example.org/a#secret/a?y", "https://example.org/a#secret/a?y", "example.org/a"],
  // More, less or other than the tab's own address holds now.
  ["example.org/a?token=secret", "https://example.org/a", "example.org/a"],
  ["example.org/a?token=secret", "https://example.org/a?token=secret#part", "example.org/a"],
  ["example.org/a?q=secret", "https://example.org/a?q=secret%20", "example.org/a"],
  ["example.org/a?token=sss…", "https://example.org/a?token=ssssssssssss", "example.org/a"],
  ["https://other.example/a?token=secret", "https://example.org/b", "https://other.example/a"],
  ["localhost:8080/a?token=secret", "http://localhost:8080/a?token=secret", "localhost:8080/a"],
  ["intranet/a?token=secret", "http://intranet/a?token=secret", "intranet/a"],
  ["[::1]:80/a?token=secret", "http://[::1]:80/a?token=secret", "[::1]:80/a"],
  ["localhost/a?token=secret", "https://example.org/b", "localhost/a"],
  ["[::1]/a?token=secret", "https://example.org/b", "[::1]/a"],
  ["Intranet/a?token=secret", "http://intranet/a", "Intranet/a"],
  [" example.org?token=secret ", "https://example.org/b", "example.org"],
  // As Chromium writes them: no `www.`, spaces decoded, and marks round one written right to left.
  ["example.org/my report.txt?token=secret", "https://www.example.org/my%20report.txt?token=secret", "example.org/my report.txt"],
  ["example.org:8080/my report.txt?token=secret", "https://example.org:8080/my%20report.txt?token=secret", "example.org:8080/my report.txt"],
  ["bücher.example/my report.txt?token=secret", new URL("https://bücher.example/my%20report.txt?token=secret").href, "bücher.example/my report.txt"],
  ["\u202aexample.org/דוח א?token=secret\u202c", "https://example.org/%D7%93%D7%95%D7%97%20%D7%90?token=secret", "example.org/דוח א"],
  ["view-source:example.org/a b?secret", "view-source:https://www.example.org/a%20b?secret", "view-source:example.org/a b"],
  ["/Users/a/my b.html?secret", "file:///Users/a/my%20b.html?secret", "/Users/a/my b.html"],
  ["C:/a/my b.html?secret", "file:///C:/a/my%20b.html?secret", "C:/a/my b.html"],
  // Decoded whole, in part, and beside an escape that is no character.
  ["example.org/a b?q=secret é", "https://example.org/a%20b?q=secret%20%C3%A9", "example.org/a b"],
  ["example.org/é?q=secret%", "https://example.org/%C3%A9?q=secret%", "example.org/é"],
  ["example.org/é x?q=secret%E9é", "https://example.org/%C3%A9%20x?q=secret%e9%C3%A9", "example.org/é x"],
  ["example.org/é%20x?q=é%20secret", "https://example.org/%C3%A9%20x?q=%C3%A9%20secret", "example.org/é%20x"],
  ["example.org/a?q=%41secret", "https://example.org/a?q=%2541secret", "example.org/a"],
  ["example.org/a ?q=secret", "https://example.org/a%20?q=secret", "example.org/a "],
  ["view-source:example.org/a?q=secret", "view-source:https://example.org/a?q=secret", "view-source:example.org/a"],
  [readerView, readerView, "about:reader"],
  ["https://e.example/p?q=secret", readerView, "https://e.example/p"],
  ["https://e.example/p?q=secret", `${readerView}&theme=dark`, "https://e.example/p"],
  ["https://e.example/p#secret", "about:reader?url=https://e.example/p#secret", "https://e.example/p"],
  ["https://e.example/?secret", "about:neterror?e=x&u=https%3A//e.example/%3Fsecret", "https://e.example/"],
  ["about:config?filter=secret", "about:config?filter=secret", "about:config"],
  ["blob:https://e.example/1-2#secret", "blob:https://e.example/1-2#secret", "blob:https://e.example/1-2"],
  ["jar:https://e.example/a.jar!/b.html?secret", "jar:https://e.example/a.jar!/b.html?secret", "jar:https://e.example/a.jar!/b.html"],
  ["b.html?secret", "file:///a/b.html?secret", "b.html"],
  ["x.pdf?secret", "chrome-extension://abc/v.html?file=https%3A%2F%2Fe.example%2Fx.pdf%3Fsecret", "x.pdf"],
  ["data:text/html,x?secret", "data:text/html,x?secret", "data:text/html,x"],
  ["mailto:a@b?subject=secret", "mailto:a@b?subject=secret", "mailto:a@b"],
  ["someone:secret@example.org/a", "https://someone:secret@example.org/a", "example.org/a"],
  ["https://someone:s ecret@example.org/a?x", "https://someone:s%20ecret@example.org/a?x", "https://example.org/a"],
  // Titles a page chose are sent as they are.
  ["Issue #1", "https://example.org/issues#1", "Issue #1"],
  ["#general", "https://example.org/channels#general", "#general"],
  ["What is 100%? A guide", "https://example.org/a?b", "What is 100%? A guide"],
  ["What is C/C++?", "https://example.org/C++", "What is C/C++?"],
  ["Is it n/a? Read on", "https://example.org/a", "Is it n/a? Read on"],
  ["Live TV/#1 for news", "https://example.org/", "Live TV/#1 for news"],
  ["Rated#1 in town", "https://example.org/#1", "Rated#1 in town"],
  ["Issue (#12) crash", "https://example.org/x#12", "Issue (#12) crash"],
  ["foo#top - Docs", "https://example.org/#top", "foo#top - Docs"],
  ["me@mail.example inbox", "https://example.org/?u=https://me@mail.example/", "me@mail.example inbox"],
  ["Node.js? What it is", "https://example.org/a", "Node.js? What it is"],
  ["Node.js in 2026: what's new?", "https://example.org/a", "Node.js in 2026: what's new?"],
  ["1.5/2.0 review, part #3", "https://example.org/a", "1.5/2.0 review, part #3"],
  ["ASP.NET/C# developer guide", "https://example.org/a", "ASP.NET/C# developer guide"],
  ["Is it 3.5?", "https://example.org/a", "Is it 3.5?"],
  ["/r/news? Read on", "https://example.org/r/news", "/r/news? Read on"],
  ["Re:Zero? Part 2", "https://example.org/a", "Re:Zero? Part 2"],
  ["example.org: is it down?", "https://example.org/", "example.org: is it down?"],
  ["What is C/C++?", "https://example.org/C++?", "What is C/C++?"],
];

for (const [title, url, sentTitle] of addressTitles) {
  test(`a tab at ${url} titled ${JSON.stringify(title)} is sent titled ${JSON.stringify(sentTitle)}`, async () => {
    const browser = new FakeBrowser("firefox", "mac");
    const windowId = browser.openWindow({ quietly: true });
    browser.openTab(windowId, title, url, { active: true, quietly: true });
    const running = await startWelcomedBridge(browser);
    const titles = snapshotThings(currentPort(running)).map((thing) => thing.details.title);
    assert.deepEqual(titles, [sentTitle, sentTitle]);
  });
}

// A browser tells of a tab's new address before its new title.
const bankExcluded = { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] };

for (const resyncs of [false, true]) {
  test(`an excluded page's title is not sent with the address the tab moves on to${resyncs ? ", after a resync too" : ""}`, async () => {
    const { browser, windowId } = browserWithOneWindow();
    const moving = browser.openTab(windowId, "Your balance", "https://bank.example/", { quietly: true });
    const running = await startWelcomedBridge(browser, bankExcluded);
    const titleHeld = (): string | undefined => reportedThings(currentPort(running)).get(`tab-${String(moving)}`)?.details.title;
    browser.navigateTab(moving, "https://news.example/");
    await (resyncs ? running.scheduler.advance(bridgeTimings.resyncIntervalMilliseconds) : afterCoalescing(running));
    assert.equal(titleHeld(), "New tab");
    browser.retitleTab(moving, "Today's news");
    await afterCoalescing(running);
    assert.equal(titleHeld(), "Today's news");
    assert.ok(!JSON.stringify(currentPort(running).posted).includes("balance"));
  });
}

test("a page with the same title as the excluded one before it has its title once it has loaded", async () => {
  const { browser, windowId } = browserWithOneWindow();
  const moving = browser.openTab(windowId, "Acme", "https://bank.example/", { quietly: true });
  const running = await startWelcomedBridge(browser, bankExcluded);
  const titleHeld = (): string | undefined => reportedThings(currentPort(running)).get(`tab-${String(moving)}`)?.details.title;
  browser.navigateTab(moving, "https://www.acme.example/");
  await afterCoalescing(running);
  assert.equal(titleHeld(), "New tab");
  browser.finishLoading(moving);
  await afterCoalescing(running);
  assert.equal(titleHeld(), "Acme");
});

for (const title of ["https://bank.example/login?t=secret", "bank.example/login", "online.bank.example", "view-source:bank.example/", "\u202abank.example/דוח", `${"blob:".repeat(6)}https://news.example/`, "about:reader?url=https%3A%2F%2Fbank.example%2F"]) {
  test(`a title that is an excluded page's address, or one that cannot be judged, ${JSON.stringify(title)}, is not sent at another`, async () => {
    const { browser, windowId } = browserWithOneWindow();
    const redirected = browser.openTab(windowId, title, "about:blank", { active: true, quietly: true });
    const running = await startWelcomedBridge(browser, bankExcluded);
    browser.navigateTab(redirected, "https://sso.example/");
    await afterCoalescing(running);
    assert.equal(reportedThings(currentPort(running)).get(`tab-${String(redirected)}`)?.details.title, "New tab");
    assert.ok(!JSON.stringify(currentPort(running).posted).includes("bank.example"));
  });
}

test("a mirror gives nothing until settings are applied", () => {
  const identity = { instanceLabel: "Firefox", application: { bundle_identifier: "org.mozilla.firefox", display_name: "Firefox" } };
  const mirror = new BrowserMirror();
  mirror.windowOpened({ id: 1, incognito: false });
  mirror.tabChanged({ id: 2, windowId: 1, index: 0, title: "News", url: "https://news.example/", active: true, incognito: false });
  assert.equal(mirror.things(identity, true).size, 0);
  mirror.applySettings(defaultExtensionSettings);
  assert.equal(mirror.things(identity, true).size, 2);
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

/** Each reported tab's position, by local id, beside the browser's own index for it. */
function positionsBesideIndexes(
  running: Awaited<ReturnType<typeof startWelcomedBridge>>,
  tabIds: readonly number[],
): { readonly reported: Record<string, number | undefined>; readonly browser: Record<string, number> } {
  const held = reportedThings(currentPort(running));
  const reported: Record<string, number | undefined> = {};
  const browser: Record<string, number> = {};
  for (const tabId of tabIds) {
    const localId = `tab-${String(tabId)}`;
    reported[localId] = held.get(localId)?.details.position;
    browser[localId] = running.browser.indexOfTab(tabId);
  }
  return { reported, browser };
}

/** A window of four tabs, A to D, and another of two, X and Y, all opened quietly. */
function twoWindowsOfTabs(): {
  browser: FakeBrowser;
  windowId: number;
  tabs: number[];
  otherWindow: number;
  otherTabs: number[];
} {
  const { browser, windowId, tabId } = browserWithOneWindow();
  const tabs = [tabId];
  for (const title of ["B", "C", "D"]) {
    tabs.push(browser.openTab(windowId, title, `https://example.org/${title}`, { quietly: true }));
  }
  const otherWindow = browser.openWindow({ quietly: true });
  const otherTabs = ["X", "Y"].map((title) =>
    browser.openTab(otherWindow, title, `https://example.org/${title}`, { quietly: true }),
  );
  return { browser, windowId, tabs, otherWindow, otherTabs };
}

test("each tab's position stays its browser index through opening, closing, moving, detaching and attaching", async () => {
  const { browser, windowId, tabs, otherWindow, otherTabs } = twoWindowsOfTabs();
  const running = await startWelcomedBridge(browser);
  const [first, second, third, fourth] = tabs as [number, number, number, number];
  const steps: [string, () => void][] = [
    ["a tab opened in the middle", () => tabs.push(browser.openTab(windowId, "E", "https://example.org/E", { index: 1 }))],
    ["a tab closed in the middle", () => { browser.closeTab(second); tabs.splice(tabs.indexOf(second), 1); }],
    ["a tab moved forwards", () => { browser.moveTabWithinItsWindow(first, 3); }],
    ["a tab moved backwards", () => { browser.moveTabWithinItsWindow(fourth, 0); }],
    ["a tab moved to the middle of another window", () => { browser.moveTabToWindow(third, otherWindow, 1); }],
    // The window holds D, E, A by now: D goes back where it was, with two
    // tabs after it.
    ["a tab detached and attached back at its own place", () => { browser.moveTabToWindow(fourth, windowId, 0); }],
  ];
  for (const [step, act] of steps) {
    act();
    await afterCoalescing(running);
    const { reported, browser: indexes } = positionsBesideIndexes(running, [...tabs, ...otherTabs]);
    assert.deepEqual(reported, indexes, step);
  }
});

test("a tab event that arrives after a resync read its result moves no other tab again", async () => {
  const { browser, windowId, tabs, otherWindow, otherTabs } = twoWindowsOfTabs();
  const running = await startWelcomedBridge(browser);
  const [first, second, , fourth] = tabs as [number, number, number, number];
  // The tab moved to another window leaves two tabs after it, so a second
  // shift of its old window shows.
  const steps: [string, () => void][] = [
    ["a tab opened in the middle", () => tabs.push(browser.openTab(windowId, "E", "https://example.org/E", { index: 1 }))],
    ["a tab moved forwards", () => { browser.moveTabWithinItsWindow(first, 3); }],
    ["a tab moved backwards", () => { browser.moveTabWithinItsWindow(fourth, 0); }],
    ["a tab moved to the middle of another window", () => { browser.moveTabToWindow(second, otherWindow, 1); }],
  ];
  for (const [step, act] of steps) {
    browser.holdTabEvents();
    act();
    await running.scheduler.advance(bridgeTimings.resyncIntervalMilliseconds);
    await settled();
    browser.releaseTabEvents();
    await afterCoalescing(running);
    const { reported, browser: indexes } = positionsBesideIndexes(running, [...tabs, ...otherTabs]);
    assert.deepEqual(reported, indexes, step);
  }
});

test("a tab never reported leaves a gap, so its neighbours keep their browser indexes", async () => {
  const { browser, windowId, tabId } = browserWithOneWindow();
  browser.openTab(windowId, "Bank", "https://bank.example/account", { quietly: true });
  const third = browser.openTab(windowId, "Third", "https://example.org/third", { quietly: true });
  const running = await startWelcomedBridge(browser, { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] });
  const tabs = snapshotThings(currentPort(running)).filter((thing) => thing.local_id.startsWith("tab-"));
  assert.deepEqual(
    tabs.map((thing) => [thing.local_id, thing.details.position]),
    [
      [`tab-${String(tabId)}`, 0],
      [`tab-${String(third)}`, 2],
    ],
  );
});

test("a daemon that answered at protocol 0.2 is sent no positions, and a move sends nothing", async () => {
  const { browser, windowId } = browserWithOneWindow();
  const second = browser.openTab(windowId, "Second", "https://example.org/second", { quietly: true });
  const running = await startBridge(browser);
  await hostWelcomes(running, 7, undefined, { major: 0, minor: 2 });
  for (const thing of snapshotThings(currentPort(running))) {
    assert.equal(thing.details.position, undefined, thing.local_id);
  }
  browser.moveTabWithinItsWindow(second, 0);
  await afterCoalescing(running);
  assert.equal(changeMessageCount(currentPort(running)), 0);
});

test("a tab replaced by another moves no other tab", async () => {
  const { browser, windowId, tabId } = browserWithOneWindow();
  const second = browser.openTab(windowId, "Second", "https://example.org/second", { quietly: true });
  const running = await startWelcomedBridge(browser);
  // The browser swaps a prerendered tab into the first tab's place.
  browser.closeTabSilently(tabId);
  const replacement = browser.openTab(windowId, "Replacement", "https://example.org/replacement", {
    index: 0,
    quietly: true,
  });
  browser.tabs.onReplaced.fire(replacement, tabId);
  await afterCoalescing(running);
  const held = reportedThings(currentPort(running));
  assert.equal(held.get(`tab-${String(second)}`)?.details.position, 1);
  assert.equal(held.get(`tab-${String(replacement)}`)?.details.position, 0);
  assert.equal(held.has(`tab-${String(tabId)}`), false);
});
