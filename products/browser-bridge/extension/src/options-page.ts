// Ties the options form to its page, pages/options.html: the elements it
// reads and fills, the button and submit events, and the port the file's
// settings come over. Everything shown is set as text, never as markup. The
// few parts of the document used are declared here by hand, as the
// extension's other browser types are, so a test can stand in for them.

import { sharingChoices, type Sharing } from "./bridge-settings.js";
import type { OptionsPageApi } from "./browser-api.js";
import { fileSettingsPortName } from "./file-settings-channel.js";
import { OptionsForm, type OptionsView } from "./options-form.js";

/** The parts of an element of the page that are used. */
export interface OptionsElement {
  value: string;
  checked: boolean;
  disabled: boolean;
  textContent: string | null;
  setAttribute(name: string, value: string): void;
  replaceChildren(...children: readonly OptionsElement[]): void;
  addEventListener(type: "click" | "submit", listener: (event: { preventDefault(): void }) => void): void;
}

/** The parts of the document that are used. */
export interface OptionsDocument {
  getElementById(id: string): OptionsElement | null;
  createElement(name: "li"): OptionsElement;
}

/** The id each element has in pages/options.html. */
export const optionsElementIds = {
  form: "settings",
  hosts: "excluded-hosts",
  shareEverything: "share-everything",
  shareSiteOnly: "share-site-only",
  shareTitlesOnly: "share-titles-only",
  privateWindows: "private-windows",
  filePrivateWindows: "file-private-windows",
  save: "save",
  outcome: "outcome",
  fileHosts: "file-hosts",
  fileHostsNote: "file-hosts-note",
  copyFileHosts: "copy-file-hosts",
} as const;

/** Starts the options page: shows the settings, and goes on until the page closes. */
export function startOptionsPage(page: OptionsDocument, api: OptionsPageApi): void {
  const element = (name: keyof typeof optionsElementIds): OptionsElement => {
    const found = page.getElementById(optionsElementIds[name]);
    if (found === null) {
      throw new Error(`the options page has no ${optionsElementIds[name]}`);
    }
    return found;
  };
  const hosts = element("hosts");
  const privateWindows = element("privateWindows");
  const sharingButtons: Readonly<Record<Sharing, OptionsElement>> = {
    everything: element("shareEverything"),
    "site-only": element("shareSiteOnly"),
    "titles-only": element("shareTitlesOnly"),
  };
  const save = element("save");
  const copyFileHosts = element("copyFileHosts");
  const view: OptionsView = {
    typed: () => ({
      hostLines: hosts.value,
      indexPrivateWindows: privateWindows.checked,
      sharing: sharingChoices.find((choice) => sharingButtons[choice].checked),
    }),
    showHosts: (shown) => {
      hosts.value = shown.join("\n");
    },
    showPrivateWindows: (indexPrivateWindows) => {
      privateWindows.checked = indexPrivateWindows;
    },
    showSharing: (sharing) => {
      for (const choice of sharingChoices) {
        sharingButtons[choice].checked = choice === sharing;
      }
    },
    showHostsRefused: (refused) => {
      hosts.setAttribute("aria-invalid", String(refused));
    },
    allowSaving: (allowed) => {
      save.disabled = !allowed;
    },
    allowCopying: (allowed) => {
      copyFileHosts.disabled = !allowed;
    },
    showFileHosts: (shown, note) => {
      element("fileHosts").replaceChildren(
        ...shown.map((host) => {
          const entry = page.createElement("li");
          entry.textContent = host;
          return entry;
        }),
      );
      element("fileHostsNote").textContent = note;
    },
    showFilePrivateWindows: (note) => {
      element("filePrivateWindows").textContent = note;
    },
    showOutcome: (outcome) => {
      element("outcome").textContent = outcome;
    },
  };
  const form = new OptionsForm(api.storage, view);
  element("form").addEventListener("submit", (event) => {
    event.preventDefault();
    void form.save();
  });
  copyFileHosts.addEventListener("click", () => {
    void form.copyFileHosts();
  });
  void form.open();
  const port = api.runtime.connect({ name: fileSettingsPortName });
  port.onMessage.addListener((message) => {
    form.fileSettingsReceived(message);
  });
  port.onDisconnect.addListener(() => {
    form.fileSettingsLost();
  });
}
