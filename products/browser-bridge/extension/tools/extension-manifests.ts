// The extension's manifest for each browser family (WD14), built from the
// bridge values the native host reads, so the id one allows is the id the
// other declares. Both are Manifest V3 and ask for `tabs`, which gives a
// tab's title and URL, and `nativeMessaging`; nothing reaches page content,
// and no host permission is asked for (section 10). Neither says anything
// about private windows: the browser's own default keeps the extension out
// of them, and the bridge excludes them besides unless configured.

import { bridgeValues } from "../src/generated/bridge-values.js";

export type ExtensionManifest = Readonly<Record<string, unknown>>;

const backgroundModule = "src/background.js";

function sharedManifest(): Record<string, unknown> {
  return {
    manifest_version: 3,
    name: "tfii browser bridge",
    description: "Lets tfii find and focus your browser windows and tabs.",
    version: bridgeValues.extensionVersion,
    permissions: ["tabs", "nativeMessaging"],
  };
}

/**
 * For Edge and Chrome: the public key fixes the extension id the host
 * allows. From version 105 an open native port keeps the service worker
 * running, so the bridge's session is not cut short when it is idle, and
 * from 111 strings offer `toWellFormed`, which every title and URL passes
 * through.
 */
export function chromiumManifest(): ExtensionManifest {
  return {
    ...sharedManifest(),
    key: bridgeValues.chromiumPublicKey,
    minimum_chrome_version: "111",
    background: { service_worker: backgroundModule, type: "module" },
  };
}

/**
 * For Firefox: the add-on id is the one the host allows. Version 128 is the
 * extended support release that first carries every Manifest V3 feature the
 * bridge uses, module background scripts included.
 */
export function firefoxManifest(): ExtensionManifest {
  return {
    ...sharedManifest(),
    browser_specific_settings: { gecko: { id: bridgeValues.firefoxExtensionId, strict_min_version: "128.0" } },
    background: { scripts: [backgroundModule], type: "module" },
  };
}
