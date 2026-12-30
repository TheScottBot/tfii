//! Which program started the host (section 10, WD6). The arguments say which
//! extension asked ([`crate::caller`]), but any program can write those, start
//! the genuine host and feed it false tabs. So on macOS a host signed with a
//! certificate goes on only when the program that started it is a browser
//! signed by its own vendor: Edge, Chrome, Firefox, or one named when the host
//! was built ([`crate::added_browsers`]).
//!
//! A host without a certificate, as every development build is, checks the
//! arguments alone, as before. Its own signature decides that, never the
//! browser's. On Windows nothing is asked yet (T80).

use tfii_program_identity::starter::{ProcessFacts, StarterDoubt, check_starter};
use tfii_program_identity::{OwnSignature, OwnSignatureUnreadable, VendorPrograms};

use crate::added_browsers::{ADDED_BROWSERS, browsers_in};
use crate::caller::BrowserFamily;
use crate::manifests::SupportedBrowser;

impl SupportedBrowser {
    /// The browser's own programs on macOS, every release channel of it.
    /// Named one by one, since Google and Microsoft sign other programs
    /// under the same team, some of which run any command they are given.
    #[must_use]
    pub const fn macos_programs(self) -> VendorPrograms<'static> {
        match self {
            Self::Edge => VendorPrograms {
                team: "UBF8T346G9",
                identifiers: &[
                    "com.microsoft.edgemac",
                    "com.microsoft.edgemac.Beta",
                    "com.microsoft.edgemac.Dev",
                    "com.microsoft.edgemac.Canary",
                ],
            },
            Self::Chrome => VendorPrograms {
                team: "EQHXZ8M8AV",
                identifiers: &[
                    "com.google.Chrome",
                    "com.google.Chrome.beta",
                    "com.google.Chrome.dev",
                    "com.google.Chrome.canary",
                ],
            },
            // Beta and the extended support release share the release's.
            Self::Firefox => VendorPrograms {
                team: "43AQ936H96",
                identifiers: &[
                    "org.mozilla.firefox",
                    "org.mozilla.firefoxdeveloperedition",
                    "org.mozilla.nightly",
                ],
            },
        }
    }
}

/// What is known of the browser that started the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartedBy {
    /// A browser macOS vouches for, by its process id.
    CheckedBrowser(u32),
    /// Not asked: this host has no certificate.
    Unchecked,
}

/// Why the host refused what started it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserRefusal {
    /// What started it has ended.
    Gone,
    /// Its parent has become another program since it started the host.
    Changed,
    /// It is no browser the host's manifests are for.
    NotABrowser,
    /// The host's own signature could not be read, which is never taken for
    /// having none.
    OwnSignatureUnreadable,
}

impl BrowserRefusal {
    /// The category logged for it.
    #[must_use]
    pub const fn category(self) -> &'static str {
        match self {
            Self::Gone => "browser_gone",
            Self::Changed => "browser_changed_since_start",
            Self::NotABrowser => "browser_not_recognised",
            Self::OwnSignatureUnreadable => "own_signature_unreadable",
        }
    }
}

/// Checks that a browser of `family`, as the arguments gave it, started this
/// host, when the host is signed with a certificate. The browsers sealed in
/// when it was built are accepted besides those it is registered with.
///
/// # Errors
///
/// As [`BrowserRefusal`].
pub fn check_browser(
    family: BrowserFamily,
    own: Result<OwnSignature, OwnSignatureUnreadable>,
    facts: &impl ProcessFacts,
) -> Result<StartedBy, BrowserRefusal> {
    check_browser_with(family, own, facts, ADDED_BROWSERS)
}

fn check_browser_with(
    family: BrowserFamily,
    own: Result<OwnSignature, OwnSignatureUnreadable>,
    facts: &impl ProcessFacts,
    added: &str,
) -> Result<StartedBy, BrowserRefusal> {
    match own {
        Err(OwnSignatureUnreadable) => return Err(BrowserRefusal::OwnSignatureUnreadable),
        Ok(OwnSignature::WithoutCertificate) => return Ok(StartedBy::Unchecked),
        Ok(OwnSignature::Certificate(_)) => {}
    }
    let added = browsers_in(added);
    let mut programs: Vec<VendorPrograms<'_>> = SupportedBrowser::ALL
        .into_iter()
        .filter(|browser| browser.family() == family)
        .map(SupportedBrowser::macos_programs)
        .collect();
    programs.extend(
        added
            .iter()
            .filter(|browser| browser.family == family)
            .map(|browser| VendorPrograms {
                team: browser.team,
                identifiers: std::slice::from_ref(&browser.identifier),
            }),
    );
    check_starter(facts, &programs)
        .map(StartedBy::CheckedBrowser)
        .map_err(|doubt| match doubt {
            StarterDoubt::Gone => BrowserRefusal::Gone,
            StarterDoubt::Changed => BrowserRefusal::Changed,
            StarterDoubt::NotOneOfThese => BrowserRefusal::NotABrowser,
        })
}

