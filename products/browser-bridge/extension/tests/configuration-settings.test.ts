// The settings from the configuration file, which the native host sends
// (section 15, T28): nothing is reported before they arrive, they are
// applied, and each change re-judges every window and tab. Also the
// format's host rule pattern, read in a JavaScript engine, against the
// rules the Rust reader's tests use.

import * as assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { codePointCount } from "../src/bounded-text.js";
import { bridgeTimings } from "../src/browser-bridge.js";
import { isUrlExcluded, readSettingsMessage, settingsBounds } from "../src/bridge-settings.js";
import {
  afterCoalescing,
  currentPort,
  hostWelcomes,
  postedMessages,
  sentChanges,
  settingsMessageFor,
  snapshotThings,
  startBridge,
  startWelcomedBridge,
  welcomeFor,
  type RunningBridge,
} from "./bridge-harness.js";
import { FakeBrowser, settled } from "./fake-browser.js";

const configurationFolder = new URL("../../../../../../shared/configuration/", import.meta.url);

function sharedJson(relativePath: string): unknown {
  return JSON.parse(readFileSync(new URL(relativePath, configurationFolder.href), "utf8"));
}

const noRules = { indexPrivateWindows: false, excludedUrlHosts: [] } as const;
const bankExcluded = { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] } as const;
const privateWindowsIndexed = { indexPrivateWindows: true, excludedUrlHosts: [] } as const;

function browserWithABankTab(): { browser: FakeBrowser; bankTab: number; newsTab: number } {
  const browser = new FakeBrowser("firefox", "mac");
  const windowId = browser.openWindow({ quietly: true });
  const newsTab = browser.openTab(windowId, "News", "https://news.example/", { active: true, quietly: true });
  const bankTab = browser.openTab(windowId, "Your balance", "https://online.bank.example/", { quietly: true });
  return { browser, bankTab, newsTab };
}

/** The bridge over a browser with a bank tab, welcomed by a host that has sent no settings yet. */
async function welcomedBeforeAnySettings(): Promise<{ running: RunningBridge; bankTab: number; privateWindow: number }> {
  const { browser, bankTab } = browserWithABankTab();
  const privateWindow = browser.openWindow({ incognito: true, quietly: true });
  browser.openTab(privateWindow, "Private page", "https://example.org/private", { active: true, quietly: true });
  const running = await startBridge(browser);
  currentPort(running).hostSends(welcomeFor(7));
  await settled();
  return { running, bankTab, privateWindow };
}

function assertBankTabLeftOutAndDegraded(running: RunningBridge, bankTab: number): void {
  assert.ok(!snapshotThings(currentPort(running)).some((thing) => thing.local_id === `tab-${String(bankTab)}`));
  assert.equal(lastStatus(running)?.["state"], "degraded");
}

/** The host's message when the file is refused and it has no good settings. */
function problemOnly(configurationProblem: string): unknown {
  return {
    jsonrpc: "2.0",
    method: "bridge.settings",
    params: { version: { major: 1, minor: 0 }, configuration_problem: configurationProblem },
  };
}

function methodsPosted(running: RunningBridge): unknown[] {
  return postedMessages(currentPort(running)).map((message) => message["method"]);
}

function lastStatus(running: RunningBridge): Record<string, unknown> | undefined {
  const statuses = postedMessages(currentPort(running)).filter((message) => message["method"] === "provider.status");
  return (statuses.at(-1)?.["params"] as { status: Record<string, unknown> } | undefined)?.status;
}

test("nothing is reported after the welcome until the native host's settings arrive, and then by them", async () => {
  const { running, bankTab } = await welcomedBeforeAnySettings();
  await running.scheduler.advance(bridgeTimings.settingsDeadlineMilliseconds - 1);
  assert.deepEqual(methodsPosted(running), ["hello"]);
  currentPort(running).hostSends(settingsMessageFor(bankExcluded));
  await settled();
  assert.deepEqual(methodsPosted(running), ["hello", "provider.snapshot", "provider.status"]);
  const reported = snapshotThings(currentPort(running)).map((thing) => thing.local_id);
  assert.ok(!reported.includes(`tab-${String(bankTab)}`), reported.join());
  assert.equal(reported.length, 2);
});

test("settings that arrive before the welcome are applied to the first snapshot", async () => {
  const { browser, bankTab } = browserWithABankTab();
  const running = await startWelcomedBridge(browser, bankExcluded);
  const reported = snapshotThings(currentPort(running)).map((thing) => thing.local_id);
  assert.ok(!reported.includes(`tab-${String(bankTab)}`));
});

