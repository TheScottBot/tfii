// Builds the loadable extension for each browser family, build/firefox and
// build/chromium, from the compiled modules. Run after tsc, from anywhere.

import { join } from "node:path";
import { assembleExtensions } from "../build/compiled/tools/assembled-extension.js";

const extensionRoot = join(import.meta.dirname, "..");

for (const destination of assembleExtensions(extensionRoot, join(extensionRoot, "build"))) {
  process.stdout.write(`built ${destination}\n`);
}
