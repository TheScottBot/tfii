// The extension's background: in Chromium browsers a service worker, in
// Firefox an event page. It starts the bridge at once, so the browser's
// event listeners are added before anything is awaited, as a service worker
// requires. An open native port keeps a Chromium service worker running.

import type { BrowserApi } from "./browser-api.js";
import { startBrowserBridge, type Scheduler } from "./browser-bridge.js";
import { defaultBridgeSettings } from "./bridge-settings.js";

const extensionGlobals = globalThis as { readonly browser?: BrowserApi; readonly chrome?: BrowserApi };
const api = extensionGlobals.browser ?? extensionGlobals.chrome;

const timerScheduler: Scheduler = {
  schedule: (callback, milliseconds) => setTimeout(callback, milliseconds),
  cancel: (timer) => {
    clearTimeout(timer);
  },
};

if (api === undefined) {
  console.error("tfii browser bridge: this browser offers no extension API");
} else {
  startBrowserBridge({
    api,
    scheduler: timerScheduler,
    log: console,
    settings: defaultBridgeSettings,
    userAgentBrands: navigator.userAgentData?.brands.map((entry) => entry.brand) ?? [],
  });
}
