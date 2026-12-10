//! Section 3 and datum Module B: products depend on `shared/` and never on
//! each other; `shared/` depends on no product; the pure crates depend only on
//! what the rules allow.

use crate::violation::Violation;

pub const RULE_NAME: &str = "dependency direction";

/// One workspace package as `cargo metadata` describes it, with paths made
/// relative to the repository root.
#[derive(Debug, Clone)]
pub struct WorkspacePackage {
    pub name: String,
    pub manifest_directory: String,
    pub dependencies: Vec<PackageDependency>,
}

#[derive(Debug, Clone)]
pub struct PackageDependency {
    pub name: String,
    /// Set for a path dependency, relative to the repository root.
    pub path: Option<String>,
    /// False for a development dependency, which only tests use.
    pub is_normal_or_build: bool,
}

#[must_use]
pub fn check(packages: &[WorkspacePackage], pure_crates: &[(&str, &[&str])]) -> Vec<Violation> {
    let mut violations = Vec::new();
    for package in packages {
        let report = |detail: String| Violation {
            path: format!("{}/Cargo.toml", package.manifest_directory),
            line_number: 0,
            rule: RULE_NAME,
            detail,
        };
        let package_owner = owning_area(&package.manifest_directory);
        for dependency in &package.dependencies {
            let Some(dependency_path) = &dependency.path else {
                continue;
            };
            let dependency_owner = owning_area(dependency_path);
            let crosses_into_a_product = dependency_owner
                .is_some_and(|owner| owner.starts_with("products/"))
                && dependency_owner != package_owner;
            if crosses_into_a_product {
                violations.push(report(format!(
                    "{} depends on {}, which belongs to {}; depend on shared/ instead",
                    package.name,
                    dependency.name,
                    dependency_owner.unwrap_or("another product"),
                )));
            }
        }
        if let Some((_, allowed)) = pure_crates
            .iter()
            .find(|(pure_name, _)| *pure_name == package.name)
        {
            for dependency in &package.dependencies {
                if dependency.is_normal_or_build && !allowed.contains(&dependency.name.as_str()) {
                    violations.push(report(format!(
                        "{} must stay pure, and {} is not on its allowed list",
                        package.name, dependency.name
                    )));
                }
            }
        }
    }
    violations
}

/// `shared` for anything under `shared/`, `products/NAME` for anything in a
/// product directory, and nothing for paths outside both.
fn owning_area(relative_path: &str) -> Option<&str> {
    if relative_path == "shared" || relative_path.starts_with("shared/") {
        return Some("shared");
    }
    let product_and_rest = relative_path.strip_prefix("products/")?;
    let product_name_length = product_and_rest.find('/').unwrap_or(product_and_rest.len());
    Some(&relative_path[.."products/".len() + product_name_length])
}

fn relative_to(absolute_path: &str, repository_root: &str) -> String {
    // Cargo reports Windows paths with backslashes; the rules use slashes.
    let normalised_path = absolute_path.replace('\\', "/");
    let normalised_root = repository_root.replace('\\', "/");
    normalised_path
        .strip_prefix(&normalised_root)
        .map_or(normalised_path.clone(), |remainder| {
            remainder.trim_start_matches('/').to_owned()
        })
}

