// The script of pages/options.html: starts the page with the browser's own
// document and extension API.

import type { OptionsPageApi } from "./browser-api.js";
import { startOptionsPage, type OptionsDocument } from "./options-page.js";

const pageGlobals = globalThis as {
  readonly browser?: OptionsPageApi;
  readonly chrome?: OptionsPageApi;
  readonly document?: OptionsDocument;
};
const api = pageGlobals.browser ?? pageGlobals.chrome;

if (api === undefined || pageGlobals.document === undefined) {
  console.error("tfii browser bridge: this browser offers no extension API");
} else {
  startOptionsPage(pageGlobals.document, api);
}
