//! Reading the configuration file: its place on each platform, a missing
//! file, a valid one, each refusal and each bound. Every file is written in
//! a temporary folder of the test's own.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use proptest::prelude::*;
use tfii_configuration::{
    BrowserConfiguration, Configuration, ConfigurationProblem, HostRuleProblem,
    MAXIMUM_EXCLUDED_URL_HOSTS, MAXIMUM_FILE_BYTES, MAXIMUM_HOST_RULE_SCALARS, host_rule_problem,
    last_good_path, macos_configuration_path, parse_configuration, read_bounded,
    read_configuration, read_configuration_bytes, remove_last_good, windows_configuration_path,
    write_last_good,
};

/// A folder removed when the test ends.
struct TemporaryFolder(PathBuf);

impl TemporaryFolder {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let folder = std::env::temp_dir().join(format!(
            "tfii-configuration-test-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&folder).expect("a temporary folder");
        Self(folder)
    }

    fn file(&self, contents: &[u8]) -> PathBuf {
        let path = self.0.join("configuration.json");
        std::fs::write(&path, contents).expect("written");
        path
    }
}

impl Drop for TemporaryFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn parsed(text: &str) -> Result<Configuration, ConfigurationProblem> {
    parse_configuration(text.as_bytes())
}

fn rule_refused(position: usize, problem: HostRuleProblem) -> ConfigurationProblem {
    ConfigurationProblem::HostRule { position, problem }
}

#[test]
fn the_file_is_in_the_tfii_folder_of_each_platforms_folder() {
    assert_eq!(
        macos_configuration_path(Path::new("/Users/someone")),
        Path::new("/Users/someone/Library/Application Support/tfii/configuration.json")
    );
    let roaming = Path::new("C:\\Users\\someone\\AppData\\Roaming");
    let windows_path = windows_configuration_path(roaming);
    assert_eq!(windows_path.parent().and_then(Path::parent), Some(roaming));
    assert_eq!(
        windows_path
            .components()
            .rev()
            .take(2)
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>(),
        ["configuration.json", "tfii"]
    );
}

#[cfg(target_os = "macos")]
#[test]
fn the_current_users_file_is_found_under_their_home_folder() {
    let path = tfii_configuration::configuration_path_for_current_user().expect("HOME is set");
    let home = std::env::var_os("HOME").expect("HOME is set");
    assert_eq!(path, macos_configuration_path(Path::new(&home)));
}

#[test]
fn a_missing_file_gives_the_defaults() {
    let folder = TemporaryFolder::new();
    assert_eq!(
        read_configuration_bytes(&folder.0.join("configuration.json")),
        Ok(None)
    );
    assert_eq!(
        read_configuration(&folder.0.join("configuration.json")),
        Ok(Configuration::default())
    );
    assert_eq!(
        Configuration::default().browser,
        BrowserConfiguration {
            index_private_windows: false,
            excluded_url_hosts: Vec::new(),
        }
    );
}

#[test]
fn a_valid_file_gives_its_settings() {
    let folder = TemporaryFolder::new();
    let path = folder.file(
        r#"{
            "format_version": 1,
            "browser": {
                "index_private_windows": true,
                "excluded_url_hosts": ["bank.example", "bänk.example", "xn\u002d\u002dbnk-qla.example", "Online-Bank_2.Example"]
            }
        }"#
        .as_bytes(),
    );
    assert_eq!(
        read_configuration(&path),
        Ok(Configuration {
            browser: BrowserConfiguration {
                index_private_windows: true,
                excluded_url_hosts: vec![
                    "bank.example".to_owned(),
                    "bänk.example".to_owned(),
                    "xn\u{2d}\u{2d}bnk-qla.example".to_owned(),
                    "Online-Bank_2.Example".to_owned(),
                ],
            },
        })
    );
}

