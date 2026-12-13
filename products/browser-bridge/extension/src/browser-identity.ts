// Which browser the extension runs in, for the hello's instance label and
// each Thing's application (sections 4 and 5). The application's bundle
// identifier is what the macOS window provider reads for the same browser,
// and on Windows the executable's name, as the schema says, so the two
// providers name one browser alike.

import type { Application } from "./generated/protocol.js";

export interface BrowserIdentity {
  readonly instanceLabel: string;
  readonly application: Application;
}

/** What the browser says about itself. */
export interface BrowserDetails {
  /** `runtime.getPlatformInfo().os`: `mac` or `win` in this delivery. */
  readonly operatingSystem: string;
  /** `runtime.getBrowserInfo().name`, which only Firefox offers. */
  readonly geckoBrowserName: string | undefined;
  /** The brands of a Chromium browser's user agent data. */
  readonly userAgentBrands: readonly string[];
}

interface KnownBrowser {
  readonly instanceLabel: string;
  readonly displayName: string;
  readonly macBundleIdentifier: string;
  readonly windowsExecutable: string;
}

const firefox: KnownBrowser = {
  instanceLabel: "Firefox",
  displayName: "Firefox",
  macBundleIdentifier: "org.mozilla.firefox",
  windowsExecutable: "firefox.exe",
};

const edge: KnownBrowser = {
  instanceLabel: "Edge",
  displayName: "Microsoft Edge",
  macBundleIdentifier: "com.microsoft.edgemac",
  windowsExecutable: "msedge.exe",
};

const chrome: KnownBrowser = {
  instanceLabel: "Chrome",
  displayName: "Google Chrome",
  macBundleIdentifier: "com.google.Chrome",
  windowsExecutable: "chrome.exe",
};

/** A Chromium browser this delivery does not name, labelled for what it is. */
const otherChromium: KnownBrowser = {
  instanceLabel: "Chromium",
  displayName: "Chromium",
  macBundleIdentifier: "org.chromium.Chromium",
  windowsExecutable: "chrome.exe",
};

function knownBrowser(details: BrowserDetails): KnownBrowser {
  if (details.geckoBrowserName !== undefined) {
    return firefox;
  }
  if (details.userAgentBrands.includes("Microsoft Edge")) {
    return edge;
  }
  if (details.userAgentBrands.includes("Google Chrome")) {
    return chrome;
  }
  return otherChromium;
}

export function identifyBrowser(details: BrowserDetails): BrowserIdentity {
  const browser = knownBrowser(details);
  const bundleIdentifier = details.operatingSystem === "win" ? browser.windowsExecutable : browser.macBundleIdentifier;
  return {
    instanceLabel: browser.instanceLabel,
    application: { bundle_identifier: bundleIdentifier, display_name: browser.displayName },
  };
}
