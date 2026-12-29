// What the background tells the options page of the configuration file: the
// hosts it excludes and whether it allows private windows, as the native
// host last sent them, over a port the page opens. The page only listens;
// the background takes no message from it. Neither end trusts the other's
// shape: the background answers only the extension's own pages, and the page
// reads each message strictly.

import type { ExtensionPort } from "./browser-api.js";
import { hasOnly, isRecord, readHostRules, type BridgeSettings } from "./bridge-settings.js";

/** The name of the port the options page opens. */
export const fileSettingsPortName = "tfii-file-settings";

/** The file's settings as the background knows them. */
export type FileSettingsReport =
  /** The native host has sent nothing yet. */
  | { readonly state: "unknown" }
  /** The file is refused and there are no earlier good settings. */
  | { readonly state: "none-good" }
  /** The settings in force from the file, its last good ones when it is refused now. */
  | { readonly state: "known"; readonly settings: BridgeSettings; readonly fileRefused: boolean };

/** Whether a port was opened by one of the extension's own pages, to hear of the file's settings. */
export function isFileSettingsPort(
  port: ExtensionPort,
  runtime: { readonly id: string; getURL(path: string): string },
): boolean {
  return (
    port.name === fileSettingsPortName &&
    port.sender?.id === runtime.id &&
    port.sender.url?.startsWith(runtime.getURL("")) === true
  );
}

/** Reads the background's message, or gives undefined for one that is not a report. */
export function readFileSettingsReport(message: unknown): FileSettingsReport | undefined {
  if (!isRecord(message)) {
    return undefined;
  }
  const state = message["state"];
  if (state === "unknown" || state === "none-good") {
    return hasOnly(message, ["state"]) ? { state } : undefined;
  }
  const settings = message["settings"];
  const fileRefused = message["fileRefused"];
  if (
    state !== "known" ||
    !hasOnly(message, ["state", "settings", "fileRefused"]) ||
    typeof fileRefused !== "boolean" ||
    !isRecord(settings) ||
    !hasOnly(settings, ["indexPrivateWindows", "excludedUrlHosts"])
  ) {
    return undefined;
  }
  const { indexPrivateWindows, excludedUrlHosts } = settings as { indexPrivateWindows?: unknown; excludedUrlHosts?: unknown };
  const rules = readHostRules(excludedUrlHosts);
  if (typeof indexPrivateWindows !== "boolean" || rules.kind === "refused") {
    return undefined;
  }
  return { state, settings: { indexPrivateWindows, excludedUrlHosts: rules.hosts }, fileRefused };
}
