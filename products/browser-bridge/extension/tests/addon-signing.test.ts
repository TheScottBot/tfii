// The signing of the Firefox add-on, against a server on this computer in
// Mozilla's place: what is sent, in what order, and where the keys go.

import * as assert from "node:assert/strict";
import { createHmac } from "node:crypto";
import { createServer, type IncomingMessage, type Server } from "node:http";
import { test } from "node:test";
import { signedAddon, signingToken } from "../tools/addon-signing.js";

const keys = { issuer: "user:1:2", secret: "not a secret" };
const upload = "/api/v5/addons/upload/";
const addon = "/api/v5/addons/addon/bridge%40example.invalid/";
const version = `${addon}versions/v1.2.3/`;

interface Reply {
  readonly status?: number;
  readonly json?: unknown;
  readonly text?: string;
  readonly location?: string;
}

interface Seen {
  readonly line: string;
  readonly authorization: string | undefined;
  readonly body: string;
}

async function bodyOf(message: IncomingMessage): Promise<string> {
  let body = "";
  message.setEncoding("latin1");
  for await (const part of message) {
    body += part;
  }
  return body;
}

async function listening(server: Server): Promise<string> {
  await new Promise<void>((resolve) => {
    server.listen(0, "127.0.0.1", resolve);
  });
  return `http://127.0.0.1:${String(server.address().port)}`;
}

/** Serves each line's replies in turn, and runs `signedAddon` against it. */
async function signing(
  replies: Readonly<Record<string, readonly Reply[]>>,
): Promise<{ readonly seen: Seen[]; readonly pauses: number; readonly signed?: string; readonly failure?: string }> {
  const seen: Seen[] = [];
  const left = new Map(Object.entries(replies).map(([line, list]) => [line, [...list]]));
  let origin = "";
  const server = createServer((message, response) => {
    void bodyOf(message).then((body) => {
      const line = `${message.method} ${message.url}`;
      seen.push({ line, authorization: message.headers["authorization"], body });
      const reply = left.get(line)?.shift() ?? { status: 500, text: "a request the test did not expect" };
      const location = reply.location === undefined ? {} : { location: reply.location };
      response.writeHead(reply.status ?? 200, { connection: "close", ...location });
      response.end((reply.text ?? JSON.stringify(reply.json ?? null)).replaceAll("ORIGIN", origin));
    });
  });
  origin = await listening(server);
  let pauses = 0;
  try {
    const signed = await signedAddon({
      server: `${origin}/api/v5/`,
      keys,
      addonId: "bridge@example.invalid",
      version: "1.2.3",
      packed: new TextEncoder().encode("the packed build"),
      pause: () => {
        pauses += 1;
        return Promise.resolve();
      },
      say: () => undefined,
    });
    return { seen, pauses, signed: String.fromCharCode(...signed) };
  } catch (failure) {
    return { seen, pauses, failure: String(failure) };
  } finally {
    server.close();
  }
}

const signedVersion: Reply = { json: { file: { status: "public", url: "ORIGIN/files/signed.xpi" } } };
const missing: Reply = { status: 404, json: { detail: "Not found." } };