#[test]
fn every_name_but_the_version_may_be_left_out() {
    for text in [
        r#"{"format_version": 1}"#,
        r#"{"format_version": 1, "browser": {}}"#,
        r#"{"format_version": 1, "browser": {"excluded_url_hosts": []}}"#,
        r#"{"format_version": 1.0, "browser": {"index_private_windows": false}}"#,
    ] {
        assert_eq!(parsed(text), Ok(Configuration::default()), "{text}");
    }
    assert_eq!(
        parsed(r#"{"format_version": 1, "browser": {"index_private_windows": true}}"#)
            .map(|configuration| configuration.browser.index_private_windows),
        Ok(true)
    );
}

#[test]
fn each_broken_rule_is_refused_with_its_reason() {
    let not_json = |line, column| ConfigurationProblem::NotJson { line, column };
    let cases: &[(&str, ConfigurationProblem)] = &[
        ("", not_json(1, 0)),
        ("{", not_json(1, 1)),
        (
            "[1]",
            ConfigurationProblem::NotAnObject { field: "the file" },
        ),
        ("{}", ConfigurationProblem::VersionMissing),
        (r#"{"browser": {}}"#, ConfigurationProblem::VersionMissing),
        (
            r#"{"format_version": 2}"#,
            ConfigurationProblem::VersionUnsupported,
        ),
        (
            r#"{"format_version": "1"}"#,
            ConfigurationProblem::VersionUnsupported,
        ),
        (
            r#"{"format_version": 1.5}"#,
            ConfigurationProblem::VersionUnsupported,
        ),
        // The version is read first, so a later version is counted as one
        // whatever else the file holds.
        (
            r#"{"format_version": 2, "theme": "Thyme"}"#,
            ConfigurationProblem::VersionUnsupported,
        ),
        (
            r#"{"format_version": 1, "format_version": 1}"#,
            ConfigurationProblem::DuplicateName {
                line: 1,
                column: 38,
            },
        ),
        (
            r#"{"format_version": 1, "theme": "Thyme"}"#,
            ConfigurationProblem::UnknownName { within: "the file" },
        ),
        (
            r#"{"format_version": 1, "browser": []}"#,
            ConfigurationProblem::NotAnObject { field: "browser" },
        ),
        (
            r#"{"format_version": 1, "browser": {"index_private": true}}"#,
            ConfigurationProblem::UnknownName { within: "browser" },
        ),
        (
            r#"{"format_version": 1, "browser": {"index_private_windows": "true"}}"#,
            ConfigurationProblem::WrongType {
                field: "browser.index_private_windows",
                expected: "true or false",
            },
        ),
        (
            r#"{"format_version": 1, "browser": {"index_private_windows": null}}"#,
            ConfigurationProblem::WrongType {
                field: "browser.index_private_windows",
                expected: "true or false",
            },
        ),
        (
            r#"{"format_version": 1, "browser": {"excluded_url_hosts": "bank.example"}}"#,
            ConfigurationProblem::WrongType {
                field: "browser.excluded_url_hosts",
                expected: "a list",
            },
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(parsed(text), Err(*expected), "{text}");
    }
}

#[test]
fn each_broken_host_rule_is_refused_by_its_position_and_reason() {
    let cases: &[(&str, ConfigurationProblem)] = &[
        (
            r#"{"format_version": 1, "browser": {"excluded_url_hosts": ["bank.example", 7]}}"#,
            rule_refused(2, HostRuleProblem::NotText),
        ),
        (
            r#"{"format_version": 1, "browser": {"excluded_url_hosts": [""]}}"#,
            rule_refused(1, HostRuleProblem::Empty),
        ),
        (
            r#"{"format_version": 1, "browser": {"excluded_url_hosts": ["ok.example", ".bank.example"]}}"#,
            rule_refused(2, HostRuleProblem::EmptyLabel),
        ),
        (
            r#"{"format_version": 1, "browser": {"excluded_url_hosts": ["bank.example."]}}"#,
            rule_refused(1, HostRuleProblem::EmptyLabel),
        ),
        (
            r#"{"format_version": 1, "browser": {"excluded_url_hosts": ["bank..example"]}}"#,
            rule_refused(1, HostRuleProblem::EmptyLabel),
        ),
        (
            r#"{"format_version": 1, "browser": {"excluded_url_hosts": [" bank.example"]}}"#,
            rule_refused(1, HostRuleProblem::ForbiddenCharacter),
        ),
        (
            r#"{"format_version": 1, "browser": {"excluded_url_hosts": ["https://bank.example"]}}"#,
            rule_refused(1, HostRuleProblem::ForbiddenCharacter),
        ),
        (
            r#"{"format_version": 1, "browser": {"excluded_url_hosts": ["bank.example:443"]}}"#,
            rule_refused(1, HostRuleProblem::ForbiddenCharacter),
        ),
        (
            r#"{"format_version": 1, "browser": {"excluded_url_hosts": ["*.bank.example"]}}"#,
            rule_refused(1, HostRuleProblem::ForbiddenCharacter),
        ),
        (
            "{\"format_version\": 1, \"browser\": {\"excluded_url_hosts\": [\"bank\u{200B}.example\"]}}",
            rule_refused(1, HostRuleProblem::ForbiddenCharacter),
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(parsed(text), Err(*expected), "{text}");
    }
}

#[test]
fn bytes_that_are_not_plain_utf8_are_refused() {
    assert_eq!(
        parse_configuration(b"\xEF\xBB\xBF{\"format_version\": 1}"),
        Err(ConfigurationProblem::ByteOrderMark)
    );
    assert_eq!(
        parse_configuration(
            b"{\"format_version\": 1, \"browser\": {\"excluded_url_hosts\": [\"\xFF\"]}}"
        ),
        Err(ConfigurationProblem::NotUtf8)
    );
    assert_eq!(
        parse_configuration(b"\xFF\xFE{\x00}\x00"),
        Err(ConfigurationProblem::NotUtf8)
    );
}

fn with_rules(rules: &[String]) -> String {
    let browser = serde_json::json!({"excluded_url_hosts": rules});
    serde_json::json!({"format_version": 1, "browser": browser}).to_string()
}

#[test]
fn the_rule_count_and_each_rules_length_are_bounded() {
    let many: Vec<String> = (0..MAXIMUM_EXCLUDED_URL_HOSTS)
        .map(|index| format!("host{index}.example"))
        .collect();
    assert_eq!(
        parsed(&with_rules(&many))
            .map(|configuration| configuration.browser.excluded_url_hosts.len()),
        Ok(MAXIMUM_EXCLUDED_URL_HOSTS)
    );
    let mut too_many = many;
    too_many.push("one-more.example".to_owned());
    assert_eq!(
        parsed(&with_rules(&too_many)),
        Err(ConfigurationProblem::TooManyHostRules)
    );

    // Labels of 50 scalars, each two bytes, joined by dots: the bound is
    // counted in scalars, not bytes.
    let long_rule = |scalars: usize| -> String {
        let label = "é".repeat(50);
        let mut rule = String::new();
        while rule.chars().count() < scalars {
            if !rule.is_empty() {
                rule.push('.');
            }
            rule.push_str(&label);
        }
        rule.chars()
            .take(scalars)
            .collect::<String>()
            .trim_end_matches('.')
            .to_owned()
    };
    let longest = long_rule(MAXIMUM_HOST_RULE_SCALARS);
    assert_eq!(longest.chars().count(), MAXIMUM_HOST_RULE_SCALARS);
    assert!(parsed(&with_rules(&[longest])).is_ok());
    let too_long = format!("a{}", long_rule(MAXIMUM_HOST_RULE_SCALARS));
    assert_eq!(
        parsed(&with_rules(&["ok.example".to_owned(), too_long])),
        Err(rule_refused(2, HostRuleProblem::TooLong))
    );
}

#[test]
fn a_file_past_the_size_bound_is_refused_before_it_is_parsed() {
    let folder = TemporaryFolder::new();
    let padded = |total: usize| {
        let mut text = b"{\"format_version\": 1}".to_vec();
        text.resize(total, b' ');
        text
    };
    assert_eq!(
        read_configuration(&folder.file(&padded(MAXIMUM_FILE_BYTES))),
        Ok(Configuration::default())
    );
    assert_eq!(
        read_configuration(&folder.file(&padded(MAXIMUM_FILE_BYTES + 1))),
        Err(ConfigurationProblem::TooLarge)
    );
    assert_eq!(
        parse_configuration(&padded(MAXIMUM_FILE_BYTES + 1)),
        Err(ConfigurationProblem::TooLarge)
    );
}

/// Serves `served_limit` bytes of `{` padding at most, counting what was
/// asked for, so a read without its bound is seen.
struct CountingReader {
    served: usize,
    served_limit: usize,
}

impl std::io::Read for CountingReader {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        let count = into.len().min(self.served_limit - self.served);
        into[..count].fill(b' ');
        self.served += count;
        Ok(count)
    }
}

#[test]
fn at_most_one_byte_past_the_size_bound_is_read() {
    let mut reader = CountingReader {
        served: 0,
        served_limit: 16 * MAXIMUM_FILE_BYTES,
    };
    assert_eq!(
        read_bounded(&mut reader),
        Err(ConfigurationProblem::TooLarge)
    );
    assert_eq!(reader.served, MAXIMUM_FILE_BYTES + 1);
    let mut small = CountingReader {
        served: 0,
        served_limit: 10,
    };
    assert_eq!(read_bounded(&mut small).map(|bytes| bytes.len()), Ok(10));
}

/// How long a read that should end at once may take before the test is
/// judged broken, far past what a loaded machine needs.
#[cfg(unix)]
const BACKSTOP: std::time::Duration = std::time::Duration::from_secs(30);

#[cfg(unix)]
#[test]
fn a_fifo_in_the_files_place_is_refused_without_waiting_for_a_writer() {
    let folder = TemporaryFolder::new();
    let path = folder.0.join("configuration.json");
    let made = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .expect("mkfifo runs");
    assert!(made.success());
    let (sender, receiver) = std::sync::mpsc::channel();
    let reading = path.clone();
    std::thread::spawn(move || {
        let _ = sender.send(read_configuration(&reading));
    });
    let read = receiver
        .recv_timeout(BACKSTOP)
        .expect("the read did not wait for a writer");
    assert_eq!(read, Err(ConfigurationProblem::Unreadable));
    // Unblock the reading thread had it been stuck, so nothing is left;
    // opened for reading and writing, this open does not wait either.
    let _ = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path);
}

#[cfg(unix)]
#[test]
fn a_link_to_nothing_is_a_missing_file() {
    let folder = TemporaryFolder::new();
    let path = folder.0.join("configuration.json");
    std::os::unix::fs::symlink(folder.0.join("gone.json"), &path).expect("a link");
    assert_eq!(read_configuration_bytes(&path), Ok(None));
    assert_eq!(read_configuration(&path), Ok(Configuration::default()));
}

#[test]
fn the_last_good_copy_is_written_whole_beside_the_file_and_removed() {
    let folder = TemporaryFolder::new();
    let path = folder.0.join("configuration.json");
    let copy = last_good_path(&path);
    assert_eq!(copy, folder.0.join("configuration.last-good.json"));
    write_last_good(&path, b"{\"format_version\": 1}").expect("written");
    assert_eq!(
        std::fs::read(&copy).expect("read"),
        b"{\"format_version\": 1}"
    );
    write_last_good(&path, b"{\"format_version\": 1.0}").expect("written again");
    assert_eq!(
        std::fs::read(&copy).expect("read"),
        b"{\"format_version\": 1.0}"
    );
    let names: Vec<String> = std::fs::read_dir(&folder.0)
        .expect("listed")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(
        names,
        ["configuration.last-good.json"],
        "no temporary file is left"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&copy)
            .expect("metadata")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    remove_last_good(&path).expect("removed");
    assert!(!copy.exists());
    remove_last_good(&path).expect("removing what is not there is no error");
}

#[test]
fn a_folder_in_the_files_place_is_refused_as_unreadable() {
    let folder = TemporaryFolder::new();
    let path = folder.0.join("configuration.json");
    std::fs::create_dir(&path).expect("a folder");
    assert_eq!(
        read_configuration(&path),
        Err(ConfigurationProblem::Unreadable)
    );
}

#[test]
fn a_reason_names_a_rule_by_its_position_and_never_quotes_the_file() {
    let secret = "my-own-bank.example";
    let refused = [
        format!(
            r#"{{"format_version": 1, "browser": {{"excluded_url_hosts": ["{secret}", "{secret}/"]}}}}"#
        ),
        format!(r#"{{"format_version": 1, "{secret}": true}}"#),
        format!(r#"{{"format_version": 1, "browser": {{"{secret}": true}}}}"#),
        format!(
            r#"{{"format_version": 1, "browser": {{"excluded_url_hosts": ["{secret}"], "x": 1}}}}"#
        ),
    ];
    for text in &refused {
        let problem = parsed(text).expect_err("refused");
        let shown = format!("{problem} {problem:?} {}", problem.category());
        assert!(!shown.contains("bank"), "{shown}");
    }
    let problem = parsed(&refused[0]).expect_err("refused");
    assert_eq!(problem.position(), Some(2));
    assert_eq!(problem.field(), Some("browser.excluded_url_hosts"));
    assert_eq!(
        problem.to_string(),
        "browser.excluded_url_hosts: rule 2 holds a character no host name holds"
    );
}

#[test]
fn a_host_rule_the_url_parser_would_read_as_a_number_or_cut_short_is_refused() {
    // The URL parser reads a host whose last label is a number as an IPv4
    // address, and refuses it unless it is one; a rule is a name, never an
    // address.
    for numeric in [
        "10.0.0.300",
        "bank.123",
        "192.168.1.1",
        "1",
        "a.0x1f",
        "a.0X",
        "é.0x",
    ] {
        assert_eq!(
            host_rule_problem(numeric),
            Some(HostRuleProblem::NumericLastLabel),
            "{numeric}"
        );
    }
    // Forms the URL parser maps to a delimiter or a dot, such as the
    // fullwidth solidus, the one dot leader and the enclosed digit with a
    // full stop.
    for mapped in [
        "a\u{FF0F}b.example",
        "a\u{FF0E}b",
        "a\u{FE6B}b",
        "a\u{2024}b",
        "a\u{2100}b",
        "a\u{2488}b",
        "a\u{1F101}b",
        "a\u{FF41}b",
    ] {
        assert_eq!(
            host_rule_problem(mapped),
            Some(HostRuleProblem::ForbiddenCharacter),
            "{mapped:?}"
        );
    }
    for mark_first in ["\u{301}a.example", "a.\u{301}b", "a.\u{20D0}b", "\u{FE20}x"] {
        assert_eq!(
            host_rule_problem(mark_first),
            Some(HostRuleProblem::MarkStartsLabel),
            "{mark_first:?}"
        );
    }
}

#[test]
fn a_host_rule_holds_labels_of_letters_digits_hyphens_and_underscores_or_any_visible_non_ascii() {
    for accepted in [
        "bank.example",
        "BANK.EXAMPLE",
        "xn\u{2d}\u{2d}bnk-qla.example",
        "bänk.example",
        "銀行.example",
        "a",
        "a-b_c.d1",
        "localhost",
        "a\u{301}b.example",
        "10.0.0.a",
        "a.0xg",
    ] {
        assert_eq!(host_rule_problem(accepted), None, "{accepted}");
    }
    for refused in [
        "a b",
        "a/b",
        "a\\b",
        "a@b",
        "a:b",
        "a?b",
        "a#b",
        "a%b",
        "a[b",
        "a]b",
        "a*b",
        "a!b",
        "a,b",
        "a'b",
        "a\"b",
        "a~b",
        "a\u{00A0}b",
        "a\u{00AD}b",
        "a\u{200D}b",
        "a\u{FEFF}b",
        "a\u{E0041}b",
        "a\u{FE0F}b",
        "a\u{0085}b",
        "a\tb",
    ] {
        assert_eq!(
            host_rule_problem(refused),
            Some(HostRuleProblem::ForbiddenCharacter),
            "{refused:?}"
        );
    }
}

proptest! {
    #[test]
    fn any_bytes_are_accepted_or_refused_without_a_panic(bytes in proptest::collection::vec(any::<u8>(), 0..512)) {
        let _ = parse_configuration(&bytes);
    }

    #[test]
    fn an_accepted_rule_is_dot_separated_non_empty_labels_within_the_bound(rule in "\\PC{0,40}") {
        if host_rule_problem(&rule).is_none() {
            prop_assert!(!rule.is_empty());
            prop_assert!(rule.chars().count() <= MAXIMUM_HOST_RULE_SCALARS);
            prop_assert!(rule.split('.').all(|label| !label.is_empty()));
            let plain = |character: char| {
                !character.is_whitespace()
                    && !character.is_control()
                    && (!character.is_ascii() || character.is_ascii_alphanumeric() || "-_.".contains(character))
            };
            prop_assert!(rule.chars().all(plain), "{:?}", rule);
        }
    }

    // The last label ends in no hexadecimal digit and no x, so it is never a
    // number such as 0x or 0xbad, which is refused.
    #[test]
    fn a_rule_accepted_alone_is_accepted_in_a_file_and_kept_as_written(rule in "([a-z0-9é_-]{0,19}[a-zé_-]\\.){0,3}[a-z0-9é-]{0,19}[g-wyzé]") {
        prop_assert_eq!(host_rule_problem(&rule), None);
        let configuration = parsed(&with_rules(std::slice::from_ref(&rule)));
        prop_assert_eq!(configuration.map(|kept| kept.browser.excluded_url_hosts), Ok(vec![rule]));
    }
}
