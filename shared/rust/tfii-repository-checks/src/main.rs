//! Runs the tree wide repository checks from the repository root.
//!
//! Usage, from the repository root, after
//! `cargo build -p tfii-repository-checks`:
//!     target/debug/tfii-repository-checks all
//! or name one check in place of `all`: typography, unsafe-allowlist, naming,
//! duplicate-files, required-documents, home-folders, dependency-direction,
//! generated-drift. The
//! binary is run directly because passing arguments through `cargo run` needs a bare double
//! hyphen, which the typography check rightly reports in prose.
//!
//! The commit message check is not part of `all`, because it reads a message
//! rather than the tree. `commit-message --file` takes the message file the
//! commit-msg hook is given; `commit-message --revisions` takes the arguments
//! of `git rev-list` naming the commits to check, such as a range of two
//! commit ids joined by two dots.
//!
//! Exits 0 when every chosen check passes, 1 when any violation is found, and
//! 2 when a check could not be carried out at all.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use tfii_repository_checks::violation::Violation;
use tfii_repository_checks::{
    commit_message, dependency_direction, duplicate_files, generated_drift, home_folders, naming,
    repository_rules, required_documents, tracked_files, typography, unsafe_allowlist,
};

const COMMIT_MESSAGE_CHECK: &str = "commit-message";

const CHECK_NAMES: &[&str] = &[
    "typography",
    "unsafe-allowlist",
    "naming",
    "duplicate-files",
    "required-documents",
    "home-folders",
    "dependency-direction",
    "generated-drift",
];

