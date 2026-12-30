// Has Mozilla sign a packed build and writes the signed add-on. Run by
// publish-addon.sh, after tsc, with the keys in WEB_EXT_API_KEY and
// WEB_EXT_API_SECRET:
//
//     node scripts/sign-addon.mjs PACKED.zip SIGNED.xpi

import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as after } from "node:timers/promises";
import { mozillaServer, signedAddon } from "../build/compiled/tools/addon-signing.js";

const [packedPath, signedPath] = process.argv.slice(2);
const { WEB_EXT_API_KEY: issuer, WEB_EXT_API_SECRET: secret } = process.env;
if (!packedPath || !signedPath || !issuer || !secret) {
  process.stderr.write("usage: sign-addon.mjs PACKED.zip SIGNED.xpi, with WEB_EXT_API_KEY and WEB_EXT_API_SECRET set\n");
  process.exit(2);
}
const manifest = JSON.parse(readFileSync(join(import.meta.dirname, "../build/firefox/manifest.json"), "utf8"));
try {
  const signed = await signedAddon({
    server: mozillaServer,
    keys: { issuer, secret },
    addonId: manifest.browser_specific_settings.gecko.id,
    version: manifest.version,
    packed: readFileSync(packedPath),
    pause: () => after(5000),
    say: (progress) => process.stdout.write(`sign-addon: ${progress}\n`),
  });
  writeFileSync(signedPath, signed, { flag: "wx" });
} catch (failure) {
  const cause = failure.cause ? ` (${failure.cause.message})` : "";
  process.stderr.write(`sign-addon: ${failure.message}${cause}\n`);
  process.exitCode = 1;
}
