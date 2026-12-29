// The extension's real output for a browser holding everything a page can
// put in a title or URL, kept in tests/fixtures/extension-session.ndjson so
// the native host's Rust tests decode it with the Rust codec (test-T8
// finding 1). This test checks the file is exactly what the extension
// posts; set TFII_WRITE_EXTENSION_SESSION=1 to write it afresh.

import * as assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { test } from "node:test";
import { stringLengthBounds } from "../src/generated/protocol.js";
import { afterCoalescing, currentPort, startWelcomedBridge } from "./bridge-harness.js";
import { FakeBrowser, settled } from "./fake-browser.js";

const fixtureUrl = new URL("../../../tests/fixtures/extension-session.ndjson", import.meta.url);

const hostileTitles = [
  "Lone \uD800 high surrogate",
  "Lone \uDC00 low surrogate",
  "Reversed pair \uDC00\uD800",
  "Controls \u0000\u0007\u001b[31m\u007f\u0085 end",
  "Separators    and BOM ﻿",
  "\u{1F600}".repeat(stringLengthBounds.Title.maximum + 3),
  "x".repeat(stringLengthBounds.Title.maximum) + "\uD83D",
];

const hostileUrls = [
  "https://example.org/\uDBFF/lone",
  "https://example.org/" + "\u{1F600}".repeat(stringLengthBounds.MetadataValue.maximum),
  "https://user:secret@example.org/with-credentials",
  "about:config",
  "data:text/html,<title>x</title>",
  "https://example.org/\u0000control",
];

async function extensionSession(): Promise<string> {
  const browser = new FakeBrowser("firefox", "mac");
  const windowId = browser.openWindow({ quietly: true });
  hostileTitles.forEach((title, index) => {
    browser.openTab(windowId, title, hostileUrls[index % hostileUrls.length] ?? "", {
      active: index === 0,
      quietly: true,
    });
  });
  const running = await startWelcomedBridge(browser);
  browser.retitleTab(2, "Retitled \uD800 again");
  browser.openTab(windowId, "Added \uDFFF late", "https://example.org/\uD800", { active: true });
  await afterCoalescing(running);
  currentPort(running).hostSends({
    jsonrpc: "2.0",
    id: 3,
    method: "provider.focus",
    params: { local_id: "tab-2" },
  });
  await settled();
  return currentPort(running)
    .posted.map((message) => JSON.stringify(message) + "\n")
    .join("");
}

test("the extension posts exactly the session the native host's codec test decodes", async () => {
  const session = await extensionSession();
  const nodeProcess = (globalThis as Record<string, unknown>)["process"] as
    | { readonly env: Readonly<Record<string, string | undefined>> }
    | undefined;
  if (nodeProcess?.env["TFII_WRITE_EXTENSION_SESSION"] === "1") {
    writeFileSync(fixtureUrl, session);
  }
  assert.equal(readFileSync(fixtureUrl, "utf8"), session);
});
