// When the bridge reports itself degraded, and for how long (section 10).

import * as assert from "node:assert/strict";
import { test } from "node:test";
import { bridgeTimings } from "../src/browser-bridge.js";
import { currentPort, hostWelcomes, lastStatus, snapshotThings, startBridge, welcomeFor, type RunningBridge } from "./bridge-harness.js";
import { FakeBrowser, settled } from "./fake-browser.js";


function browser(): FakeBrowser {
  const made = new FakeBrowser("firefox", "mac");
  made.openTab(made.openWindow({ quietly: true }), "First", "https://example.org/1", { active: true, quietly: true });
  return made;
}
async function reconnect(running: RunningBridge): Promise<number> {
  const before = running.browser.ports.length;
  let waited = 0;
  while (running.browser.ports.length === before) {
    await running.scheduler.advance(250);
    waited += 250;
  }
  return waited;
}
async function endAfter(running: RunningBridge, milliseconds: number): Promise<void> {
  await running.scheduler.advance(milliseconds);
  currentPort(running).hostCloses();
  await settled();
}
/** A session welcomed, then ended just after its snapshot, and the next one begun. */
async function failSession(running: RunningBridge, epoch: number): Promise<void> {
  await hostWelcomes(running, epoch);
  await endAfter(running, 100);
  await reconnect(running);
}
async function degrade(running: RunningBridge): Promise<void> {
  for (let round = 0; round < bridgeTimings.failedSessionsBeforeDegraded; round += 1) {
    await failSession(running, 7 + round);
  }
  await hostWelcomes(running, 20);
  assert.equal(lastStatus(running)?.["state"], "degraded");
}

test("unwelcomed sessions between failing ones neither count nor reset", async () => {
  const running = await startBridge(browser());
  for (let round = 0; round < bridgeTimings.failedSessionsBeforeDegraded; round += 1) {
    await endAfter(running, 10);
    await reconnect(running);
    await failSession(running, 7 + round);
  }
  await hostWelcomes(running, 20);
  assert.equal(lastStatus(running)?.["state"], "degraded");
});

test("the five seconds run from the snapshot, not the welcome", async () => {
  const running = await startBridge(browser());
  for (let round = 0; round < bridgeTimings.failedSessionsBeforeDegraded; round += 1) {
    // Welcomed at once; the settings never come, so the snapshot goes at the
    // settings deadline, two seconds later.
    currentPort(running).hostSends(welcomeFor(7 + round));
    await settled();
    await running.scheduler.advance(bridgeTimings.settingsDeadlineMilliseconds);
    assert.ok(snapshotThings(currentPort(running)).length > 0, "no snapshot");
    await endAfter(running, 3_500);
    await reconnect(running);
  }
  await hostWelcomes(running, 20);
  assert.equal(lastStatus(running)?.["state"], "degraded");
});

test("a full session is tried ten minutes after the degraded report though the daemon restarts meanwhile", async () => {
  const running = await startBridge(browser());
  await degrade(running);
  await endAfter(running, 540_000);
  const waited = await reconnect(running);
  await hostWelcomes(running, 21);
  const ports = running.browser.ports.length;
  await running.scheduler.advance(60_000 - waited);
  await running.scheduler.advance(5_000);
  assert.ok(running.browser.ports.length > ports, "still degraded past ten minutes");
});

test("undisturbed, a full session comes after ten minutes", async () => {
  const running = await startBridge(browser());
  await degrade(running);
  const ports = running.browser.ports.length;
  await running.scheduler.advance(bridgeTimings.degradedRetryMilliseconds + 1_000);
  assert.equal(running.browser.ports.length, ports + 1);
  await hostWelcomes(running, 21);
  assert.equal(snapshotThings(currentPort(running)).length, 2);
  assert.equal(lastStatus(running)?.["state"], "healthy");
});
