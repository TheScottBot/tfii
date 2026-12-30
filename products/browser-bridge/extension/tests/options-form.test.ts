// The options page (T71): what it saves and refuses, what it shows of the
// configuration file, and that its page holds everything the code reaches
// for and nothing from elsewhere. The form is driven through the page's own
// wiring, on a stand in for the document.

import * as assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { settingsBounds, type BridgeSettings } from "../src/bridge-settings.js";
import { storedSettingsFor, storedSettingsKey } from "../src/extension-settings.js";
import { fileSettingsPortName, type FileSettingsReport } from "../src/file-settings-channel.js";
import { optionsElementIds, startOptionsPage, type OptionsElement } from "../src/options-page.js";
import { chromiumManifest } from "../tools/extension-manifests.js";
import { FakeExtensionPort, FakeStorage, settled } from "./fake-browser.js";

const extensionFolder = new URL("../../../", import.meta.url);
const pageUrl = new URL("pages/options.html", extensionFolder.href);
const pageText = readFileSync(pageUrl, "utf8");

const bankExcluded: BridgeSettings = { indexPrivateWindows: false, excludedUrlHosts: ["bank.example"] };

class FakeElement implements OptionsElement {
  value = "";
  checked = false;
  disabled = false;
  textContent: string | null = "";
  children: readonly OptionsElement[] = [];
  readonly attributes = new Map<string, string>();
  private readonly listeners = new Map<string, (event: { preventDefault(): void }) => void>();

  setAttribute(name: string, value: string): void {
    this.attributes.set(name, value);
  }

  replaceChildren(...children: readonly OptionsElement[]): void {
    this.children = children;
  }

  addEventListener(type: string, listener: (event: { preventDefault(): void }) => void): void {
    this.listeners.set(type, listener);
  }

  /** Fires the event, and says whether the browser's own answer to it was prevented. */
  fire(type: string): boolean {
    let prevented = false;
    this.listeners.get(type)?.({
      preventDefault: () => {
        prevented = true;
      },
    });
    return prevented;
  }
}

interface OpenPage {
  readonly storage: FakeStorage;
  readonly port: FakeExtensionPort;
  readonly element: (name: keyof typeof optionsElementIds) => FakeElement;
  readonly save: () => Promise<void>;
  readonly copy: () => Promise<void>;
}

async function openPage(storage: FakeStorage = new FakeStorage()): Promise<OpenPage> {
  const elements = new Map<string, FakeElement>(Object.values(optionsElementIds).map((id) => [id, new FakeElement()]));
  const port = new FakeExtensionPort(fileSettingsPortName);
  startOptionsPage(
    {
      getElementById: (id) => elements.get(id) ?? null,
      createElement: () => new FakeElement(),
    },
    {
      storage,
      runtime: {
        connect: ({ name }) => {
          assert.equal(name, fileSettingsPortName);
          return port;
        },
      },
    },
  );
  await settled();
  const element = (name: keyof typeof optionsElementIds): FakeElement => {
    const found = elements.get(optionsElementIds[name]);
    assert.ok(found !== undefined);
    return found;
  };
  return {
    storage,
    port,
    element,
    save: async () => {
      assert.ok(element("form").fire("submit"), "the form would have been sent by the browser");
      await settled();
    },
    copy: async () => {
      element("copyFileHosts").fire("click");
      await settled();
    },
  };
}

function storageHolding(settings: BridgeSettings): FakeStorage {
  const storage = new FakeStorage();
  storage.holdSettings(settings);
  return storage;
}

function known(excludedUrlHosts: readonly string[], fileRefused = false): FileSettingsReport {
  return { state: "known", settings: { indexPrivateWindows: false, excludedUrlHosts }, fileRefused };
}

function outcome(page: OpenPage): string {
  return page.element("outcome").textContent ?? "";
}

function fileHosts(page: OpenPage): (string | null)[] {
  return page.element("fileHosts").children.map((child) => child.textContent);
}

test("the page opens with the saved settings, the defaults when there are none", async () => {
  const saved = await openPage(storageHolding({ indexPrivateWindows: true, excludedUrlHosts: ["bank.example", "news.example"] }));
  assert.equal(saved.element("hosts").value, "bank.example\nnews.example");
  assert.equal(saved.element("privateWindows").checked, true);
  assert.equal(saved.element("save").disabled, false);
  const fresh = await openPage();
  assert.equal(fresh.element("hosts").value, "");
  assert.equal(fresh.element("privateWindows").checked, false);
  assert.equal(fresh.storage.held(storedSettingsKey), undefined);
});