#[cfg(test)]
mod tests {
    use tfii_program_identity::starter::ProcessFacts;
    use tfii_program_identity::{
        CertificateHash, OwnSignature, OwnSignatureUnreadable, VendorPrograms,
    };

    use super::{BrowserRefusal, StartedBy};
    use crate::caller::BrowserFamily;
    use crate::manifests::SupportedBrowser;

    const SIGNED: Result<OwnSignature, OwnSignatureUnreadable> =
        Ok(OwnSignature::Certificate(CertificateHash([7; 20])));
    const PARENT: u32 = 40;

    /// By a host nobody added a browser to.
    fn check_browser(
        family: BrowserFamily,
        own: Result<OwnSignature, OwnSignatureUnreadable>,
        facts: &impl ProcessFacts,
    ) -> Result<StartedBy, BrowserRefusal> {
        super::check_browser_with(family, own, facts, "")
    }

    /// A parent that runs `program`, given by its team and identifier.
    struct Parent {
        process_id: u32,
        version: i32,
        program: (&'static str, &'static str),
    }

    impl Parent {
        const fn running(team: &'static str, identifier: &'static str) -> Self {
            Self {
                process_id: PARENT,
                version: 700,
                program: (team, identifier),
            }
        }
    }

    impl ProcessFacts for Parent {
        fn parent_id(&self) -> u32 {
            self.process_id
        }

        fn version_of_starter(&self) -> Option<i32> {
            Some(700)
        }

        fn version_of(&self, _process_id: u32) -> Option<i32> {
            Some(self.version)
        }

        fn runs_one_of(&self, _process_id: u32, programs: &VendorPrograms<'_>) -> bool {
            programs.team == self.program.0 && programs.identifiers.contains(&self.program.1)
        }
    }

    /// Asked of nothing: a host without a certificate looks at no parent.
    struct NoOneAsks;

    impl ProcessFacts for NoOneAsks {
        fn parent_id(&self) -> u32 {
            panic!("asked for the parent")
        }

        fn version_of_starter(&self) -> Option<i32> {
            panic!("asked for the starter")
        }

        fn version_of(&self, _process_id: u32) -> Option<i32> {
            panic!("asked for a version")
        }

        fn runs_one_of(&self, _process_id: u32, _programs: &VendorPrograms<'_>) -> bool {
            panic!("asked for a program")
        }
    }

    /// Written out, so a name changed by mistake in the list above is seen: it
    /// would lose that browser's tabs, or let another program in. These are the
    /// browsers always allowed, whatever the build added.
    #[test]
    fn the_browsers_built_in_are_these_and_no_others() {
        let built_in = SupportedBrowser::ALL.map(|browser| {
            let programs = browser.macos_programs();
            (browser.name(), programs.team, programs.identifiers)
        });
        let expected: [(&str, &str, &[&str]); 3] = [
            (
                "edge",
                "UBF8T346G9",
                &[
                    "com.microsoft.edgemac",
                    "com.microsoft.edgemac.Beta",
                    "com.microsoft.edgemac.Dev",
                    "com.microsoft.edgemac.Canary",
                ],
            ),
            (
                "chrome",
                "EQHXZ8M8AV",
                &[
                    "com.google.Chrome",
                    "com.google.Chrome.beta",
                    "com.google.Chrome.dev",
                    "com.google.Chrome.canary",
                ],
            ),
            (
                "firefox",
                "43AQ936H96",
                &[
                    "org.mozilla.firefox",
                    "org.mozilla.firefoxdeveloperedition",
                    "org.mozilla.nightly",
                ],
            ),
        ];
        assert_eq!(built_in, expected);
    }

