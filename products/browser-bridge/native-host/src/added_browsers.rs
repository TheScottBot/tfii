//! The browsers whoever built this host let start it, besides Edge, Chrome
//! and Firefox (section 10, WD6). They are part of the program itself, so its
//! signature covers them: nothing read when it runs can add one. The build
//! script, `packaging/macos/build-release.sh`, asks about them and gives them
//! to the compiler, one on a line: family, team, signing identifier.

use crate::caller::BrowserFamily;

/// As the build gave them; empty in any other build.
#[cfg(not(test))]
pub const ADDED_BROWSERS: &str = match option_env!("TFII_ADDED_BROWSERS") {
    Some(list) => list,
    None => "",
};

/// One, so this crate's own tests can see that the host asks about it.
#[cfg(test)]
pub const ADDED_BROWSERS: &str = "firefox ABCDE12345 org.example.sealed";

// The team and the identifier become part of the text macOS is asked to
// match, so one that could change its meaning stops the build.
const _: () = assert!(
    is_well_formed(ADDED_BROWSERS),
    "TFII_ADDED_BROWSERS is not a list of FAMILY TEAM IDENTIFIER lines, of 8 at most"
);

const MOST_BROWSERS: usize = 8;
const TEAM_LENGTH: usize = 10;
const LONGEST_IDENTIFIER: usize = 128;

/// One browser of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddedBrowser<'list> {
    pub family: BrowserFamily,
    pub team: &'list str,
    pub identifier: &'list str,
}

/// The browsers of a list that is well formed; any other line is left out.
#[must_use]
pub fn browsers_in(list: &str) -> Vec<AddedBrowser<'_>> {
    list.lines()
        .filter(|line| is_well_formed(line))
        .filter_map(|line| {
            let mut words = line.split(' ');
            let family = match words.next()? {
                "firefox" => BrowserFamily::Firefox,
                "chromium" => BrowserFamily::Chromium,
                _ => return None,
            };
            Some(AddedBrowser {
                family,
                team: words.next()?,
                identifier: words.next()?,
            })
        })
        .collect()
}

/// Whether every line is a family, a team of ten capital letters and digits,
/// and an identifier of letters, digits, dots and hyphens, a space between.
/// The build script holds its list to the same rule.
#[must_use]
pub const fn is_well_formed(list: &str) -> bool {
    let list = list.as_bytes();
    let mut at = 0;
    let mut browsers = 0;
    while at < list.len() {
        at = if starts_with(list, at, b"firefox ") {
            at + b"firefox ".len()
        } else if starts_with(list, at, b"chromium ") {
            at + b"chromium ".len()
        } else {
            return false;
        };
        let team = at;
        while at < list.len() && (list[at].is_ascii_uppercase() || list[at].is_ascii_digit()) {
            at += 1;
        }
        if at - team != TEAM_LENGTH || !starts_with(list, at, b" ") {
            return false;
        }
        at += 1;
        let identifier = at;
        while at < list.len()
            && (list[at].is_ascii_alphanumeric() || list[at] == b'.' || list[at] == b'-')
        {
            at += 1;
        }
        let length = at - identifier;
        if length == 0 || length > LONGEST_IDENTIFIER {
            return false;
        }
        if at < list.len() {
            if list[at] != b'\n' {
                return false;
            }
            at += 1;
        }
        browsers += 1;
    }
    browsers <= MOST_BROWSERS
}

const fn starts_with(list: &[u8], at: usize, word: &[u8]) -> bool {
    if list.len() - at < word.len() {
        return false;
    }
    let mut offset = 0;
    while offset < word.len() {
        if list[at + offset] != word[offset] {
            return false;
        }
        offset += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{AddedBrowser, browsers_in, is_well_formed};
    use crate::caller::BrowserFamily;

    #[test]
    fn a_list_gives_each_browser_with_its_family_team_and_identifier() {
        let list = "chromium KL8N8XSYF4 com.brave.Browser\nfirefox ABCDE12345 org.example.fork-2";
        assert!(is_well_formed(list));
        assert_eq!(
            browsers_in(list),
            [
                AddedBrowser {
                    family: BrowserFamily::Chromium,
                    team: "KL8N8XSYF4",
                    identifier: "com.brave.Browser",
                },
                AddedBrowser {
                    family: BrowserFamily::Firefox,
                    team: "ABCDE12345",
                    identifier: "org.example.fork-2",
                },
            ]
        );
        assert!(is_well_formed("") && browsers_in("").is_empty());
    }

    #[test]
    fn nothing_that_could_change_what_macos_is_asked_is_well_formed() {
        let long = format!("firefox ABCDE12345 {}", "a".repeat(129));
        for line in [
            "firefox ABCDE12345 a\" or anchor apple",
            "firefox ABCDE12345 a\"",
            "firefox ABCDE1234\" org.example",
            "firefox abcde12345 org.example",
            "firefox ABCDE1234 org.example",
            "firefox ABCDE123456 org.example",
            "firefox ABCDE12345 org.exa\u{202e}mple",
            "firefox ABCDE12345 org.example\r",
            "firefox ABCDE12345 org.example ",
            "firefox ABCDE12345  org.example",
            "firefox ABCDE12345 ",
            "firefox ABCDE12345",
            "safari ABCDE12345 org.example",
            "firefox",
            " ",
            "\n",
            long.as_str(),
        ] {
            assert!(!is_well_formed(line), "{line:?}");
            assert!(browsers_in(line).is_empty(), "{line:?}");
        }
    }

    #[test]
    fn eight_browsers_are_the_most() {
        let most = ["firefox ABCDE12345 org.example"; 8].join("\n");
        assert!(is_well_formed(&most));
        assert!(!is_well_formed(&format!(
            "{most}\nfirefox ABCDE12345 org.example"
        )));
    }
}
