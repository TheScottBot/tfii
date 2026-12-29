// The extension's own manifests (WD14): one per browser family, each pinning
// the id the native host's manifest allows, and asking for nothing beyond
// tabs, native messaging and its own storage (section 10: title, URL and
// favicon only).

import * as assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import { createHash } from "node:crypto";
import { test } from "node:test";
import { bridgeValues } from "../src/generated/bridge-values.js";
import { chromiumManifest, firefoxManifest } from "../tools/extension-manifests.js";

/** A Chromium id: the first 16 bytes of the key's SHA-256, each hexadecimal digit mapped to a letter from a to p. */
function chromiumIdOf(publicKeyBase64: string): string {
  const digest = createHash("sha256").update(Buffer.from(publicKeyBase64, "base64")).digest("hex");
  return Array.from(digest.slice(0, 32)).map((digit) => String.fromCharCode(97 + Number.parseInt(digit, 16))).join("");
}

test("the Chromium manifest's key gives exactly the id the native host allows", () => {
  const manifest = chromiumManifest();
  assert.equal(manifest["key"], bridgeValues.chromiumPublicKey);
  assert.equal(chromiumIdOf(bridgeValues.chromiumPublicKey), bridgeValues.chromiumExtensionId);
});

test("the Firefox manifest's add-on id is the one the native host allows, and it declares browsing activity", () => {
  const manifest = firefoxManifest();
  assert.deepEqual(manifest["browser_specific_settings"], {
    gecko: {
      id: bridgeValues.firefoxExtensionId,
      strict_min_version: "140.0",
      data_collection_permissions: { required: ["browsingActivity"] },
    },
  });
  assert.equal(manifest["key"], undefined);
});

test("both manifests ask for tabs, native messaging and their own storage only, with no page access", () => {
  for (const manifest of [chromiumManifest(), firefoxManifest()]) {
    assert.equal(manifest["manifest_version"], 3);
    assert.equal(manifest["version"], bridgeValues.extensionVersion);
    assert.deepEqual(manifest["permissions"], ["tabs", "nativeMessaging", "storage"]);
    for (const absent of ["host_permissions", "optional_permissions", "content_scripts", "incognito", "web_accessible_resources", "externally_connectable"]) {
      assert.equal(manifest[absent], undefined, absent);
    }
    assert.deepEqual(manifest["options_ui"], { page: "pages/options.html", open_in_tab: true });
  }
});

test("Chromium runs the background as a module service worker and Firefox as a module event page", () => {
  assert.deepEqual(chromiumManifest()["background"], { service_worker: "src/background.js", type: "module" });
  assert.deepEqual(firefoxManifest()["background"], { scripts: ["src/background.js"], type: "module" });
});
