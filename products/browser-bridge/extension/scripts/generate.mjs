// Writes one generated TypeScript file to standard output (section 3: every
// type that crosses a process boundary is generated from shared/protocol,
// and CI regenerates each file and fails on any difference). Run from the
// repository root, naming the file:
//
//     node products/browser-bridge/extension/scripts/generate.mjs protocol-types
//     node products/browser-bridge/extension/scripts/generate.mjs protocol-validators
//     node products/browser-bridge/extension/scripts/generate.mjs bridge-values
//
// protocol-types: the schema's types, from json-schema-to-typescript, with
// the protocol version, the message bound and every string, integer and list
// bound as constants, because types carry no bounds (WD5).
// protocol-validators: run time validators compiled by ajv from the same
// schema, as standalone code, so the extension ships no ajv.
// bridge-values: products/browser-bridge/bridge-values.json, which the
// native host reads too, as constants.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { compile } from "json-schema-to-typescript";
import Ajv2020 from "ajv/dist/2020.js";
import standaloneCode from "ajv/dist/standalone/index.js";

const repositoryRoot = join(import.meta.dirname, "..", "..", "..", "..");
const schemaPath = join(repositoryRoot, "shared", "protocol", "tfii-protocol.schema.json");
const bridgeValuesPath = join(repositoryRoot, "products", "browser-bridge", "bridge-values.json");

/** The messages the extension sends and receives, each a choice in the schema. */
const validatedDefinitions = ["Request", "Notification", "Response"];

function generatedBanner(source) {
  return [
    "// Generated from " + source,
    "// by products/browser-bridge/extension/scripts/generate.mjs. Do not edit it:",
    "// regenerate it, as the generated drift check does.",
  ].join("\n");
}

function readJson(path) {
  return JSON.parse(readFileSync(path, "utf8"));
}

async function protocolTypes() {
  const schema = readJson(schemaPath);
  const definitionNames = Object.keys(schema.$defs);
  // The schema is a set of definitions with no root type, so a root that
  // names each one makes the generator emit them all, under their own names.
  const root = {
    ...schema,
    title: "TfiiProtocolDefinitions",
    type: "object",
    additionalProperties: false,
    properties: Object.fromEntries(
      definitionNames.map((definitionName) => [definitionName, { $ref: `#/$defs/${definitionName}` }]),
    ),
  };
  const types = await compile(root, "TfiiProtocolDefinitions", {
    bannerComment: generatedBanner("shared/protocol/tfii-protocol.schema.json"),
    additionalProperties: false,
    unreachableDefinitions: true,
    strictIndexSignatures: true,
    maxItems: -1,
    format: true,
  });
  const definitions = schema.$defs;
  const pick = (keep) =>
    Object.fromEntries(definitionNames.filter((definitionName) => keep(definitions[definitionName])).map(
      (definitionName) => [definitionName, definitions[definitionName]],
    ));
  const stringDefinitions = pick((definition) => definition.type === "string");
  const integerDefinitions = pick((definition) => definition.type === "integer");
  const listDefinitions = pick((definition) => definition.type === "array");
  const constant = (comment, name, value) =>
    `\n/** ${comment} */\nexport const ${name} = ${JSON.stringify(value, null, 2)} as const;\n`;
  const mapValues = (record, transform) =>
    Object.fromEntries(Object.entries(record).map(([key, value]) => [key, transform(value)]));
  return (
    types +
    constant(
      "The protocol version this build speaks.",
      "protocolVersion",
      schema["x-tfii-protocol-version"],
    ) +
    constant(
      "The longest message in bytes, not counting its line feed.",
      "maximumMessageBytes",
      schema["x-tfii-max-message-bytes"],
    ) +
    constant(
      "Each bounded string's length bounds in Unicode code points, by definition.",
      "stringLengthBounds",
      mapValues(stringDefinitions, (definition) => ({
        minimum: definition.minLength ?? 0,
        maximum: definition.maxLength,
      })),
    ) +
    constant(
      "Each integer's bounds, by definition.",
      "integerBounds",
      mapValues(integerDefinitions, (definition) => ({
        minimum: definition.minimum,
        maximum: definition.maximum,
      })),
    ) +
    constant(
      "The most items each list holds, by definition.",
      "listMaximumItems",
      mapValues(listDefinitions, (definition) => definition.maxItems),
    )
  );
}

