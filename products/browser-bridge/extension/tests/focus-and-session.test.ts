// Focusing through the bridge, and the session's own lifecycle: refusal,
// reconnection after the host goes, a resync, and snapshots too large for
// one native message.

import * as assert from "node:assert/strict";
import { test } from "node:test";
import { bridgeTimings } from "../src/browser-bridge.js";
import { listMaximumItems } from "../src/generated/protocol.js";
import {
  bridgeValues,
  currentPort,
  hostWelcomes,
  postedMessages,
  refusal,
  sentChanges,
  snapshotThings,
  startBridge,
  startWelcomedBridge,
  type RunningBridge,
} from "./bridge-harness.js";
import { FakeBrowser, settled } from "./fake-browser.js";

function focusRequest(requestId: number, localId: string): unknown {
  return { jsonrpc: "2.0", id: requestId, method: "provider.focus", params: { local_id: localId } };
}

/** The outcome the bridge answered a focus request with. */
async function focusOutcome(running: RunningBridge, requestId: number, localId: string): Promise<unknown> {
  const port = currentPort(running);
  port.hostSends(focusRequest(requestId, localId));
  await settled();
  // The deadline the native host and the daemon's timeout are tested
  // against, not the bridge's own copy, so a bridge waiting longer fails.
  await running.scheduler.advance(bridgeValues.focusAnswerDeadlineMilliseconds);
  const answer = postedMessages(port).find((message) => message["id"] === requestId && "result" in message);
  assert.ok(answer !== undefined, `no answer to focus request ${String(requestId)}`);
  const result = answer["result"] as Record<string, unknown>;
  assert.equal(result["method"], "provider.focus");
  return result["outcome"];
}

function browserWithTwoTabs(): { browser: FakeBrowser; windowId: number; firstTab: number; secondTab: number } {
  const browser = new FakeBrowser("firefox", "mac");
  const windowId = browser.openWindow({ quietly: true });
  const firstTab = browser.openTab(windowId, "First", "https://example.org/first", { active: true, quietly: true });
  const secondTab = browser.openTab(windowId, "Second", "https://example.org/second", { quietly: true });
  return { browser, windowId, firstTab, secondTab };
}

test("focusing a tab activates it and focuses its window", async () => {
  const { browser, windowId, secondTab } = browserWithTwoTabs();
  const running = await startWelcomedBridge(browser);
  assert.deepEqual(await focusOutcome(running, 1, `tab-${String(secondTab)}`), { result: "focused" });
  assert.deepEqual(browser.tabActivations, [secondTab]);
  assert.deepEqual(browser.windowFocuses, [windowId]);
});

test("focusing a window focuses it", async () => {
  const { browser, windowId } = browserWithTwoTabs();
  const running = await startWelcomedBridge(browser);
  assert.deepEqual(await focusOutcome(running, 1, `window-${String(windowId)}`), { result: "focused" });
  assert.deepEqual(browser.windowFocuses, [windowId]);
  assert.deepEqual(browser.tabActivations, []);
});

test("focusing anything not reported answers not found and touches nothing", async () => {
  const { browser } = browserWithTwoTabs();
  const privateWindow = browser.openWindow({ incognito: true, quietly: true });
  const privateTab = browser.openTab(privateWindow, "Private", "https://example.org/p", { quietly: true });
  const running = await startWelcomedBridge(browser);
  let requestId = 0;
  for (const localId of [`tab-${String(privateTab)}`, `window-${String(privateWindow)}`, "tab-999", "other-1", "tab-"]) {
    requestId += 1;
    assert.deepEqual(await focusOutcome(running, requestId, localId), { result: "not_found" }, localId);
  }
  assert.deepEqual(browser.tabActivations, []);
  assert.deepEqual(browser.windowFocuses, []);
});

test("a focus the browser does not finish in time answers failed, timed out, inside the daemon's wait", async () => {
  const { browser, secondTab } = browserWithTwoTabs();
  browser.focusCallBehaviour = "never-settles";
  const running = await startWelcomedBridge(browser);
  assert.deepEqual(await focusOutcome(running, 1, `tab-${String(secondTab)}`), {
    result: "failed",
    reason: "timed_out",
  });
});

test("a focus the browser refuses for a tab that has gone answers not found", async () => {
  const { browser, secondTab } = browserWithTwoTabs();
  browser.focusCallBehaviour = "fails";
  const running = await startWelcomedBridge(browser);
  // The tab closes without its event reaching the bridge first.
  browser.closeTabSilently(secondTab);
  assert.deepEqual(await focusOutcome(running, 1, `tab-${String(secondTab)}`), { result: "not_found" });
});

test("a focus the browser refuses for a tab still there answers failed", async () => {
  const { browser, secondTab } = browserWithTwoTabs();
  browser.focusCallBehaviour = "fails";
  const running = await startWelcomedBridge(browser);
  assert.deepEqual(await focusOutcome(running, 1, `tab-${String(secondTab)}`), { result: "failed", reason: "other" });
});

