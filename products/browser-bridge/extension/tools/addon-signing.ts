// Has Mozilla sign the Firefox add-on, unlisted, through the API described at
// https://mozilla.github.io/addons-server/topics/api/addons.html. It is
// written here, with nothing but Node, because whatever does this is given
// the keys to publish the add-on: Mozilla's own tool brings over 300 packages.
//
// The version is asked for first, so a run that was stopped part way is taken
// up by the next one, and nothing is sent twice.

import { Buffer } from "node:buffer";
import { createHmac, randomUUID } from "node:crypto";

/** Where the API is. The keys are sent nowhere else. */
export const mozillaServer = "https://addons.mozilla.org/api/v5/";

/** What Mozilla allows between a token's making and its end is 300 seconds. */
const tokenSeconds = 60;

export interface SigningKeys {
  /** The JWT issuer, such as `user:12345:67`. */
  readonly issuer: string;
  readonly secret: string;
}

export interface SigningRequest {
  readonly server: string;
  readonly keys: SigningKeys;
  readonly addonId: string;
  readonly version: string;
  /** The build, packed as a zip file. */
  readonly packed: Uint8Array;
  /** Waits before Mozilla is asked again: it has no way to tell us. */
  readonly pause: () => Promise<void>;
  readonly say: (progress: string) => void;
}

interface Answer {
  readonly status: number;
  readonly ok: boolean;
  text(): Promise<string>;
  arrayBuffer(): Promise<ArrayBuffer>;
}

interface Form {
  set(name: string, value: unknown, fileName?: string): void;
}

/** The parts of Node's network globals used here. The extension itself must not have them, so they are not declared for it. */
const network = globalThis as unknown as {
  fetch(
    address: string,
    options: {
      readonly method: string;
      readonly headers: Readonly<Record<string, string>>;
      readonly body?: unknown;
      readonly redirect: "error" | "follow";
    },
  ): Promise<Answer>;
  readonly FormData: new () => Form;
  readonly Blob: new (parts: readonly Uint8Array[]) => unknown;
};

function encoded(value: unknown): string {
  return Buffer.from(JSON.stringify(value), "utf8").toString("base64url");
}

/** The token one request carries, good for a minute and used once. */
export function signingToken(keys: SigningKeys, nowSeconds: number, nonce: string): string {
  const claims = { iss: keys.issuer, jti: nonce, iat: nowSeconds, exp: nowSeconds + tokenSeconds };
  const unsigned = `${encoded({ alg: "HS256", typ: "JWT" })}.${encoded(claims)}`;
  return `${unsigned}.${createHmac("sha256", keys.secret).update(unsigned).digest("base64url")}`;
}

function field(value: unknown, name: string): unknown {
  return typeof value === "object" && value !== null ? (value as Readonly<Record<string, unknown>>)[name] : undefined;
}

class MozillaAddons {
  constructor(private readonly request: SigningRequest) {}

  /** Sends one request. The keys' token goes only to the server's own origin, and only a download may be sent on elsewhere, which `fetch` does without the token. */
  async send(method: string, address: string, body?: unknown, redirect: "error" | "follow" = "error"): Promise<Answer> {
    const url = new URL(address, this.request.server).href;
    if (!url.startsWith(new URL("/", this.request.server).href)) {
      throw new Error("Mozilla named an address that is not its own, and the keys are not sent there");
    }
    const token = signingToken(this.request.keys, Math.floor(Date.now() / 1000), randomUUID());
    const headers: Record<string, string> = { Authorization: `JWT ${token}` };
    if (typeof body === "string") {
      headers["Content-Type"] = "application/json";
    }
    return network.fetch(url, { method, headers, redirect, ...(body === undefined ? {} : { body }) });
  }

  async read(asked: string, answer: Answer): Promise<unknown> {
    const text = await answer.text();
    if (!answer.ok) {
      throw new Error(`${asked}: Mozilla answered ${String(answer.status)}: ${text.slice(0, 2000)}`);
    }
    return JSON.parse(text) as unknown;
  }
}

/** Gives the signed add-on's bytes, sending the build only if Mozilla does not have this version yet. */
export async function signedAddon(request: SigningRequest): Promise<Uint8Array> {
  const mozilla = new MozillaAddons(request);
  const addon = `addons/addon/${encodeURIComponent(request.addonId)}/`;
  const versionAddress = `${addon}versions/v${encodeURIComponent(request.version)}/`;

  let answer = await mozilla.send("GET", versionAddress);
  if (answer.status === 404) {
    request.say(`sending ${request.version} to Mozilla`);
    const upload = await sendUpload(mozilla, request);
    await mozilla.read(
      "making the version",
      await mozilla.send("PUT", addon, JSON.stringify({ version: { upload } })),
    );
    answer = await mozilla.send("GET", versionAddress);
  } else {
    request.say(`Mozilla has ${request.version} already, so nothing is sent`);
  }

  request.say("waiting for it to be signed; if this is stopped, run it again to go on");
  for (;;) {
    const file = field(await mozilla.read("reading the version", answer), "file");
    const status = field(file, "status");
    const address = field(file, "url");
    if (status === "public" && typeof address === "string") {
      const download = await mozilla.send("GET", address, undefined, "follow");
      if (!download.ok) {
        throw new Error(`downloading the signed add-on: Mozilla answered ${String(download.status)}`);
      }
      return new Uint8Array(await download.arrayBuffer());
    }
    if (status !== "unreviewed") {
      throw new Error(`Mozilla did not sign it: its status is ${JSON.stringify(status)}. The Developer Hub says why`);
    }
    await request.pause();
    answer = await mozilla.send("GET", versionAddress);
  }
}

/** Sends the build and gives the upload's id once Mozilla's validator has passed it. */
async function sendUpload(mozilla: MozillaAddons, request: SigningRequest): Promise<string> {
  const form = new network.FormData();
  form.set("channel", "unlisted");
  form.set("upload", new network.Blob([request.packed]), `${request.version}.zip`);
  let upload = await mozilla.read("sending the build", await mozilla.send("POST", "addons/upload/", form));
  const uuid = field(upload, "uuid");
  if (typeof uuid !== "string") {
    throw new Error("sending the build: Mozilla gave the upload no id");
  }
  while (field(upload, "processed") !== true) {
    await request.pause();
    upload = await mozilla.read(
      "reading the upload",
      await mozilla.send("GET", `addons/upload/${encodeURIComponent(uuid)}/`),
    );
  }
  if (field(upload, "valid") !== true) {
    throw new Error(
      `Mozilla's validator refused the build: ${JSON.stringify(field(upload, "validation"), null, 2).slice(0, 4000)}`,
    );
  }
  return uuid;
}
