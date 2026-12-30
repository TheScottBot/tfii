// The folders a browser loads, assembled as the build does, in a scratch
// folder: each family's holds its manifest and every file the manifest, the
// options page and the modules name.

import * as assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { assembleExtensions } from "../tools/assembled-extension.js";
import { chromiumManifest, firefoxManifest } from "../tools/extension-manifests.js";

const thirdParty = fileURLToPath(new URL("../../../../../../third_party", import.meta.url).href);
const extensionRoot = fileURLToPath(new URL("../../../", import.meta.url).href);

test("each family's build holds its manifest, the options page and every script either needs", () => {
  const scratch = mkdtempSync(join(tmpdir(), "tfii-assembled-extension-"));
  try {
    const built = assembleExtensions(extensionRoot, scratch);
    assert.deepEqual(built, [join(scratch, "firefox"), join(scratch, "chromium")]);
    for (const [folder, manifest] of [
      [join(scratch, "firefox"), firefoxManifest()],
      [join(scratch, "chromium"), chromiumManifest()],
    ] as const) {
      assert.deepEqual(JSON.parse(readFileSync(join(folder, "manifest.json"), "utf8")), manifest);
      const page = readFileSync(join(folder, "pages", "options.html"), "utf8");
      const named = [...page.matchAll(/(?:src|href)="([^"]+)"/gu)].map(([, path]) => join(folder, "pages", path ?? ""));
      assert.deepEqual(named.sort(), [join(folder, "pages", "options.css"), join(folder, "src", "options-main.js")]);
      assert.ok(existsSync(join(folder, "src", "background.js")));
      const digest = createHash("sha256").update(readFileSync(join(folder, "fonts", "JetBrainsMono-Regular.woff2")));
      const recorded = readFileSync(join(thirdParty, "jetbrainsmono-web", "SHA256SUMS"), "utf8");
      assert.equal(recorded, `${digest.digest("hex")}  JetBrainsMono-Regular.woff2\n`);
      const licence = readFileSync(join(thirdParty, "jetbrainsmono", "OFL.txt"), "utf8");
      assert.equal(readFileSync(join(folder, "fonts", "OFL.txt"), "utf8"), licence);
      const files = readdirSync(folder, { recursive: true });
      for (const script of files.filter((file) => file.endsWith(".js"))) {
        const text = readFileSync(join(folder, script), "utf8");
        for (const [, imported] of text.matchAll(/^import .*from "(\.[^"]+)";$/gmu)) {
          named.push(join(folder, script, "..", imported ?? ""));
        }
      }
      for (const file of named) {
        assert.ok(existsSync(file), file);
      }
    }
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
});
