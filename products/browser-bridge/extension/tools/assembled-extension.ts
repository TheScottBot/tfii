// Assembles the loadable extension for each browser family from the
// compiled modules: a folder each, with its manifest.json, the compiled src
// folder and the options page.

import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { chromiumManifest, firefoxManifest } from "./extension-manifests.js";

/** Writes each family's folder afresh in `destinationRoot`, and gives their paths. */
export function assembleExtensions(extensionRoot: string, destinationRoot: string): string[] {
  const families = [
    ["firefox", firefoxManifest()],
    ["chromium", chromiumManifest()],
  ] as const;
  return families.map(([familyName, manifest]) => {
    const destination = join(destinationRoot, familyName);
    rmSync(destination, { recursive: true, force: true });
    mkdirSync(destination, { recursive: true });
    cpSync(join(extensionRoot, "build", "compiled", "src"), join(destination, "src"), { recursive: true });
    cpSync(join(extensionRoot, "pages"), join(destination, "pages"), { recursive: true });
    writeFileSync(join(destination, "manifest.json"), JSON.stringify(manifest, null, 2) + "\n");
    return destination;
  });
}
