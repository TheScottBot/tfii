// Lint for the extension: typescript-eslint's strictest type-checked rules,
// with every warning an error (the check runs with --max-warnings 0), and
// the naming rule of datum 0.5: no single letter names, and none of the
// names in FORBIDDEN_NAMES of shared/rust/tfii-repository-checks/src/
// repository_rules.rs, which this list repeats because eslint cannot read
// that file. The repository naming check reports any difference.

import tseslint from "typescript-eslint";

const forbiddenNames = [
  "mgr",
  "svc",
  "util",
  "helper",
  "data",
  "item",
  "tmp",
  "buf",
  "msg",
  "cb",
  "handle",
  "process",
  "run",
  "execute",
  "ctx",
];

export default tseslint.config(
  { ignores: ["build/**", "src/generated/**"] },
  {
    files: ["**/*.ts"],
    extends: [tseslint.configs.strictTypeChecked, tseslint.configs.stylisticTypeChecked],
    languageOptions: {
      parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname },
    },
    linterOptions: { reportUnusedDisableDirectives: "error" },
    rules: {
      "id-denylist": ["error", ...forbiddenNames],
      "id-length": ["error", { min: 2, exceptions: ["_"], properties: "never" }],
      eqeqeq: "error",
      "no-console": "off",
    },
  },
);