test("a refused hello disconnects, is logged, and the bridge waits its longest before trying again", async () => {
  const { browser } = browserWithTwoTabs();
  const running = await startBridge(browser);
  const firstPort = currentPort(running);
  firstPort.hostSends(refusal());
  firstPort.hostCloses();
  await settled();
  assert.ok(firstPort.disconnected);
  assert.ok(running.log.lines.some((line) => line[0] === "error" && String(line[1]).includes("refused")));
  await running.scheduler.advance(bridgeTimings.longestReconnectWaitMilliseconds - 1);
  assert.equal(browser.ports.length, 1);
  await running.scheduler.advance(1);
  assert.equal(browser.ports.length, 2);
});

test("after the host goes the bridge reconnects after a growing wait, with a fresh snapshot", async () => {
  const { browser } = browserWithTwoTabs();
  const running = await startWelcomedBridge(browser);
  currentPort(running).hostCloses();
  await settled();
  assert.ok(running.log.lines.some((line) => line[0] === "warn"));
  await running.scheduler.advance(bridgeTimings.firstReconnectWaitMilliseconds);
  assert.equal(browser.ports.length, 2);
  // The new host goes before any welcome, so the next wait is longer.
  currentPort(running).hostCloses();
  await settled();
  await running.scheduler.advance(bridgeTimings.firstReconnectWaitMilliseconds);
  assert.equal(browser.ports.length, 2);
  await running.scheduler.advance(bridgeTimings.firstReconnectWaitMilliseconds);
  assert.equal(browser.ports.length, 3);
  await hostWelcomes(running, 8);
  assert.equal(snapshotThings(currentPort(running)).length, 3);
});

test("events while the host is away are reflected in the next session's snapshot", async () => {
  const { browser, windowId, secondTab } = browserWithTwoTabs();
  const running = await startWelcomedBridge(browser);
  currentPort(running).hostCloses();
  await settled();
  browser.closeTab(secondTab);
  browser.openTab(windowId, "Third", "https://example.org/third");
  await running.scheduler.advance(bridgeTimings.firstReconnectWaitMilliseconds);
  await hostWelcomes(running, 9);
  const titles = snapshotThings(currentPort(running)).map((thing) => thing.details.title);
  assert.deepEqual(titles.slice(1), ["First", "Third"]);
});

test("a resync corrects a change whose event never arrived", async () => {
  const { browser, secondTab } = browserWithTwoTabs();
  const running = await startWelcomedBridge(browser);
  browser.closeTabSilently(secondTab);
  await running.scheduler.advance(bridgeTimings.resyncIntervalMilliseconds);
  await settled();
  assert.deepEqual(sentChanges(currentPort(running)), [{ change: "removed", local_id: `tab-${String(secondTab)}` }]);
});

test("a snapshot past one message's count or bytes is split into parts in order, each within the bounds", async () => {
  const browser = new FakeBrowser("chrome", "mac");
  const windowId = browser.openWindow({ quietly: true });
  const longPath = "q".repeat(3000);
  const tabCount = listMaximumItems.ProvidedThingList + 500;
  for (let tabNumber = 0; tabNumber < tabCount; tabNumber += 1) {
    browser.openTab(windowId, `Tab ${String(tabNumber)}`, `https://example.org/${longPath}/${String(tabNumber)}`, {
      quietly: true,
    });
  }
  const running = await startWelcomedBridge(browser);
  const parts = postedMessages(currentPort(running)).filter((message) => message["method"] === "provider.snapshot");
  assert.ok(parts.length > 2, `only ${String(parts.length)} parts`);
  parts.forEach((part, index) => {
    const params = part["params"] as { part: number; last: boolean; things: unknown[] };
    assert.equal(params.part, index);
    assert.equal(params.last, index === parts.length - 1);
    assert.ok(params.things.length <= listMaximumItems.ProvidedThingList);
    const bytes = new TextEncoder().encode(JSON.stringify(part)).length;
    assert.ok(bytes <= bridgeValues.maximumNativeMessageBytes, `part ${String(index)} is ${String(bytes)} bytes`);
  });
  assert.equal(snapshotThings(currentPort(running)).length, tabCount + 1);
});

/** Answers to a request id, among everything posted. */
function answersTo(running: RunningBridge, requestId: number): number {
  return postedMessages(currentPort(running)).filter((message) => message["id"] === requestId && "result" in message)
    .length;
}

test("the bridge waits for a focus exactly as long as the bridge values say", () => {
  assert.equal(bridgeTimings.focusAnswerDeadlineMilliseconds, bridgeValues.focusAnswerDeadlineMilliseconds);
});

test("a focus the browser finishes after the deadline is answered once, as timed out, and never again", async () => {
  const { browser, secondTab } = browserWithTwoTabs();
  browser.focusCallBehaviour = "settles-when-released";
  const running = await startWelcomedBridge(browser);
  assert.deepEqual(await focusOutcome(running, 1, `tab-${String(secondTab)}`), {
    result: "failed",
    reason: "timed_out",
  });
  browser.releaseFocusCalls();
  await settled();
  browser.releaseFocusCalls();
  await settled();
  assert.equal(answersTo(running, 1), 1);
});

