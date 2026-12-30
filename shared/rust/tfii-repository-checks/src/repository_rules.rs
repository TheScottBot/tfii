//! Every list a repository check consults, kept in one place (datum 0.7).

/// Path prefixes whose Rust sources may contain `unsafe` (section 3). Each
/// entry needs its reason recorded in the specification.
pub const UNSAFE_ALLOWED_PATH_PREFIXES: &[&str] = &[
    "products/provider-macos-windows/",
    "products/provider-win32-windows/",
    // The C ABI over the drawn panel renderer and the tray icon (section 3, WD21).
    "shared/rust/tfii-drawn-panel-ffi/",
    // The one AllowSetForegroundWindow call a consumer lends the foreground
    // to the Thing's own provider with (section 9, WD23).
    "shared/rust/tfii-foreground-lending/src/win32.rs",
    // The Windows named pipe (WD15, T24): the client's connection at the
    // identification level and its check of the server's user.
    "shared/rust/tfii-client/src/win32/",
    // The daemon's pipe: its security descriptor, the peer's process id
    // and token user.
    "products/tfiid/crates/ipc/src/win32/",
    // The three calls of macOS's that say who signed a program, which program
    // a process runs and which one started it (sections 10 and 11, WD6; T78).
    "shared/rust/tfii-program-identity/src/macos/calls.rs",
    // The Windows transport tests' own token and descriptor reads.
    "products/tfiid/crates/ipc/tests/win32_support/",
];

/// Crates that must stay pure (section 3): they may depend only on the crates
/// listed here, so no platform, user interface or transport crate reaches
/// them. Dependencies are added only with a datum 0.13 record.
///
/// Both read and write the generated protocol types; search also uses the
/// fuzzy matcher chosen in WD8. Dev dependencies are not limited.
pub const PURE_CRATES_AND_ALLOWED_DEPENDENCIES: &[(&str, &[&str])] = &[
    ("tfiid-registry", &["tfii-protocol"]),
    ("tfiid-search", &["tfii-protocol", "frizbee"]),
    ("tfii-tray-icon", &[]),
    ("tfii-displayable-text", &[]),
    ("tfii-drawn-panel", &["harfrust", "png", "unicode-bidi"]),
];

/// Vendored third party paths, exempt from the typography rules by explicit
/// list rather than by pattern (datum 0.8). No third party code is vendored yet.
///
/// Files a tool writes in full also belong here, since no one edits them:
/// `pnpm-lock.yaml` opens each YAML document with three hyphens.
pub const VENDORED_PATHS: &[&str] = &[
    "pnpm-lock.yaml",
    // JetBrains Mono, vendored verbatim for the Thyme theme (T9).
    "third_party/jetbrainsmono/JetBrainsMono-Regular.ttf",
    "third_party/jetbrainsmono/OFL.txt",
    // The same font for the browser extension's options page (T76).
    "third_party/jetbrainsmono-web/JetBrainsMono-Regular.woff2",
    // Unicode's variation sequence data, vendored unchanged (T29).
    "shared/rust/tfii-displayable-text/data/emoji-variation-sequences.txt",
    "shared/rust/tfii-displayable-text/data/StandardizedVariants.txt",
    "shared/rust/tfii-displayable-text/data/IVD_Sequences.txt",
    "shared/rust/tfii-displayable-text/data/license.txt",
];

/// File names that may repeat with identical content (datum Module B). None
/// yet; an entry needs its reason in `IMPLEMENTATION_DEVIATIONS.md`.
pub const DUPLICATE_FILE_NAME_EXEMPTIONS: &[&str] = &[];

/// The names that stand for a user in examples and tests. Any other name in a
/// home folder's path is taken for a real person's.
pub const INVENTED_USER_NAMES: &[&str] = &[
    "a",
    "example",
    "fixture",
    // Of the Windows experiments' tests, the last as Windows shortens a name.
    "jd-profbuild",
    "jd-profkit",
    "jdoe-kitcheck",
    "JDOE-K",
    "me",
    "planted-home-name",
    "someone",
];

/// Names datum 0.5 forbids. The browser extension's eslint configuration
/// repeats this list, since eslint cannot read it, and the naming check
/// reports any difference.
pub const FORBIDDEN_NAMES: &[&str] = &[
    "mgr", "svc", "util", "helper", "data", "item", "tmp", "buf", "msg", "cb", "handle", "process",
    "run", "execute", "ctx",
];

/// The eslint configuration whose `forbiddenNames` list must equal
/// `FORBIDDEN_NAMES`.
pub const ESLINT_CONFIGURATION_WITH_FORBIDDEN_NAMES: &str =
    "products/browser-bridge/extension/eslint.config.mjs";

/// United States spellings and their United Kingdom forms (datum 0.8). Words
/// whose United Kingdom form depends on use, such as license and program, are
/// left out, because a word list cannot tell noun from verb.
pub const UNITED_STATES_SPELLINGS: &[(&str, &str)] = &[
    ("analyze", "analyse"),
    ("analyzed", "analysed"),
    ("analyzes", "analyses"),
    ("analyzing", "analysing"),
    ("artifact", "artefact"),
    ("artifacts", "artefacts"),
    ("authorize", "authorise"),
    ("authorized", "authorised"),
    ("authorization", "authorisation"),
    ("behavior", "behaviour"),
    ("behaviors", "behaviours"),
    ("canceled", "cancelled"),
    ("canceling", "cancelling"),
    ("catalog", "catalogue"),
    ("center", "centre"),
    ("centered", "centred"),
    ("color", "colour"),
    ("colors", "colours"),
    ("customize", "customise"),
    ("customized", "customised"),
    ("defense", "defence"),
    ("deserialize", "deserialise"),
    ("deserialized", "deserialised"),
    ("favor", "favour"),
    ("favorite", "favourite"),
    ("fulfill", "fulfil"),
    ("gray", "grey"),
    ("honor", "honour"),
    ("initialize", "initialise"),
    ("initialized", "initialised"),
    ("labeled", "labelled"),
    ("labeling", "labelling"),
    ("labor", "labour"),
    ("maximize", "maximise"),
    ("minimize", "minimise"),
    ("minimized", "minimised"),
    ("modeling", "modelling"),
    ("neighbor", "neighbour"),
    ("normalize", "normalise"),
    ("normalized", "normalised"),
    ("optimize", "optimise"),
    ("optimized", "optimised"),
    ("organization", "organisation"),
    ("organize", "organise"),
    ("organized", "organised"),
    ("prioritize", "prioritise"),
    ("recognize", "recognise"),
    ("recognized", "recognised"),
    ("serialization", "serialisation"),
    ("serialize", "serialise"),
    ("serialized", "serialised"),
    ("summarize", "summarise"),
    ("synchronize", "synchronise"),
    ("synchronized", "synchronised"),
    ("traveled", "travelled"),
];