test("saving stores the hosts and the choice, and says so", async () => {
  const page = await openPage();
  page.element("hosts").value = "bank.example\n\nnews.example\nBANK.example\n";
  page.element("privateWindows").checked = true;
  await page.save();
  assert.deepEqual(
    page.storage.held(storedSettingsKey),
    storedSettingsFor({ indexPrivateWindows: true, excludedUrlHosts: ["bank.example", "news.example"] }),
  );
  assert.equal(page.element("hosts").value, "bank.example\nnews.example");
  assert.match(outcome(page), /^Saved/u);
  // Its own change, heard back, does not stop it saving again.
  assert.equal(page.element("save").disabled, false);
  page.element("hosts").value = "";
  await page.save();
  assert.deepEqual(page.storage.held(storedSettingsKey), storedSettingsFor({ indexPrivateWindows: true, excludedUrlHosts: [] }));
});

test("a line that is no host is refused by its number, and what was saved stays", async () => {
  const page = await openPage(storageHolding(bankExcluded));
  page.element("hosts").value = "news.example\nhttps://news.example/";
  await page.save();
  assert.match(outcome(page), /^Not saved: line 2 /u);
  assert.equal(page.element("hosts").attributes.get("aria-invalid"), "true");
  assert.equal(page.element("hosts").value, "news.example\nhttps://news.example/");
  assert.deepEqual(page.storage.held(storedSettingsKey), storedSettingsFor(bankExcluded));
  page.element("hosts").value = "news.example";
  await page.save();
  assert.equal(page.element("hosts").attributes.get("aria-invalid"), "false");
});

test("a save the browser refuses is said, and can be tried again", async () => {
  const page = await openPage(storageHolding(bankExcluded));
  page.storage.writesFail = true;
  page.element("hosts").value = "news.example";
  await page.save();
  assert.match(outcome(page), /^Not saved/u);
  page.storage.writesFail = false;
  await page.save();
  assert.match(outcome(page), /^Saved/u);
});

test("saved settings that cannot be read are said, and only a save replaces them", async () => {
  const storage = new FakeStorage();
  storage.holdQuietly(storedSettingsKey, "damaged");
  const page = await openPage(storage);
  page.port.hostSends(known(["bank.example"]));
  assert.match(outcome(page), /cannot be read/u);
  assert.equal(page.element("copyFileHosts").disabled, true);
  assert.equal(storage.held(storedSettingsKey), "damaged");
  page.element("hosts").value = "bank.example";
  await page.save();
  assert.deepEqual(storage.held(storedSettingsKey), storedSettingsFor(bankExcluded));
  assert.equal(page.element("copyFileHosts").disabled, false);
});

test("a storage that cannot be read is never written over", async () => {
  const storage = storageHolding(bankExcluded);
  storage.readBehaviour = "fails";
  const page = await openPage(storage);
  page.port.hostSends(known(["news.example"]));
  assert.equal(page.element("save").disabled, true);
  assert.equal(page.element("copyFileHosts").disabled, true);
  await page.save();
  await page.copy();
  assert.deepEqual(storage.held(storedSettingsKey), storedSettingsFor(bankExcluded));
});

test("a change heard while the page first reads is shown, and a save keeps it", async () => {
  const storage = storageHolding({ indexPrivateWindows: false, excludedUrlHosts: [] });
  storage.readBehaviour = "settles-when-released";
  const page = await openPage(storage);
  storage.changeSettings(bankExcluded);
  assert.equal(page.element("save").disabled, true);
  storage.readBehaviour = "succeeds";
  storage.releaseReads();
  await settled();
  assert.equal(page.element("hosts").value, "bank.example");
  page.element("privateWindows").checked = true;
  await page.save();
  assert.deepEqual(storage.held(storedSettingsKey), storedSettingsFor({ indexPrivateWindows: true, excludedUrlHosts: ["bank.example"] }));
});

for (const tellsOfUnchanged of [true, false]) {
  test(`a page left open never writes over newer settings where the browser ${tellsOfUnchanged ? "tells" : "does not tell"} of an unchanged save`, async () => {
    const storage = storageHolding(bankExcluded);
    storage.tellsOfUnchanged = tellsOfUnchanged;
    const older = await openPage(storage);
    await older.save();
    older.element("hosts").value = "";
    await older.save();
    assert.match(outcome(older), /^Saved/u);
    const newer = await openPage(storage);
    newer.element("hosts").value = "bank.example";
    await newer.save();
    assert.deepEqual(storage.held(storedSettingsKey), storedSettingsFor(bankExcluded));
    assert.equal(older.element("save").disabled, true);
    await older.save();
    assert.deepEqual(storage.held(storedSettingsKey), storedSettingsFor(bankExcluded));
  });
}