    #[test]
    fn every_channel_of_a_browser_the_host_is_registered_with_is_accepted() {
        for browser in SupportedBrowser::ALL {
            let programs = browser.macos_programs();
            for identifier in programs.identifiers {
                assert_eq!(
                    check_browser(
                        browser.family(),
                        SIGNED,
                        &Parent::running(programs.team, identifier)
                    ),
                    Ok(StartedBy::CheckedBrowser(PARENT)),
                    "{identifier}"
                );
            }
        }
    }

    #[test]
    fn a_browser_of_the_other_family_than_the_arguments_give_is_refused() {
        let firefox = Parent::running("43AQ936H96", "org.mozilla.firefox");
        assert_eq!(
            check_browser(BrowserFamily::Chromium, SIGNED, &firefox),
            Err(BrowserRefusal::NotABrowser)
        );
        let chrome = Parent::running("EQHXZ8M8AV", "com.google.Chrome");
        assert_eq!(
            check_browser(BrowserFamily::Firefox, SIGNED, &chrome),
            Err(BrowserRefusal::NotABrowser)
        );
    }

    #[test]
    fn a_browser_is_accepted_as_added_and_in_no_other_way() {
        let added = "chromium KL8N8XSYF4 com.brave.Browser\nfirefox ABCDE12345 org.example.fork";
        let check = |family, team, identifier, added| {
            super::check_browser_with(family, SIGNED, &Parent::running(team, identifier), added)
        };
        let accepted = Ok(StartedBy::CheckedBrowser(PARENT));
        let refused = Err(BrowserRefusal::NotABrowser);
        let fork = ("ABCDE12345", "org.example.fork");
        for (family, team, identifier, list, expected) in [
            (BrowserFamily::Firefox, fork.0, fork.1, added, accepted),
            (BrowserFamily::Firefox, fork.0, fork.1, "", refused),
            (BrowserFamily::Chromium, fork.0, fork.1, added, refused),
            (BrowserFamily::Firefox, "ZZZZZ12345", fork.1, added, refused),
            (
                BrowserFamily::Firefox,
                fork.0,
                "org.example",
                added,
                refused,
            ),
        ] {
            assert_eq!(
                check(family, team, identifier, list),
                expected,
                "{family:?} {team} {identifier}"
            );
        }
        // The browsers built in stay.
        let firefox = ("43AQ936H96", "org.mozilla.firefox");
        assert_eq!(
            check(BrowserFamily::Firefox, firefox.0, firefox.1, added),
            accepted
        );
    }

    #[test]
    fn the_browsers_sealed_into_the_host_are_the_ones_it_asks_about() {
        let sealed = Parent::running("ABCDE12345", "org.example.sealed");
        assert_eq!(
            super::check_browser(BrowserFamily::Firefox, SIGNED, &sealed),
            Ok(StartedBy::CheckedBrowser(PARENT))
        );
    }

    #[test]
    fn a_shell_or_another_program_of_a_vendors_is_refused() {
        for (team, identifier) in [("", "com.apple.zsh"), ("UBF8T346G9", "pwsh")] {
            assert_eq!(
                check_browser(
                    BrowserFamily::Chromium,
                    SIGNED,
                    &Parent::running(team, identifier)
                ),
                Err(BrowserRefusal::NotABrowser)
            );
        }
    }

    #[test]
    fn a_parent_gone_or_changed_is_refused_as_that() {
        let mut parent = Parent::running("43AQ936H96", "org.mozilla.firefox");
        parent.version = 701;
        assert_eq!(
            check_browser(BrowserFamily::Firefox, SIGNED, &parent),
            Err(BrowserRefusal::Changed)
        );
        parent.process_id = 1;
        assert_eq!(
            check_browser(BrowserFamily::Firefox, SIGNED, &parent),
            Err(BrowserRefusal::Gone)
        );
    }

    #[test]
    fn a_host_without_a_certificate_asks_nothing() {
        assert_eq!(
            check_browser(
                BrowserFamily::Firefox,
                Ok(OwnSignature::WithoutCertificate),
                &NoOneAsks
            ),
            Ok(StartedBy::Unchecked)
        );
    }

    #[test]
    fn a_host_that_cannot_read_its_own_signature_does_not_take_it_for_none() {
        assert_eq!(
            check_browser(
                BrowserFamily::Firefox,
                Err(OwnSignatureUnreadable),
                &NoOneAsks
            ),
            Err(BrowserRefusal::OwnSignatureUnreadable)
        );
    }
}