test("a hello the daemon never answers is given up at the welcome deadline, then tried again after a wait", async () => {
  const { browser } = browserWithTwoTabs();
  const running = await startBridge(browser);
  await running.scheduler.advance(bridgeValues.welcomeDeadlineMilliseconds - 1);
  assert.ok(!currentPort(running).disconnected);
  await running.scheduler.advance(1);
  assert.ok(currentPort(running).disconnected);
  assert.ok(running.log.lines.some((line) => line[0] === "warn" && String(line[1]).includes("welcome")));
  await running.scheduler.advance(bridgeTimings.firstReconnectWaitMilliseconds);
  assert.equal(browser.ports.length, 2);
});

/** Welcomes the current session, then has the host close it after `openFor` milliseconds. */
async function sessionThatEndsAfter(running: RunningBridge, epoch: number, openFor: number): Promise<void> {
  await hostWelcomes(running, epoch);
  await running.scheduler.advance(openFor);
  currentPort(running).hostCloses();
  await settled();
}

/** How long after now the bridge next opens a port. */
async function nextReconnectWait(running: RunningBridge): Promise<number> {
  const portsBefore = running.browser.ports.length;
  let waited = 0;
  while (running.browser.ports.length === portsBefore) {
    await running.scheduler.advance(250);
    waited += 250;
    assert.ok(waited <= bridgeTimings.longestReconnectWaitMilliseconds, "never reconnected");
  }
  return waited;
}

test("a welcome alone does not reset the wait: sessions ending soon after it wait longer each time", async () => {
  const { browser } = browserWithTwoTabs();
  const running = await startBridge(browser);
  await sessionThatEndsAfter(running, 7, 100);
  assert.equal(await nextReconnectWait(running), bridgeTimings.firstReconnectWaitMilliseconds);
  await sessionThatEndsAfter(running, 8, 100);
  assert.equal(await nextReconnectWait(running), 2 * bridgeTimings.firstReconnectWaitMilliseconds);
  await sessionThatEndsAfter(running, 9, 100);
  assert.equal(await nextReconnectWait(running), 4 * bridgeTimings.firstReconnectWaitMilliseconds);
});

test("a session that stays open after its snapshot resets the wait", async () => {
  const { browser } = browserWithTwoTabs();
  const running = await startBridge(browser);
  await sessionThatEndsAfter(running, 7, 100);
  await nextReconnectWait(running);
  await sessionThatEndsAfter(running, 8, 100);
  await nextReconnectWait(running);
  await sessionThatEndsAfter(running, 9, bridgeTimings.sessionAcceptedAfterMilliseconds);
  assert.equal(await nextReconnectWait(running), bridgeTimings.firstReconnectWaitMilliseconds);
});

test("after sessions keep ending once their snapshot is sent, the bridge reports itself degraded and sends no Things", async () => {
  const { browser } = browserWithTwoTabs();
  const running = await startBridge(browser);
  for (let failed = 0; failed < bridgeTimings.failedSessionsBeforeDegraded; failed += 1) {
    await sessionThatEndsAfter(running, 7 + failed, 100);
    await nextReconnectWait(running);
  }
  await hostWelcomes(running, 20);
  const messages = postedMessages(currentPort(running));
  assert.deepEqual(
    messages.map((message) => message["method"]),
    ["hello", "provider.snapshot", "provider.status"],
  );
  assert.deepEqual(snapshotThings(currentPort(running)), []);
  const status = (messages[2]?.["params"] as { status: Record<string, unknown> }).status;
  assert.equal(status["state"], "degraded");
  assert.equal(status["reason"], "internal_error");
  assert.ok(running.log.lines.some((line) => line[0] === "error" && String(line[1]).includes("degraded")));
});

test("sessions the daemon never welcomed do not count as failed, however many: the next reports every tab", async () => {
  const { browser } = browserWithTwoTabs();
  const running = await startBridge(browser);
  for (let unanswered = 0; unanswered <= bridgeTimings.failedSessionsBeforeDegraded; unanswered += 1) {
    await running.scheduler.advance(bridgeValues.welcomeDeadlineMilliseconds);
    assert.ok(currentPort(running).disconnected);
    await nextReconnectWait(running);
  }
  await hostWelcomes(running, 7);
  assert.equal(snapshotThings(currentPort(running)).length, 3);
  const status = postedMessages(currentPort(running)).find((message) => message["method"] === "provider.status");
  assert.deepEqual((status?.["params"] as { status: unknown }).status, { state: "healthy" });
});

test("a message the bridge refuses is logged by its category, never with its contents", async () => {
  const { browser } = browserWithTwoTabs();
  const running = await startWelcomedBridge(browser);
  currentPort(running).hostSends({ jsonrpc: "2.0", method: "provider.snapshot", params: { title: "Secret title" } });
  await settled();
  const logged = JSON.stringify(running.log.lines);
  assert.ok(!logged.includes("Secret title"), logged);
  assert.ok(!logged.includes("example.org"), logged);
  assert.ok(currentPort(running).disconnected);
});