test("a host that sends no settings leaves the bridge on the defaults after the settings deadline, logged", async () => {
  const { running, bankTab, privateWindow } = await welcomedBeforeAnySettings();
  await running.scheduler.advance(bridgeTimings.settingsDeadlineMilliseconds);
  assert.deepEqual(methodsPosted(running), ["hello", "provider.snapshot", "provider.status"]);
  assert.ok(snapshotThings(currentPort(running)).some((thing) => thing.local_id === `tab-${String(bankTab)}`));
  // The defaults never index private windows.
  assert.ok(!snapshotThings(currentPort(running)).some((thing) => thing.local_id === `window-${String(privateWindow)}`));
  assert.ok(running.log.lines.some((line) => line[0] === "warn" && String(line[1]).includes("settings")));
});

test("a later host that sends no settings keeps the rules an earlier one sent", async () => {
  const { browser, bankTab } = browserWithABankTab();
  const running = await startWelcomedBridge(browser, bankExcluded);
  currentPort(running).hostCloses();
  await settled();
  await running.scheduler.advance(bridgeTimings.firstReconnectWaitMilliseconds);
  currentPort(running).hostSends(welcomeFor(8));
  await settled();
  await running.scheduler.advance(bridgeTimings.settingsDeadlineMilliseconds);
  const reported = snapshotThings(currentPort(running)).map((thing) => thing.local_id);
  assert.equal(reported.length, 2);
  assert.ok(!reported.includes(`tab-${String(bankTab)}`));
});

test("a host excluded by a change is removed at once, and added again when allowed", async () => {
  const { browser, bankTab } = browserWithABankTab();
  const running = await startWelcomedBridge(browser, noRules);
  currentPort(running).hostSends(settingsMessageFor(bankExcluded));
  await settled();
  assert.deepEqual(sentChanges(currentPort(running)), [{ change: "removed", local_id: `tab-${String(bankTab)}` }]);
  currentPort(running).hostSends(settingsMessageFor(noRules));
  await settled();
  const [, added] = sentChanges(currentPort(running));
  assert.equal(added?.change, "added");
  assert.equal(added?.change === "added" ? added.thing.local_id : undefined, `tab-${String(bankTab)}`);
});

test("private windows enabled by a change are added, and removed again when disabled", async () => {
  const browser = new FakeBrowser("chrome", "mac");
  const windowId = browser.openWindow({ quietly: true });
  browser.openTab(windowId, "News", "https://news.example/", { active: true, quietly: true });
  const privateWindow = browser.openWindow({ incognito: true, quietly: true });
  const privateTab = browser.openTab(privateWindow, "Private page", "https://example.org/private", {
    active: true,
    quietly: true,
  });
  const running = await startWelcomedBridge(browser, noRules);
  assert.equal(snapshotThings(currentPort(running)).length, 2);
  currentPort(running).hostSends(settingsMessageFor(privateWindowsIndexed));
  await settled();
  assert.deepEqual(
    sentChanges(currentPort(running)).map((change) => [change.change, change.change === "removed" ? change.local_id : change.thing.local_id]),
    [
      ["added", `window-${String(privateWindow)}`],
      ["added", `tab-${String(privateTab)}`],
    ],
  );
  currentPort(running).hostSends(settingsMessageFor(noRules));
  await settled();
  assert.deepEqual(sentChanges(currentPort(running)).slice(2), [
    { change: "removed", local_id: `tab-${String(privateTab)}` },
    { change: "removed", local_id: `window-${String(privateWindow)}` },
  ]);
  // Events in a private window are not reported once it is excluded again.
  browser.retitleTab(privateTab, "Renamed");
  await afterCoalescing(running);
  assert.equal(sentChanges(currentPort(running)).length, 4);
});

test("a refused configuration file is shown as degraded with its reason, and healthy again once fixed", async () => {
  const { browser } = browserWithABankTab();
  const running = await startBridge(browser);
  const problem = "browser.excluded_url_hosts: rule 2 is empty";
  currentPort(running).hostSends(settingsMessageFor(bankExcluded, problem));
  await hostWelcomes(running, 7, bankExcluded);
  // The second settings message, from hostWelcomes, has no problem.
  assert.deepEqual(lastStatus(running), { state: "healthy" });
  currentPort(running).hostSends(settingsMessageFor(bankExcluded, problem));
  await settled();
  const degraded = lastStatus(running);
  assert.equal(degraded?.["state"], "degraded");
  assert.equal(degraded?.["reason"], "other");
  assert.ok(String(degraded?.["detail"]).includes(problem), String(degraded?.["detail"]));
  currentPort(running).hostSends(settingsMessageFor(bankExcluded));
  await settled();
  assert.deepEqual(lastStatus(running), { state: "healthy" });
  assert.equal(sentChanges(currentPort(running)).length, 0);
});