test("settings changed with no event heard are found before a save or a copy, and kept", async () => {
  for (const act of ["save", "copy"] as const) {
    const page = await openPage(storageHolding(bankExcluded));
    page.port.hostSends(known(["news.example"]));
    const newer: BridgeSettings = { indexPrivateWindows: false, excludedUrlHosts: ["bank.example", "shop.example"] };
    page.storage.holdSettings(newer);
    await page[act]();
    assert.match(outcome(page), /changed elsewhere/u);
    assert.deepEqual(page.storage.held(storedSettingsKey), storedSettingsFor(newer));
  }
});

test("a save whose first look at the storage fails writes nothing, and can be tried again", async () => {
  const page = await openPage(storageHolding(bankExcluded));
  page.element("hosts").value = "news.example";
  page.storage.readBehaviour = "fails";
  await page.save();
  assert.match(outcome(page), /^Not saved/u);
  assert.deepEqual(page.storage.held(storedSettingsKey), storedSettingsFor(bankExcluded));
  page.storage.readBehaviour = "succeeds";
  await page.save();
  assert.match(outcome(page), /^Saved/u);
});

/** A page whose save of one host is still being stored when a second is typed. */
async function pageTypedInDuringASave(): Promise<OpenPage> {
  const page = await openPage();
  page.storage.holdsWrites = true;
  page.element("hosts").value = "a.example";
  await page.save();
  page.element("hosts").value = "a.example\nb.example";
  return page;
}

test("what is typed while a save is stored stays, and is not said to be saved until it is", async () => {
  const page = await pageTypedInDuringASave();
  page.element("privateWindows").checked = true;
  page.storage.releaseWrites();
  await settled();
  assert.deepEqual(page.storage.held(storedSettingsKey), storedSettingsFor({ indexPrivateWindows: false, excludedUrlHosts: ["a.example"] }));
  assert.equal(page.element("hosts").value, "a.example\nb.example");
  assert.match(outcome(page), /not saved yet/u);
  await page.save();
  page.storage.releaseWrites();
  await settled();
  assert.match(outcome(page), /^Saved\.$/u);
  assert.deepEqual(
    page.storage.held(storedSettingsKey),
    storedSettingsFor({ indexPrivateWindows: true, excludedUrlHosts: ["a.example", "b.example"] }),
  );
});

test("a second save chosen while the first is stored saves what is typed by then", async () => {
  const page = await pageTypedInDuringASave();
  await page.save();
  page.storage.releaseWrites();
  await settled();
  page.storage.releaseWrites();
  await settled();
  assert.match(outcome(page), /^Saved\.$/u);
  assert.deepEqual(
    page.storage.held(storedSettingsKey),
    storedSettingsFor({ indexPrivateWindows: false, excludedUrlHosts: ["a.example", "b.example"] }),
  );
});

test("settings changed elsewhere are never written over by a page showing older ones", async () => {
  const page = await openPage(storageHolding(bankExcluded));
  page.storage.changeSettings({ indexPrivateWindows: false, excludedUrlHosts: ["bank.example", "news.example"] });
  await settled();
  assert.match(outcome(page), /changed elsewhere/u);
  assert.equal(page.element("save").disabled, true);
  await page.save();
  assert.deepEqual(
    page.storage.held(storedSettingsKey),
    storedSettingsFor({ indexPrivateWindows: false, excludedUrlHosts: ["bank.example", "news.example"] }),
  );
});

test("the file's hosts are shown as they change, with what the file is doing", async () => {
  const page = await openPage();
  assert.match(page.element("fileHostsNote").textContent ?? "", /not been told/u);
  assert.equal(page.element("copyFileHosts").disabled, true);
  page.port.hostSends(known(["bank.example", "<b>news.example</b>"]));
  // Set as text, so nothing in a rule becomes markup.
  assert.deepEqual(fileHosts(page), ["bank.example", "<b>news.example</b>"]);
  assert.equal(page.element("copyFileHosts").disabled, false);
  page.port.hostSends(known(["bank.example"], true));
  assert.deepEqual(fileHosts(page), ["bank.example"]);
  assert.match(page.element("fileHostsNote").textContent ?? "", /refused/u);
  page.port.hostSends(known([]));
  assert.deepEqual(fileHosts(page), []);
  assert.equal(page.element("copyFileHosts").disabled, true);
  page.port.hostSends({ state: "none-good" });
  assert.match(page.element("fileHostsNote").textContent ?? "", /nothing is listed/u);
  page.port.hostSends({ state: "known" });
  assert.match(page.element("fileHostsNote").textContent ?? "", /nothing is listed/u);
  page.port.hostCloses();
  assert.match(page.element("fileHostsNote").textContent ?? "", /Open this page again/u);
});

