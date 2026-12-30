//! No file names a real person's home folder. A script finds its paths from
//! where it is, from `HOME` or from git, so it works for whoever runs it, and
//! an example or a test uses one of a few invented names.

use crate::violation::Violation;

pub const RULE_NAME: &str = "home folder";

/// What comes before a user's name in a path on macOS, Linux and Windows.
const HOME_FOLDER_PARENTS: &[&str] = &["/Users/", "/home/", "\\Users\\"];

/// Reports each home folder whose user's name is not in `invented_names`.
#[must_use]
pub fn scan_text_file(
    relative_path: &str,
    contents: &str,
    invented_names: &[&str],
) -> Vec<Violation> {
    let mut violations = Vec::new();
    for (line_index, line) in contents.lines().enumerate() {
        // As JSON and source text write a Windows path.
        let line = line.replace("\\\\", "\\");
        for parent in HOME_FOLDER_PARENTS {
            for (at, _) in line.match_indices(parent) {
                let user = user_name_at_start(&line[at + parent.len()..]);
                if !user.contains(char::is_alphanumeric)
                    || is_inside_a_name(&line[..at], parent)
                    || invented_names.contains(&user)
                {
                    continue;
                }
                violations.push(Violation {
                    path: relative_path.to_owned(),
                    line_number: line_index + 1,
                    rule: RULE_NAME,
                    detail: format!(
                        "{parent}{user} names one person's folder; find the path when the script \
                         runs, or write an invented name such as {parent}someone"
                    ),
                });
            }
        }
    }
    violations
}

/// The name up to whatever ends it. A placeholder or a variable, such as
/// `$USER` or `<name>`, starts with a character no user's name has.
fn user_name_at_start(text: &str) -> &str {
    let end = text
        .find(|character: char| !(character.is_alphanumeric() || "._-".contains(character)))
        .unwrap_or(text.len());
    &text[..end]
}

/// Whether a folder called `home` is itself in another, as in `$folder/home/`,
/// where what follows is no user's name.
fn is_inside_a_name(before: &str, parent: &str) -> bool {
    parent == "/home/"
        && before
            .chars()
            .next_back()
            .is_some_and(|character| character.is_alphanumeric() || "_}.-".contains(character))
}

#[cfg(test)]
mod tests {
    use super::scan_text_file;

    fn names_reported(contents: &str) -> usize {
        scan_text_file("one.sh", contents, &["someone"]).len()
    }

    #[test]
    fn a_persons_home_folder_is_reported_on_every_platform() {
        for path in [
            ["/Users", "/pat/Repo"].concat(),
            ["file:///Users", "/pat/a.html"].concat(),
            ["\"/home", "/pat\""].concat(),
            ["C:\\Users", "\\pat\\x"].concat(),
            ["C:\\\\Users", "\\\\pat\\\\x"].concat(),
            ["-I/Users", "/josé.b"].concat(),
        ] {
            assert_eq!(names_reported(&path), 1, "{path}");
        }
    }

    #[test]
    fn the_line_is_named_and_each_folder_on_it_counts() {
        let contents = ["cd /Users", "/pat && ls /Users", "/sam\n"].concat();
        let violations = scan_text_file("one.sh", &format!("\n{contents}"), &["someone"]);
        assert_eq!(violations.len(), 2);
        assert!(
            violations
                .iter()
                .all(|violation| violation.line_number == 2)
        );
    }

    #[test]
    fn invented_names_variables_and_other_folders_are_accepted() {
        for path in [
            "/Users/someone/Library",
            "C:\\\\Users\\\\someone\\\\AppData",
            "/Users/$USER/x /Users/<name>/x /Users/... /Users/",
            "$HOME/Library",
            "$real_parent/home/Library",
            "${scratch}/home/Library",
        ] {
            assert_eq!(names_reported(path), 0, "{path}");
        }
    }
}
