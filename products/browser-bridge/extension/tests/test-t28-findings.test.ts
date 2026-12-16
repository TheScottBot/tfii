// Written by test-T28 (16 December 2026) to show findings 1 and 2 of its
// signature in WORK_TRACKER.md; each fails until the finding is fixed.
// The development agent may fold them into configuration-settings.test.ts.

import * as assert from "node:assert/strict";
import { test } from "node:test";
import { bridgeTimings } from "../src/browser-bridge.js";
import { currentPort, settingsMessageFor, snapshotThings, startWelcomedBridge, welcomeFor } from "./bridge-harness.js";
import { FakeBrowser, settled } from "./fake-browser.js";

function browserWithABankTab(): { browser: FakeBrowser; bankTab: number } {
  const browser = new FakeBrowser("firefox", "mac");
  const windowId = browser.openWindow({ quietly: true });
  browser.openTab(windowId, "News", "https://news.example/", { active: true, quietly: true });
  const bankTab = browser.openTab(windowId, "Your balance", "https://online.bank.example/", { quietly: true });
  return { browser, bankTab };
}

// Each second rule is accepted by the Rust reader and the schema, but the
// browser's URL parser cannot read it as a host.
for (const secondRule of ["10.0.0.300", "bank.123", "a／b.example", "x͸.example", "אa.example"]) {
  test(`finding 1: a file the reader accepts, with bank.example and ${JSON.stringify(secondRule)}, keeps the bank tab out`, async () => {
    const { browser, bankTab } = browserWithABankTab();
    const running = await startWelcomedBridge(browser, { indexPrivateWindows: false, excludedUrlHosts: ["bank.example", secondRule] });
    const reported = snapshotThings(currentPort(running)).map((thing) => thing.local_id);
    assert.ok(!reported.includes(`tab-${String(bankTab)}`), `bank tab sent: ${reported.join()}`);
  });
}

test("finding 2: a refused file, then a new native host, keeps the bank rule the last good file gave", async () => {
  const { browser, bankTab } = browserWithABankTab();
  const running = await startWelcomedBridge(browser, { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] });
  currentPort(running).hostCloses();
  await settled();
  await running.scheduler.advance(bridgeTimings.firstReconnectWaitMilliseconds);
  // The new host process has had no good file, so it sends the defaults with the reason.
  currentPort(running).hostSends(
    settingsMessageFor({ indexPrivateWindows: false, excludedUrlHosts: [] }, "the file is not JSON, at line 3, column 1"),
  );
  currentPort(running).hostSends(welcomeFor(8));
  await settled();
  const reported = snapshotThings(currentPort(running)).map((thing) => thing.local_id);
  assert.ok(!reported.includes(`tab-${String(bankTab)}`), `bank tab sent after reconnect: ${reported.join()}`);
});
