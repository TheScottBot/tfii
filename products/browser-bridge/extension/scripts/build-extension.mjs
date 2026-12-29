// Assembles the loadable extension for each browser family from the
// compiled modules: build/firefox and build/chromium, each with its
// manifest.json, the compiled src folder and the options page. Run after tsc, from anywhere.

import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { chromiumManifest, firefoxManifest } from "../build/compiled/tools/extension-manifests.js";

const extensionRoot = join(import.meta.dirname, "..");
const compiledSource = join(extensionRoot, "build", "compiled", "src");
const pages = join(extensionRoot, "pages");

for (const [familyName, manifest] of [
  ["firefox", firefoxManifest()],
  ["chromium", chromiumManifest()],
]) {
  const destination = join(extensionRoot, "build", familyName);
  rmSync(destination, { recursive: true, force: true });
  mkdirSync(destination, { recursive: true });
  cpSync(compiledSource, join(destination, "src"), { recursive: true });
  cpSync(pages, join(destination, "pages"), { recursive: true });
  writeFileSync(join(destination, "manifest.json"), JSON.stringify(manifest, null, 2) + "\n");
  process.stdout.write(`built ${destination}\n`);
}
