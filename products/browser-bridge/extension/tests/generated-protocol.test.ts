// The generated validators keep the schema's strictness: every example
// message the other languages' tests decode is valid here, and what the
// Rust codec refuses is refused here too.

import * as assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { stringLengthBounds } from "../src/generated/protocol.js";
import { validateNotification, validateRequest, validateResponse } from "../src/generated/protocol-validators.js";

const examplesUrl = new URL("../../../../../../shared/protocol/examples/valid-messages.ndjson", import.meta.url);

function isValidMessage(message: unknown): boolean {
  return validateRequest(message) || validateNotification(message) || validateResponse(message);
}

test("every example message in shared/protocol is valid", () => {
  const lines = readFileSync(examplesUrl, "utf8")
    .split("\n")
    .filter((line) => line.trim() !== "");
  assert.ok(lines.length > 20);
  for (const line of lines) {
    assert.ok(isValidMessage(JSON.parse(line)), line);
  }
});

test("an unknown field, a missing field, a fraction and an overlong title are refused", () => {
  const status = { jsonrpc: "2.0", method: "provider.status", params: { status: { state: "healthy" } } };
  assert.ok(validateNotification(status));
  assert.ok(!isValidMessage({ ...status, extra: true }));
  assert.ok(!isValidMessage({ jsonrpc: "2.0", method: "provider.status", params: {} }));
  assert.ok(!isValidMessage({ jsonrpc: "2.0", id: 1.5, method: "providers.list", params: {} }));
  const thing = (title: string): unknown => ({
    jsonrpc: "2.0",
    method: "provider.snapshot",
    params: {
      part: 0,
      last: true,
      things: [
        {
          local_id: "tab-1",
          details: {
            title,
            kind: "browser.tab",
            application: { bundle_identifier: "org.example", display_name: "Example" },
            focusable: { state: "focusable" },
          },
        },
      ],
    },
  });
  // Bounds count code points, as the Rust codec does, so a title of the
  // longest length in characters outside the basic plane is still valid.
  assert.ok(isValidMessage(thing("\u{1F600}".repeat(stringLengthBounds.Title.maximum))));
  assert.ok(!isValidMessage(thing("x".repeat(stringLengthBounds.Title.maximum + 1))));
});