/** Counts a string's length in code points, as ajv's own runtime helper does. */
const inlineCodePointLength = `function ucs2length(text) {
  let length = 0;
  for (const _codePoint of text) {
    length += 1;
  }
  return length;
}`;

function protocolValidators() {
  const schema = readJson(schemaPath);
  const ajv = new Ajv2020({ code: { source: true, esm: true }, strict: true, allErrors: false });
  ajv.addKeyword("x-tfii-protocol-version");
  ajv.addKeyword("x-tfii-max-message-bytes");
  ajv.addSchema(schema, "tfii-protocol");
  const untypedName = (definitionName) => `untypedValidate${definitionName}`;
  const exports = Object.fromEntries(
    validatedDefinitions.map((definitionName) => [
      untypedName(definitionName),
      `tfii-protocol#/$defs/${definitionName}`,
    ]),
  );
  let code = standaloneCode(ajv, exports);
  // The standalone code needs one ajv runtime helper; it is written out here
  // so the extension loads no module beyond its own.
  const helperImport = /const (\w+) = require\("ajv\/dist\/runtime\/ucs2length"\)\.default;/;
  const helperMatch = helperImport.exec(code);
  if (helperMatch !== null) {
    code = code.replace(helperImport, `${inlineCodePointLength}\nconst ${helperMatch[1]} = ucs2length;`);
  }
  if (code.includes("require(")) {
    throw new Error("the standalone validators still need a module the extension does not ship");
  }
  for (const definitionName of validatedDefinitions) {
    code = code.replace(`export const ${untypedName(definitionName)} =`, `const ${untypedName(definitionName)} =`);
  }
  const typedExports = validatedDefinitions
    .map(
      (definitionName) =>
        `\n/** True when a value is a valid ${definitionName} under the schema. */\n` +
        `export const validate${definitionName}: ProtocolValidator<${definitionName}> = ${untypedName(definitionName)};`,
    )
    .join("\n");
  return [
    "// @ts-nocheck: ajv writes this code without types; the typed exports at the end are what",
    "// other modules see.",
    generatedBanner("shared/protocol/tfii-protocol.schema.json, compiled by ajv"),
    `import type { ${validatedDefinitions.join(", ")} } from "./protocol.js";`,
    "",
    "/** One reason a value failed validation. */",
    "export interface ProtocolValidationError {",
    "  readonly instancePath: string;",
    "  readonly keyword: string;",
    "  readonly message?: string;",
    "}",
    "",
    "/** A validator: true when the value is a valid message; otherwise `errors` says why. */",
    "export interface ProtocolValidator<Message> {",
    "  (value: unknown): value is Message;",
    "  readonly errors?: readonly ProtocolValidationError[] | null;",
    "}",
    "",
    code.replace(/^"use strict";/, ""),
    typedExports,
    "",
  ].join("\n");
}

function camelCase(snakeName) {
  return snakeName.replace(/_([a-z])/g, (_underscore, letter) => letter.toUpperCase());
}

function bridgeValues() {
  const values = readJson(bridgeValuesPath);
  const camelCased = Object.fromEntries(Object.entries(values).map(([key, value]) => [camelCase(key), value]));
  return [
    generatedBanner("products/browser-bridge/bridge-values.json"),
    "",
    "/** The bridge's own values, which the native host reads from the same file. */",
    `export const bridgeValues = ${JSON.stringify(camelCased, null, 2)} as const;`,
    "",
  ].join("\n");
}

const generators = {
  "protocol-types": protocolTypes,
  "protocol-validators": protocolValidators,
  "bridge-values": bridgeValues,
};

const requested = process.argv[2];
const generator = generators[requested];
if (generator === undefined || process.argv.length !== 3) {
  process.stderr.write(`usage: node generate.mjs ${Object.keys(generators).join("|")}\n`);
  process.exit(2);
}
process.stdout.write(await generator());
