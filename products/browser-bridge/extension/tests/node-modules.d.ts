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
}

declare module "node:buffer" {
  export const Buffer: {
    from(text: string, encoding: "base64"): Uint8Array;
  };
}

declare module "node:fs" {
  export function existsSync(path: URL): boolean;
  export function readFileSync(path: URL, encoding: "utf8"): string;
  export function writeFileSync(path: URL, text: string): void;
}

declare function structuredClone<Value>(value: Value): Value;

interface ImportMeta {
  readonly url: string;
}