test("a rule the browser cannot read matches nothing, the rest apply, and only its position is shown and logged", async () => {
  const { browser, bankTab, newsTab } = browserWithABankTab();
  const running = await startWelcomedBridge(browser, bankExcluded);
  currentPort(running).hostSends(
    settingsMessageFor({ indexPrivateWindows: false, excludedUrlHosts: ["news.example", "my own bank.example", "bank.example"] }),
  );
  await settled();
  assert.ok(
    sentChanges(currentPort(running)).some((change) => change.change === "removed" && change.local_id === `tab-${String(newsTab)}`),
  );
  assert.ok(!snapshotThings(currentPort(running)).some((thing) => thing.local_id === `tab-${String(bankTab)}`));
  const status = lastStatus(running);
  assert.equal(status?.["state"], "degraded");
  assert.ok(String(status?.["detail"]).includes("rule 2"), String(status?.["detail"]));
  const logged = JSON.stringify(running.log.lines) + JSON.stringify(status);
  assert.ok(logged.includes("rule 2"), logged);
  assert.ok(!logged.includes("my own bank"), logged);
  assert.ok(!currentPort(running).disconnected);
});

test("a rule the URL parser reads as a host and more matches nothing rather than the host alone", () => {
  const read = readSettingsMessage(settingsMessageFor({ indexPrivateWindows: false, excludedUrlHosts: ["a/b", "a:1", "a／b.example"] }));
  assert.ok(read.kind === "settings");
  assert.deepEqual(read.unreadableRulePositions, [1, 2, 3]);
  assert.ok(read.settings !== undefined);
  assert.ok(!isUrlExcluded("https://a/", read.settings));
});

test("settings the bridge cannot read at all keep the last ones, and are shown", async () => {
  const { browser, bankTab } = browserWithABankTab();
  const running = await startWelcomedBridge(browser, bankExcluded);
  currentPort(running).hostSends({
    jsonrpc: "2.0",
    method: "bridge.settings",
    params: { version: { major: 1, minor: 0 }, index_private_windows: true, excluded_url_hosts: [7] },
  });
  await settled();
  assert.equal(sentChanges(currentPort(running)).length, 0);
  assertBankTabLeftOutAndDegraded(running, bankTab);
});

test("a refused file's reason never replaces the rules the bridge holds, with settings or without", async () => {
  const { browser } = browserWithABankTab();
  const running = await startWelcomedBridge(browser, bankExcluded);
  currentPort(running).hostSends(settingsMessageFor(noRules, "the file is not JSON, at line 1, column 2"));
  await settled();
  currentPort(running).hostSends(problemOnly("the file is not JSON, at line 1, column 3"));
  await settled();
  assert.equal(sentChanges(currentPort(running)).length, 0);
  assert.equal(lastStatus(running)?.["state"], "degraded");
});

test("a first session takes the last good settings that come with a refused file's reason", async () => {
  const { browser, bankTab } = browserWithABankTab();
  const running = await startBridge(browser);
  currentPort(running).hostSends(settingsMessageFor(bankExcluded, "the file is not JSON, at line 1, column 2"));
  currentPort(running).hostSends(welcomeFor(7));
  await settled();
  assertBankTabLeftOutAndDegraded(running, bankTab);
});

test("a refused file with no good settings reports nothing but its reason, and everything allowed once mended", async () => {
  const { browser, bankTab, newsTab } = browserWithABankTab();
  const running = await startBridge(browser);
  currentPort(running).hostSends(problemOnly("the file is not JSON, at line 1, column 2"));
  currentPort(running).hostSends(welcomeFor(7));
  await settled();
  assert.deepEqual(methodsPosted(running), ["hello", "provider.snapshot", "provider.status"]);
  assert.deepEqual(snapshotThings(currentPort(running)), []);
  assert.equal(lastStatus(running)?.["state"], "degraded");
  assert.ok(String(lastStatus(running)?.["detail"]).includes("no window or tab is reported"));
  // Nor is anything that changes meanwhile.
  browser.retitleTab(bankTab, "Renamed");
  await afterCoalescing(running);
  assert.deepEqual(sentChanges(currentPort(running)), []);
  currentPort(running).hostSends(settingsMessageFor(bankExcluded));
  await settled();
  const added = sentChanges(currentPort(running)).map((change) => (change.change === "added" ? change.thing.local_id : change.change));
  assert.ok(added.includes(`tab-${String(newsTab)}`), added.join());
  assert.ok(!added.includes(`tab-${String(bankTab)}`), added.join());
  assert.deepEqual(lastStatus(running), { state: "healthy" });
});