fn main() -> ExitCode {
    let requested: Vec<String> = std::env::args().skip(1).collect();
    if let Some((first_argument, message_arguments)) = requested.split_first()
        && first_argument == COMMIT_MESSAGE_CHECK
    {
        return check_commit_messages(message_arguments);
    }
    let chosen_checks: Vec<&str> = match requested.as_slice() {
        [single] if single == "all" => CHECK_NAMES.to_vec(),
        [single] if CHECK_NAMES.contains(&single.as_str()) => vec![single.as_str()],
        _ => {
            print_usage();
            return ExitCode::from(2);
        }
    };
    let repository_root = PathBuf::from(".");
    let mut violation_count = 0usize;
    for check_name in chosen_checks {
        match run_named_check(check_name, &repository_root) {
            Ok(violations) => {
                for violation in &violations {
                    println!("{violation}");
                }
                println!("{check_name}: {} violation(s)", violations.len());
                violation_count += violations.len();
            }
            Err(failure) => {
                eprintln!("{check_name}: could not be carried out: {failure}");
                return ExitCode::from(2);
            }
        }
    }
    if violation_count == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn print_usage() {
    eprintln!(
        "usage: tfii-repository-checks all|{}\n       tfii-repository-checks {COMMIT_MESSAGE_CHECK} \
         (--file MESSAGE_FILE | --revisions REVISIONS)",
        CHECK_NAMES.join("|")
    );
}

/// The commit message check, over one message file or over the commits that
/// `git rev-list` names.
fn check_commit_messages(message_arguments: &[String]) -> ExitCode {
    let gathered = match message_arguments {
        [flag, message_path] if flag == "--file" => read_draft_message(message_path),
        [flag, revisions @ ..] if flag == "--revisions" && !revisions.is_empty() => {
            read_commit_messages(revisions)
        }
        _ => {
            print_usage();
            return ExitCode::from(2);
        }
    };
    let gathered_messages = match gathered {
        Ok(gathered_messages) => gathered_messages,
        Err(failure) => {
            eprintln!("{COMMIT_MESSAGE_CHECK}: could not be carried out: {failure}");
            return ExitCode::from(2);
        }
    };
    let mut violation_count = 0usize;
    for gathered_message in &gathered_messages {
        // A message file is a draft git has yet to clean up; a commit's
        // message is recorded and is checked word for word, with its parents.
        let source = match &gathered_message.origin {
            MessageOrigin::Draft { comment_prefix } => {
                commit_message::MessageSource::Draft { comment_prefix }
            }
            MessageOrigin::Commit { parent_count } => {
                commit_message::MessageSource::RecordedCommit {
                    parent_count: *parent_count,
                }
            }
        };
        for violation in commit_message::check_message_from(
            &gathered_message.source_label,
            &gathered_message.message,
            source,
        ) {
            println!("{violation}");
            violation_count += 1;
        }
    }
    println!(
        "{COMMIT_MESSAGE_CHECK}: {} message(s), {violation_count} violation(s)",
        gathered_messages.len()
    );
    if violation_count == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

enum MessageOrigin {
    Draft { comment_prefix: String },
    Commit { parent_count: usize },
}

struct GatheredMessage {
    source_label: String,
    message: String,
    origin: MessageOrigin,
}

fn read_draft_message(message_path: &str) -> Result<Vec<GatheredMessage>, String> {
    let message = std::fs::read_to_string(message_path)
        .map_err(|read_error| format!("{message_path}: {read_error}"))?;
    let comment_prefix = configured_comment_prefix()?;
    Ok(vec![GatheredMessage {
        source_label: message_path.to_owned(),
        message,
        origin: MessageOrigin::Draft { comment_prefix },
    }])
}

/// Git's comment prefix: `core.commentString`, else `core.commentChar`, else
/// `#`. With `auto`, git picks a character per message that the hook cannot
/// see, so `#` is assumed and the assumption is said aloud.
fn configured_comment_prefix() -> Result<String, String> {
    for configuration_key in ["core.commentString", "core.commentChar"] {
        let git_result = Command::new("git")
            .args(["config", "--get", configuration_key])
            .output()
            .map_err(|launch_error| format!("could not run git: {launch_error}"))?;
        match git_result.status.code() {
            Some(0) => {
                let configured = String::from_utf8_lossy(&git_result.stdout)
                    .trim_end_matches(['\n', '\r'])
                    .to_owned();
                if configured == "auto" {
                    eprintln!(
                        "{COMMIT_MESSAGE_CHECK}: {configuration_key} is auto; comment lines are \
                         taken to start with {}",
                        commit_message::DEFAULT_COMMENT_PREFIX
                    );
                    return Ok(commit_message::DEFAULT_COMMENT_PREFIX.to_owned());
                }
                return Ok(configured);
            }
            // Exit status 1 means the key is not set.
            Some(1) => {}
            _ => {
                return Err(format!(
                    "git config --get {configuration_key} failed: {}",
                    String::from_utf8_lossy(&git_result.stderr).trim_end()
                ));
            }
        }
    }
    Ok(commit_message::DEFAULT_COMMENT_PREFIX.to_owned())
}

/// Each named commit's full message and parent count, labelled with its
/// abbreviated id, oldest first so the report reads in the order the commits
/// were made.
fn read_commit_messages(revisions: &[String]) -> Result<Vec<GatheredMessage>, String> {
    let commit_ids = git_output(
        &[
            &["rev-list", "--reverse"],
            revisions_as_strs(revisions).as_slice(),
        ]
        .concat(),
    )?;
    commit_ids
        .lines()
        .map(|commit_id| {
            let parents = git_output(&["log", "--max-count=1", "--format=%P", commit_id])?;
            let message = git_output(&["log", "--max-count=1", "--format=%B", commit_id])?;
            let abbreviated_id: String = commit_id.chars().take(12).collect();
            Ok(GatheredMessage {
                source_label: format!("commit {abbreviated_id}"),
                message,
                origin: MessageOrigin::Commit {
                    parent_count: parents.split_whitespace().count(),
                },
            })
        })
        .collect()
}

fn revisions_as_strs(revisions: &[String]) -> Vec<&str> {
    revisions.iter().map(String::as_str).collect()
}

fn git_output(git_arguments: &[&str]) -> Result<String, String> {
    let git_result = Command::new("git")
        .args(git_arguments)
        .output()
        .map_err(|launch_error| format!("could not run git: {launch_error}"))?;
    if !git_result.status.success() {
        return Err(format!(
            "git {} failed: {}",
            git_arguments.join(" "),
            String::from_utf8_lossy(&git_result.stderr).trim_end()
        ));
    }
    String::from_utf8(git_result.stdout)
        .map_err(|decode_error| format!("git output is not UTF-8: {decode_error}"))
}

fn run_named_check(check_name: &str, repository_root: &Path) -> Result<Vec<Violation>, String> {
    match check_name {
        "typography" => check_each_text_file(repository_root, |relative_path, contents| {
            if repository_rules::VENDORED_PATHS
                .iter()
                .any(|vendored| relative_path.starts_with(vendored))
            {
                return Vec::new();
            }
            typography::scan_text_file(
                relative_path,
                contents,
                repository_rules::UNITED_STATES_SPELLINGS,
            )
        }),
        "unsafe-allowlist" => check_each_rust_file(repository_root, |relative_path, contents| {
            unsafe_allowlist::check_rust_source(
                relative_path,
                contents,
                repository_rules::UNSAFE_ALLOWED_PATH_PREFIXES,
            )
        }),
        "naming" => {
            let mut violations =
                check_each_rust_file(repository_root, |relative_path, contents| {
                    naming::check_rust_source(
                        relative_path,
                        contents,
                        repository_rules::FORBIDDEN_NAMES,
                    )
                })?;
            let eslint_path = repository_rules::ESLINT_CONFIGURATION_WITH_FORBIDDEN_NAMES;
            let eslint_configuration =
                std::fs::read_to_string(repository_root.join(eslint_path))
                    .map_err(|read_error| format!("{eslint_path}: {read_error}"))?;
            violations.extend(naming::check_eslint_name_list(
                eslint_path,
                &eslint_configuration,
                repository_rules::FORBIDDEN_NAMES,
            ));
            Ok(violations)
        }
        "duplicate-files" => {
            let files = content_files(repository_root)?
                .into_iter()
                .map(|relative_path| {
                    std::fs::read(repository_root.join(&relative_path))
                        .map(|contents| (relative_path.clone(), contents))
                        .map_err(|read_error| format!("{relative_path}: {read_error}"))
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(duplicate_files::find_duplicates(
                &files,
                repository_rules::DUPLICATE_FILE_NAME_EXEMPTIONS,
            ))
        }
        "required-documents" => Ok(required_documents::find_missing(&content_files(
            repository_root,
        )?)),
        "home-folders" => check_each_text_file(repository_root, |relative_path, contents| {
            home_folders::scan_text_file(
                relative_path,
                contents,
                repository_rules::INVENTED_USER_NAMES,
            )
        }),
        "dependency-direction" => {
            let metadata = cargo_metadata(repository_root)?;
            let workspace_root = metadata
                .get("workspace_root")
                .and_then(serde_json::Value::as_str)
                .ok_or("cargo metadata has no workspace_root")?
                .to_owned();
            let packages = dependency_direction::parse_cargo_metadata(&metadata, &workspace_root)?;
            Ok(dependency_direction::check(
                &packages,
                repository_rules::PURE_CRATES_AND_ALLOWED_DEPENDENCIES,
            ))
        }
        "generated-drift" => check_generated_files(repository_root),
        _ => Err(format!("unknown check {check_name}")),
    }
}

/// Applies a check to every tracked file that is valid UTF-8. Anything else
/// is binary and carries no prose.
fn check_each_text_file(
    repository_root: &Path,
    check_one_file: impl Fn(&str, &str) -> Vec<Violation>,
) -> Result<Vec<Violation>, String> {
    let mut violations = Vec::new();
    for relative_path in content_files(repository_root)? {
        let contents = std::fs::read(repository_root.join(&relative_path))
            .map_err(|read_error| format!("{relative_path}: {read_error}"))?;
        if let Ok(text) = String::from_utf8(contents) {
            violations.extend(check_one_file(&relative_path, &text));
        }
    }
    Ok(violations)
}

/// The listed files whose content the checks read. A symbolic link is left
/// out: git records only its target's path, and following it could read a
/// file outside the tree.
fn content_files(repository_root: &Path) -> Result<Vec<String>, String> {
    let mut relative_paths = tracked_files::list_tracked_and_unignored_files(repository_root)?;
    relative_paths.retain(|relative_path| {
        !std::fs::symlink_metadata(repository_root.join(relative_path))
            .is_ok_and(|metadata| metadata.file_type().is_symlink())
    });
    Ok(relative_paths)
}

fn check_each_rust_file(
    repository_root: &Path,
    check_one_file: impl Fn(&str, &str) -> Vec<Violation>,
) -> Result<Vec<Violation>, String> {
    check_each_text_file(repository_root, |relative_path, contents| {
        if Path::new(relative_path)
            .extension()
            .is_some_and(|extension| extension == "rs")
        {
            check_one_file(relative_path, contents)
        } else {
            Vec::new()
        }
    })
}

fn cargo_metadata(repository_root: &Path) -> Result<serde_json::Value, String> {
    let cargo_output = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .current_dir(repository_root)
        .output()
        .map_err(|launch_error| format!("could not run cargo metadata: {launch_error}"))?;
    if !cargo_output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&cargo_output.stderr)
        ));
    }
    serde_json::from_slice(&cargo_output.stdout)
        .map_err(|parse_error| format!("cargo metadata output is not JSON: {parse_error}"))
}

