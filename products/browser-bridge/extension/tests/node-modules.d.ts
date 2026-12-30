// The parts of Node's test runner, assertions and hashing the tests use,
// declared by hand rather than through Node's type package, which is not a
// recorded dependency (product Plan record, browser API types).

declare module "node:test" {
  /** Declared as returning nothing: the runner awaits each test itself. */
  export function test(name: string, body: () => void | Promise<void>): void;
}

declare module "node:assert/strict" {
  export function deepEqual(actual: unknown, expected: unknown, message?: string): void;
  export function equal(actual: unknown, expected: unknown, message?: string): void;
  export function notEqual(actual: unknown, expected: unknown, message?: string): void;
  export function ok(value: unknown, message?: string): asserts value;
  export function match(text: string, pattern: RegExp, message?: string): void;
}

declare module "node:crypto" {
  interface Hash {
    update(bytes: Uint8Array): Hash;
    digest(encoding: "hex"): string;
  }
  export function createHash(algorithm: "sha256"): Hash;
  interface Hmac {
    update(text: string): Hmac;
    digest(encoding: "base64url"): string;
  }
  export function createHmac(algorithm: "sha256", secret: string): Hmac;
  export function randomUUID(): string;
}

declare module "node:buffer" {
  export const Buffer: {
    from(text: string, encoding: "base64" | "utf8"): Uint8Array & { toString(encoding: "base64url"): string };
  };
}

declare module "node:http" {
  export interface IncomingMessage extends AsyncIterable<string> {
    readonly method: string;
    readonly url: string;
    readonly headers: Readonly<Record<string, string | undefined>>;
    setEncoding(encoding: "latin1"): void;
  }
  interface ServerResponse {
    writeHead(status: number, headers: Readonly<Record<string, string>>): void;
    end(text: string): void;
  }
  export interface Server {
    listen(port: number, host: string, listening: () => void): void;
    address(): { readonly port: number };
    close(): void;
  }
  export function createServer(answer: (message: IncomingMessage, response: ServerResponse) => void): Server;
}

declare module "node:os" {
  export function tmpdir(): string;
}

declare module "node:path" {
  export function join(...parts: readonly string[]): string;
  export function basename(path: string): string;
}

declare module "node:url" {
  export function fileURLToPath(url: string): string;
}

declare module "node:fs" {
  export function existsSync(path: URL | string): boolean;
  export function readFileSync(path: URL | string, encoding: "utf8"): string;
  export function readFileSync(path: URL | string): Uint8Array;
  export function writeFileSync(path: URL | string, text: string): void;
  export function readdirSync(path: string, options: { readonly recursive: true }): string[];
  export function mkdtempSync(prefix: string): string;
  export function mkdirSync(path: string, options: { readonly recursive: true }): void;
  export function rmSync(path: string, options: { readonly recursive: true; readonly force: true }): void;
  export function cpSync(source: string, destination: string, options: { readonly recursive: true }): void;
}

declare function atob(encoded: string): string;

declare function structuredClone<Value>(value: Value): Value;

interface ImportMeta {
  readonly url: string;
}
