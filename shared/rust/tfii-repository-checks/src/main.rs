//! Runs the tree wide repository checks from the repository root.
//!
//! Usage, from the repository root, after
//! `cargo build -p tfii-repository-checks`:
//!     target/debug/tfii-repository-checks all
//! or name one check in place of `all`: typography, unsafe-allowlist, naming,
//! duplicate-files, dependency-direction, generated-drift. The binary is run
//! directly because passing arguments through `cargo run` needs a bare double
//! hyphen, which the typography check rightly reports in prose.
//!
//! Exits 0 when every chosen check passes, 1 when any violation is found, and
//! 2 when a check could not be carried out at all.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use tfii_repository_checks::violation::Violation;
use tfii_repository_checks::{
    dependency_direction, duplicate_files, generated_drift, naming, repository_rules,
    tracked_files, typography, unsafe_allowlist,
};

const CHECK_NAMES: &[&str] = &[
    "typography",
    "unsafe-allowlist",
    "naming",
    "duplicate-files",
    "dependency-direction",
    "generated-drift",
];

fn main() -> ExitCode {
    let requested: Vec<String> = std::env::args().skip(1).collect();
    let chosen_checks: Vec<&str> = match requested.as_slice() {
        [single] if single == "all" => CHECK_NAMES.to_vec(),
        [single] if CHECK_NAMES.contains(&single.as_str()) => vec![single.as_str()],
        _ => {
            eprintln!(
                "usage: tfii-repository-checks all|{}",
                CHECK_NAMES.join("|")
            );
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
        "naming" => check_each_rust_file(repository_root, |relative_path, contents| {
            naming::check_rust_source(relative_path, contents, repository_rules::FORBIDDEN_NAMES)
        }),
        "duplicate-files" => {
            let files = tracked_files::list_tracked_and_unignored_files(repository_root)?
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
    for relative_path in tracked_files::list_tracked_and_unignored_files(repository_root)? {
        let contents = std::fs::read(repository_root.join(&relative_path))
            .map_err(|read_error| format!("{relative_path}: {read_error}"))?;
        if let Ok(text) = String::from_utf8(contents) {
            violations.extend(check_one_file(&relative_path, &text));
        }
    }
    Ok(violations)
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
            return Err(format!(
                "the generator for {} failed",
                generated.committed_path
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