fn check_generated_files(repository_root: &Path) -> Result<Vec<Violation>, String> {
    let mut violations = Vec::new();
    for generated in generated_drift::GENERATED_FILES {
        let (program, arguments) = generated
            .generator_command
            .split_first()
            .ok_or("a generated file has an empty generator command")?;
        let generator_output = Command::new(program)
            .args(arguments)
            .current_dir(repository_root)
            .output()
            .map_err(|launch_error| format!("could not run {program}: {launch_error}"))?;
        if !generator_output.status.success() {
            return Err(generated_drift::generator_failure(
                generated.committed_path,
                &generator_output.stderr,
            ));
        }
        let committed = std::fs::read_to_string(repository_root.join(generated.committed_path))
            .map_err(|read_error| format!("{}: {read_error}", generated.committed_path))?;
        let regenerated = String::from_utf8_lossy(&generator_output.stdout);
        violations.extend(generated_drift::compare(
            generated.committed_path,
            &committed,
            &regenerated,
        ));
    }
    let configuration_path = generated_drift::DUPLICATE_CODE_CONFIGURATION;
    let configuration_text = std::fs::read_to_string(repository_root.join(configuration_path))
        .map_err(|read_error| format!("{configuration_path}: {read_error}"))?;
    let configuration = serde_json::from_str(&configuration_text)
        .map_err(|parse_error| format!("{configuration_path} is not JSON: {parse_error}"))?;
    let generated_paths: Vec<&str> = generated_drift::GENERATED_FILES
        .iter()
        .map(|generated| generated.committed_path)
        .collect();
    violations.extend(generated_drift::check_duplicate_code_exclusions(
        &configuration,
        &generated_paths,
    ));
    Ok(violations)
}