/// Reads the output of `cargo metadata --format-version 1 --no-deps`.
///
/// # Errors
///
/// Returns a description when the JSON lacks the fields Cargo documents.
pub fn parse_cargo_metadata(
    metadata: &serde_json::Value,
    repository_root: &str,
) -> Result<Vec<WorkspacePackage>, String> {
    let packages = metadata
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or("cargo metadata has no packages array")?;
    packages
        .iter()
        .map(|package| {
            let name = package
                .get("name")
                .and_then(serde_json::Value::as_str)
                .ok_or("a package has no name")?;
            let manifest_path = package
                .get("manifest_path")
                .and_then(serde_json::Value::as_str)
                .ok_or("a package has no manifest_path")?;
            let manifest_relative = relative_to(manifest_path, repository_root);
            let manifest_directory = manifest_relative
                .strip_suffix("/Cargo.toml")
                .unwrap_or(&manifest_relative)
                .to_owned();
            let dependencies = package
                .get("dependencies")
                .and_then(serde_json::Value::as_array)
                .ok_or("a package has no dependencies array")?
                .iter()
                .map(|dependency| {
                    let dependency_name = dependency
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .ok_or("a dependency has no name")?;
                    Ok(PackageDependency {
                        name: dependency_name.to_owned(),
                        path: dependency
                            .get("path")
                            .and_then(serde_json::Value::as_str)
                            .map(|absolute| relative_to(absolute, repository_root)),
                        is_normal_or_build: dependency
                            .get("kind")
                            .and_then(serde_json::Value::as_str)
                            != Some("dev"),
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(WorkspacePackage {
                name: name.to_owned(),
                manifest_directory,
                dependencies,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{PackageDependency, WorkspacePackage, check, parse_cargo_metadata};

    fn package(
        name: &str,
        directory: &str,
        dependencies: Vec<PackageDependency>,
    ) -> WorkspacePackage {
        WorkspacePackage {
            name: name.to_owned(),
            manifest_directory: directory.to_owned(),
            dependencies,
        }
    }

    fn path_dependency(name: &str, path: &str) -> PackageDependency {
        PackageDependency {
            name: name.to_owned(),
            path: Some(path.to_owned()),
            is_normal_or_build: true,
        }
    }

    fn registry_dependency(name: &str, is_normal_or_build: bool) -> PackageDependency {
        PackageDependency {
            name: name.to_owned(),
            path: None,
            is_normal_or_build,
        }
    }

    const PURE: &[(&str, &[&str])] = &[("tfiid-search", &["frizbee"])];

    #[test]
    fn search_importing_ipc_is_reported() {
        let packages = vec![package(
            "tfiid-search",
            "products/tfiid/crates/search",
            vec![path_dependency("tfiid-ipc", "products/tfiid/crates/ipc")],
        )];
        assert_eq!(check(&packages, PURE).len(), 1);
    }

    #[test]
    fn a_pure_crate_may_use_its_allowed_dependencies_and_any_test_dependency() {
        let packages = vec![package(
            "tfiid-search",
            "products/tfiid/crates/search",
            vec![
                registry_dependency("frizbee", true),
                registry_dependency("proptest", false),
            ],
        )];
        assert_eq!(
            check(&packages, PURE),
            Vec::<crate::violation::Violation>::new()
        );
    }

    #[test]
    fn one_product_depending_on_another_is_reported() {
        let packages = vec![package(
            "tfii-cli",
            "products/tfii-cli",
            vec![path_dependency(
                "tfiid-registry",
                "products/tfiid/crates/registry",
            )],
        )];
        assert_eq!(check(&packages, PURE).len(), 1);
    }

    #[test]
    fn shared_depending_on_a_product_is_reported() {
        let packages = vec![package(
            "tfii-client",
            "shared/rust/tfii-client",
            vec![path_dependency("tfiid-ipc", "products/tfiid/crates/ipc")],
        )];
        assert_eq!(check(&packages, PURE).len(), 1);
    }

    #[test]
    fn products_depending_on_shared_and_on_their_own_crates_are_accepted() {
        let packages = vec![package(
            "tfiid",
            "products/tfiid",
            vec![
                path_dependency("tfii-protocol", "shared/rust/tfii-protocol"),
                path_dependency("tfiid-registry", "products/tfiid/crates/registry"),
            ],
        )];
        assert_eq!(
            check(&packages, PURE),
            Vec::<crate::violation::Violation>::new()
        );
    }

    #[test]
    fn cargo_metadata_paths_are_made_relative_to_the_root() {
        let metadata = serde_json::json!({
            "packages": [{
                "name": "tfii-cli",
                "manifest_path": "/work/tfii/products/tfii-cli/Cargo.toml",
                "dependencies": [
                    {"name": "tfii-client", "path": "/work/tfii/shared/rust/tfii-client", "kind": null},
                    {"name": "proptest", "kind": "dev"}
                ]
            }]
        });
        let packages = parse_cargo_metadata(&metadata, "/work/tfii").expect("well formed metadata");
        assert_eq!(packages[0].manifest_directory, "products/tfii-cli");
        assert_eq!(
            packages[0].dependencies[0].path.as_deref(),
            Some("shared/rust/tfii-client")
        );
        assert!(!packages[0].dependencies[1].is_normal_or_build);
    }
}