test("settings a first session cannot read report nothing", async () => {
  const { browser } = browserWithABankTab();
  const running = await startBridge(browser);
  currentPort(running).hostSends({
    jsonrpc: "2.0",
    method: "bridge.settings",
    params: { version: { major: 99, minor: 0 }, excluded_url_hosts: ["bank.example"] },
  });
  currentPort(running).hostSends(welcomeFor(7));
  await settled();
  assert.deepEqual(snapshotThings(currentPort(running)), []);
  assert.equal(lastStatus(running)?.["state"], "degraded");
});

test("a settings message is read strictly: its version, every name and every bound", () => {
  const valid = settingsMessageFor(bankExcluded) as { params: Record<string, unknown> };
  assert.deepEqual(readSettingsMessage(valid), {
    kind: "settings",
    settings: { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] },
    configurationProblem: undefined,
    unreadableRulePositions: [],
  });
  assert.deepEqual(readSettingsMessage(problemOnly("a reason")), {
    kind: "settings",
    settings: undefined,
    configurationProblem: "a reason",
    unreadableRulePositions: [],
  });
  const withParams = (params: Record<string, unknown>): unknown => ({ ...valid, params: { ...valid.params, ...params } });
  assert.deepEqual(readSettingsMessage(withParams({ version: { major: 2, minor: 0 } })), { kind: "unsupported-version" });
  const refused = [
    withParams({ extra: true }),
    withParams({ index_private_windows: "true" }),
    withParams({ excluded_url_hosts: "bank.example" }),
    withParams({ excluded_url_hosts: [7] }),
    withParams({ excluded_url_hosts: undefined }),
    withParams({ index_private_windows: undefined }),
    withParams({ excluded_url_hosts: ["a".repeat(settingsBounds.maximumHostRuleScalars + 1)] }),
    withParams({
      excluded_url_hosts: Array.from({ length: settingsBounds.maximumExcludedUrlHosts + 1 }, (_, index) => `h${String(index)}.example`),
    }),
    withParams({ configuration_problem: 3 }),
    withParams({ configuration_problem: "x".repeat(settingsBounds.maximumConfigurationProblemLength + 1) }),
    withParams({ version: { major: 1 } }),
    { ...valid, extra: 1 },
    { ...valid, params: { version: { major: 1, minor: 0 } } },
  ];
  for (const message of refused) {
    assert.equal(readSettingsMessage(message).kind, "refused", JSON.stringify(message).slice(0, 200));
  }
});

test("the bounds the bridge reads settings by are the configuration format's", () => {
  const schema = sharedJson("tfii-configuration.schema.json") as {
    properties: { browser: { properties: { excluded_url_hosts: { maxItems: number } } } };
    $defs: { host_rule: { maxLength: number } };
  };
  assert.equal(settingsBounds.maximumExcludedUrlHosts, schema.properties.browser.properties.excluded_url_hosts.maxItems);
  assert.equal(settingsBounds.maximumHostRuleScalars, schema.$defs.host_rule.maxLength);
});

test("the format's host rule pattern judges the shared rules as listed, and the bridge can match every accepted one", () => {
  const schema = sharedJson("tfii-configuration.schema.json") as {
    $defs: { host_rule: { pattern: string; minLength: number; maxLength: number } };
  };
  const rule = schema.$defs.host_rule;
  const pattern = new RegExp(rule.pattern, "u");
  const schemaAccepts = (candidate: string): boolean => {
    const length = codePointCount(candidate);
    return pattern.test(candidate) && length >= rule.minLength && length <= rule.maxLength;
  };
  const rules = sharedJson("examples/host-rules.json") as {
    accepted: string[];
    accepted_but_unreadable: string[];
    refused: string[];
  };
  const unreadablePositions = (candidate: string): unknown => {
    const read = readSettingsMessage(settingsMessageFor({ indexPrivateWindows: false, excludedUrlHosts: [candidate] }));
    return read.kind === "settings" ? read.unreadableRulePositions : read.kind;
  };
  for (const accepted of rules.accepted) {
    assert.ok(schemaAccepts(accepted), accepted);
    assert.deepEqual(unreadablePositions(accepted), [], accepted);
  }
  // Accepted by the format, which has no Unicode tables, but not a host
  // the browser reads: such a rule matches nothing and is reported.
  for (const unreadable of rules.accepted_but_unreadable) {
    assert.ok(schemaAccepts(unreadable), unreadable);
    assert.deepEqual(unreadablePositions(unreadable), [1], unreadable);
  }
  for (const refused of rules.refused) {
    assert.ok(!schemaAccepts(refused), JSON.stringify(refused));
  }
});
