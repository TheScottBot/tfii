// Starting the bridge against the fake browser and reading what it sent,
// shared by the extension's tests so none builds its own (datum 0.7).

import * as assert from "node:assert/strict";
import { bridgeTimings, startBrowserBridge } from "../src/browser-bridge.js";
import { defaultBridgeSettings, type BridgeSettings } from "../src/bridge-settings.js";
import { bridgeValues } from "../src/generated/bridge-values.js";
import type { LocalId, ProtocolVersion, ProvidedThing, ProviderChange } from "../src/generated/protocol.js";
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

/** The daemon's welcome, at this build's protocol version unless another is given. */
export function welcomeFor(epoch: number, protocol: ProtocolVersion = protocolVersion): unknown {
  return {
    jsonrpc: "2.0",
    id: 1,
    result: {
      method: "hello",
      protocol,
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

/**
 * The settings message the native host sends from the configuration file,
 * with the reason the file was refused while it is.
 */
export function settingsMessageFor(settings: BridgeSettings, configurationProblem?: string): unknown {
  return {
    jsonrpc: "2.0",
    method: bridgeValues.settingsMessageMethod,
    params: {
      version: { major: bridgeValues.settingsMessageMajorVersion, minor: bridgeValues.settingsMessageMinorVersion },
      index_private_windows: settings.indexPrivateWindows,
      excluded_url_hosts: settings.excludedUrlHosts,
      ...(configurationProblem === undefined ? {} : { configuration_problem: configurationProblem }),
    },
  };
}

/** Starts the bridge; the browser's windows and tabs are whatever the test opened quietly first. */
export async function startBridge(browser: FakeBrowser): Promise<RunningBridge> {
  const scheduler = new ManualScheduler();
  const log = new RecordingLog();
  startBrowserBridge(environmentFor(browser, scheduler, log));
  await settled();
  return { browser, scheduler, log };
}

/** The host sends the current session its settings, then the daemon's welcome. */
export async function hostWelcomes(
  running: RunningBridge,
  epoch: number,
  settings: BridgeSettings = defaultBridgeSettings,
  protocol: ProtocolVersion = protocolVersion,
): Promise<void> {
  currentPort(running).hostSends(settingsMessageFor(settings));
  currentPort(running).hostSends(welcomeFor(epoch, protocol));
  await settled();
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
  const running = await startBridge(browser);
  await hostWelcomes(running, 7, settings);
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

/** The Things the daemon holds from this port: the snapshot with every change since applied. */
export function reportedThings(port: FakePort): Map<LocalId, ProvidedThing> {
  const held = new Map(snapshotThings(port).map((thing) => [thing.local_id, thing]));
  for (const change of sentChanges(port)) {
    if (change.change === "removed") {
      held.delete(change.local_id);
    } else {
      held.set(change.thing.local_id, change.thing);
    }
  }
  return held;
}

/** The method of every message on the current port, in order. */
export function methodsPosted(running: RunningBridge): unknown[] {
  return postedMessages(currentPort(running)).map((message) => message["method"]);
}

/** The status last sent on the current port. */
export function lastStatus(running: RunningBridge): Record<string, unknown> | undefined {
  const statuses = postedMessages(currentPort(running)).filter((message) => message["method"] === "provider.status");
  return (statuses.at(-1)?.["params"] as { status: Record<string, unknown> } | undefined)?.status;
}

export function thingByLocalId(things: readonly ProvidedThing[], localId: string): ProvidedThing | undefined {
  return things.find((thing) => thing.local_id === localId);
}

export function urlOf(thing: ProvidedThing | undefined): string | undefined {
  return thing?.details.metadata?.find((entry) => entry.name === "url")?.value;
}

export { bridgeValues };
