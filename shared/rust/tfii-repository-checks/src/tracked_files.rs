//! Lists the files the typography and duplicate checks cover: everything git
//! tracks or would track, through the read only `git ls-files`.

use std::path::Path;
use std::process::Command;

/// # Errors
///
/// Returns a description when git cannot be run or reports failure.
pub fn list_tracked_and_unignored_files(repository_root: &Path) -> Result<Vec<String>, String> {
    let listing = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .current_dir(repository_root)
        .output()
        .map_err(|launch_error| format!("could not run git ls-files: {launch_error}"))?;
    if !listing.status.success() {
        return Err(format!(
            "git ls-files failed: {}",
            String::from_utf8_lossy(&listing.stderr)
        ));
    }
    let mut relative_paths: Vec<String> = String::from_utf8_lossy(&listing.stdout)
        .split('\0')
        .filter(|relative_path| !relative_path.is_empty())
        .map(str::to_owned)
        .collect();
    // A file deleted from the working tree but still in the index is listed
    // by git; there is nothing left to check in it.
    relative_paths.retain(|relative_path| repository_root.join(relative_path).is_file());
    relative_paths.sort();
    relative_paths.dedup();
    Ok(relative_paths)
}
