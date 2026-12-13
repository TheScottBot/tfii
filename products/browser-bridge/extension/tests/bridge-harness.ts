// Starting the bridge against the fake browser and reading what it sent,
// shared by the extension's tests so none builds its own (datum 0.7).

import * as assert from "node:assert/strict";
import { bridgeTimings, startBrowserBridge } from "../src/browser-bridge.js";
import { defaultBridgeSettings, type BridgeSettings } from "../src/bridge-settings.js";
import { bridgeValues } from "../src/generated/bridge-values.js";
import type { ProvidedThing, ProviderChange } from "../src/generated/protocol.js";
import { protocolVersion } from "../src/generated/protocol.js";
import { validateNotification, validateRequest, validateResponse } from "../src/generated/protocol-validators.js";
import { FakeBrowser, type FakePort, ManualScheduler, RecordingLog, environmentFor, settled } from "./fake-browser.js";

/** A message the host sends with the given method, read as a loose record. */
export type PostedMessage = Readonly<Record<string, unknown>>;

export interface RunningBridge {
  readonly browser: FakeBrowser;
  readonly scheduler: ManualScheduler;
  readonly log: RecordingLog;
}

export function welcomeFor(epoch: number): unknown {
  return {
    jsonrpc: "2.0",
    id: 1,
    result: {
      method: "hello",
      protocol: protocolVersion,
      session: { role: "provider", epoch },
      operations: ["provider.snapshot", "provider.changes", "provider.status", "goodbye"],
      filter_fields: ["kind", "app", "provider"],
      kinds: [],
    },
  };
}

export function refusal(): unknown {
  return {
    jsonrpc: "2.0",
    id: 1,
    error: { code: -32000, message: "refused", "data": { reason: "too_many_sessions" } },
  };
}

/** Starts the bridge; the browser's windows and tabs are whatever the test opened quietly first. */
export async function startBridge(
  browser: FakeBrowser,
  settings: BridgeSettings = defaultBridgeSettings,
): Promise<RunningBridge> {
  const scheduler = new ManualScheduler();
  const log = new RecordingLog();
  startBrowserBridge(environmentFor(browser, scheduler, log, settings));
  await settled();
  return { browser, scheduler, log };
}

/** The latest port the bridge opened. */
export function currentPort(running: RunningBridge): FakePort {
  const port = running.browser.ports.at(-1);
  assert.ok(port !== undefined, "the bridge opened no port");
  return port;
}

/** Starts the bridge and welcomes its hello, so the snapshot has been sent. */
export async function startWelcomedBridge(
  browser: FakeBrowser,
  settings: BridgeSettings = defaultBridgeSettings,
): Promise<RunningBridge> {
  const running = await startBridge(browser, settings);
  currentPort(running).hostSends(welcomeFor(7));
  await settled();
  return running;
}

/** Every message posted on a port, each checked against the schema first. */
export function postedMessages(port: FakePort): PostedMessage[] {
  return port.posted.map((message, index) => {
    const valid = validateRequest(message) || validateNotification(message) || validateResponse(message);
    assert.ok(valid, `message ${String(index)} breaks the schema: ${JSON.stringify(message)}`);
    return message as PostedMessage;
  });
}

function paramsOf(message: PostedMessage): Readonly<Record<string, unknown>> {
  return message["params"] as Readonly<Record<string, unknown>>;
}

/** The Things of every snapshot part on the port, in order. */
export function snapshotThings(port: FakePort): ProvidedThing[] {
  return postedMessages(port)
    .filter((message) => message["method"] === "provider.snapshot")
    .flatMap((message) => paramsOf(message)["things"] as ProvidedThing[]);
}

/** Every change sent on the port, in order, across messages. */
export function sentChanges(port: FakePort): ProviderChange[] {
  return postedMessages(port)
    .filter((message) => message["method"] === "provider.changes")
    .flatMap((message) => paramsOf(message)["changes"] as ProviderChange[]);
}

/** How many change messages the port carried. */
export function changeMessageCount(port: FakePort): number {
  return postedMessages(port).filter((message) => message["method"] === "provider.changes").length;
}

/** Lets the coalescing interval pass, so pending changes are sent. */
export async function afterCoalescing(running: RunningBridge): Promise<void> {
  await settled();
  await running.scheduler.advance(bridgeTimings.changeCoalescingMilliseconds);
}

export function thingByLocalId(things: readonly ProvidedThing[], localId: string): ProvidedThing | undefined {
  return things.find((thing) => thing.local_id === localId);
}

export function urlOf(thing: ProvidedThing | undefined): string | undefined {
  return thing?.details.metadata?.find((entry) => entry.name === "url")?.value;
}

export { bridgeValues };