test("the page says whether the file allows private windows", async () => {
  const page = await openPage();
  page.port.hostSends(known([]));
  assert.match(page.element("filePrivateWindows").textContent ?? "", /does not allow/u);
  page.port.hostSends({ state: "known", settings: { indexPrivateWindows: true, excludedUrlHosts: [] }, fileRefused: false });
  assert.match(page.element("filePrivateWindows").textContent ?? "", /file allows/u);
});

test("copying saves the file's hosts beside the extension's own, and only ever adds", async () => {
  const page = await openPage(storageHolding(bankExcluded));
  page.port.hostSends(known(["BANK.example", "news.example", "a b.example"]));
  // Neither an unsaved removal nor an unsaved private window tick is saved by copying.
  page.element("hosts").value = "typed.example";
  page.element("privateWindows").checked = true;
  await page.copy();
  assert.deepEqual(
    page.storage.held(storedSettingsKey),
    storedSettingsFor({ indexPrivateWindows: false, excludedUrlHosts: ["typed.example", "bank.example", "news.example"] }),
  );
  assert.equal(page.element("hosts").value, "typed.example\nbank.example\nnews.example");
  assert.match(outcome(page), /^Saved.*rule 3\..*private windows is not saved yet/u);
  assert.ok(!outcome(page).includes("a b.example"));
});

test("copying more hosts than can be held, or beside a line that is no host, saves nothing", async () => {
  const page = await openPage(storageHolding(bankExcluded));
  page.port.hostSends(known(Array.from({ length: settingsBounds.maximumExcludedUrlHosts }, (_, index) => `h${String(index)}.example`)));
  await page.copy();
  assert.match(outcome(page), /^Not saved: there are 257 hosts/u);
  page.port.hostSends(known(["news.example"]));
  page.element("hosts").value = "a b";
  await page.copy();
  assert.match(outcome(page), /^Not saved: line 1 /u);
  assert.deepEqual(page.storage.held(storedSettingsKey), storedSettingsFor(bankExcluded));
});

/** The page's tags. */
const pageTags = [...pageText.matchAll(/<([a-z0-9]+)((?:\s[^>]*)?)>/gu)].map(([, name, attributes]) => ({
  name: name ?? "",
  attributes: attributes ?? "",
}));

function attributeOf(tag: { readonly attributes: string }, name: string): string | undefined {
  return new RegExp(`\\s${name}="([^"]*)"`, "u").exec(tag.attributes)?.[1];
}

test("the manifest's options page holds each element the code reaches for, once", () => {
  assert.deepEqual(chromiumManifest()["options_ui"], { page: "pages/options.html", open_in_tab: true });
  const ids = pageTags.map((tag) => attributeOf(tag, "id")).filter((id) => id !== undefined);
  for (const id of Object.values(optionsElementIds)) {
    assert.equal(ids.filter((found) => found === id).length, 1, id);
  }
  assert.equal(new Set(ids).size, ids.length);
});

test("the options page runs only the extension's own script and style, and nothing inline or remote", () => {
  const scripts = pageTags.filter((tag) => tag.name === "script");
  assert.deepEqual(scripts.map((tag) => attributeOf(tag, "src")), ["../src/options-main.js"]);
  assert.ok(pageText.includes('<script type="module" src="../src/options-main.js"></script>'), "the script has no text of its own");
  assert.ok(existsSync(new URL("src/options-main.ts", extensionFolder.href)));
  assert.deepEqual(pageTags.filter((tag) => tag.name === "link").map((tag) => attributeOf(tag, "href")), ["options.css"]);
  const styles = readFileSync(new URL("pages/options.css", extensionFolder.href), "utf8");
  assert.ok(!/@import|url\(/u.test(styles));
  assert.ok(!pageTags.some((tag) => ["style", "iframe", "img", "base", "object"].includes(tag.name)));
  assert.ok(!/\s(?:on[a-z]+|style)=|(?:src|href|action)="(?:[a-z]+:|\/\/)/u.test(pageText));
});

test("every control on the options page is labelled, and the outcome is announced", () => {
  const labelled = pageTags.filter((tag) => tag.name === "label").map((tag) => attributeOf(tag, "for"));
  for (const control of pageTags.filter((tag) => tag.name === "textarea" || tag.name === "input")) {
    assert.ok(labelled.includes(attributeOf(control, "id")), control.attributes);
  }
  const ids = pageTags.map((tag) => attributeOf(tag, "id"));
  for (const described of pageTags.map((tag) => attributeOf(tag, "aria-describedby"))) {
    for (const id of described?.split(" ") ?? []) {
      assert.ok(ids.includes(id), id);
    }
  }
  assert.ok(pageTags.some((tag) => attributeOf(tag, "id") === optionsElementIds.outcome && attributeOf(tag, "role") === "status"));
  assert.ok(!pageTags.some((tag) => attributeOf(tag, "tabindex") !== undefined));
});