test("a new version is sent, passed, made and downloaded", async () => {
  const outcome = await signing({
    [`GET ${version}`]: [missing, { json: { file: { status: "unreviewed" } } }, signedVersion],
    [`POST ${upload}`]: [{ status: 201, json: { uuid: "abc", processed: false } }],
    [`GET ${upload}abc/`]: [{ json: { processed: false } }, { json: { processed: true, valid: true } }],
    [`PUT ${addon}`]: [{ json: {} }],
    "GET /files/signed.xpi": [{ text: "the signed add-on" }],
  });
  assert.equal(outcome.failure, undefined);
  assert.equal(outcome.signed, "the signed add-on");
  assert.equal(outcome.pauses, 3);
  assert.deepEqual(
    outcome.seen.map(({ line }) => line),
    [
      `GET ${version}`,
      `POST ${upload}`,
      `GET ${upload}abc/`,
      `GET ${upload}abc/`,
      `PUT ${addon}`,
      `GET ${version}`,
      `GET ${version}`,
      "GET /files/signed.xpi",
    ],
  );
  const form = outcome.seen[1]?.body ?? "";
  assert.match(form, /name="channel"\r\n\r\nunlisted\r\n/u);
  assert.match(form, /name="upload"; filename="1\.2\.3\.zip"\r\n[^]*\r\n\r\nthe packed build\r\n/u);
  assert.deepEqual(JSON.parse(outcome.seen[4]?.body ?? ""), { version: { upload: "abc" } });
  const tokens = outcome.seen.map(({ authorization }) => authorization ?? "");
  assert.ok(tokens.every((token) => /^JWT [\w-]+\.[\w-]+\.[\w-]+$/u.test(token)));
  assert.equal(new Set(tokens).size, tokens.length, "each request has a token of its own");
  assert.ok(!JSON.stringify(outcome.seen).includes(keys.secret), "the secret is never sent");
});

test("a version Mozilla has already is only downloaded", async () => {
  const outcome = await signing({
    [`GET ${version}`]: [signedVersion],
    "GET /files/signed.xpi": [{ text: "the signed add-on" }],
  });
  assert.equal(outcome.signed, "the signed add-on");
  assert.deepEqual(outcome.seen.map(({ line }) => line), [`GET ${version}`, "GET /files/signed.xpi"]);
});

test("a build the validator refuses makes no version, and says why", async () => {
  const outcome = await signing({
    [`GET ${version}`]: [missing],
    [`POST ${upload}`]: [{ json: { uuid: "abc", processed: true, valid: false, validation: { messages: ["bad"] } } }],
  });
  assert.match(outcome.failure ?? "", /validator refused[^]*bad/u);
  assert.equal(outcome.seen.length, 2);
});

test("refused keys, and a version not signed, are failures that say so", async () => {
  const refused = await signing({ [`GET ${version}`]: [{ status: 401, json: { detail: "wrong key" } }] });
  assert.match(refused.failure ?? "", /401[^]*wrong key/u);
  const disabled = await signing({ [`GET ${version}`]: [{ json: { file: { status: "disabled" } } }] });
  assert.match(disabled.failure ?? "", /did not sign it[^]*disabled/u);
});

test("no token goes to another server, named by Mozilla or redirected to", async () => {
  const strays: (string | undefined)[] = [];
  const stranger = createServer((message, response) => {
    strays.push(message.headers["authorization"]);
    response.writeHead(200, { connection: "close" });
    response.end("from elsewhere");
  });
  const elsewhere = await listening(stranger);
  try {
    const named = await signing({
      [`GET ${version}`]: [{ json: { file: { status: "public", url: `${elsewhere}/signed.xpi` } } }],
    });
    assert.match(named.failure ?? "", /not its own/u);
    const api = await signing({ [`GET ${version}`]: [{ status: 302, location: `${elsewhere}/` }] });
    assert.ok(api.failure !== undefined);
    assert.deepEqual(strays, []);
    const download = await signing({
      [`GET ${version}`]: [signedVersion],
      "GET /files/signed.xpi": [{ status: 302, location: `${elsewhere}/signed.xpi` }],
    });
    assert.equal(download.signed, "from elsewhere");
    assert.deepEqual(strays, [undefined]);
  } finally {
    stranger.close();
  }
});

test("a token is an HS256 JWT that lasts a minute", () => {
  const [header, claims, signature] = signingToken(keys, 1000, "once").split(".");
  const decoded = (part = "") => JSON.parse(atob(part.replaceAll("-", "+").replaceAll("_", "/"))) as unknown;
  assert.deepEqual(decoded(header), { alg: "HS256", typ: "JWT" });
  assert.deepEqual(decoded(claims), { iss: "user:1:2", jti: "once", iat: 1000, exp: 1060 });
  const expected = createHmac("sha256", keys.secret).update(`${header ?? ""}.${claims ?? ""}`).digest("base64url");
  assert.equal(signature, expected);
});
