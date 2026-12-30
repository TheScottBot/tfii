// The few globals the extension uses, declared by hand. A Chromium
// extension's background is a service worker and Firefox's is an event page,
// so neither the DOM's types nor Node's describe it; declaring only what both
// provide, and Node too for the tests, keeps anything else from being used
// by mistake. The record is in the product's Plan record (browser API types).

declare const console: {
  error(...values: unknown[]): void;
  warn(...values: unknown[]): void;
  info(...values: unknown[]): void;
};

declare function setTimeout(callback: () => void, milliseconds: number): unknown;
declare function clearTimeout(timer: unknown): void;

declare class TextEncoder {
  encode(text: string): Uint8Array;
}

declare class URL {
  constructor(text: string, base?: string);
  /** The host name, with the port where it is not the scheme's own. */
  readonly host: string;
  readonly hostname: string;
  readonly protocol: string;
  readonly pathname: string;
  readonly href: string;
  readonly searchParams: { forEach(visit: (value: string, name: string) => void): void };
  username: string;
  password: string;
}

/** A Chromium browser's user agent data; Firefox has none. */
declare const navigator: {
  readonly userAgentData?: { readonly brands: readonly { readonly brand: string }[] };
};
