//! The title a window is published under. A browser titles its window after
//! the page in front, and nothing on the window tells a private one, or a
//! page of a host excluded in the configuration, from any other. The browser
//! bridge knows both, so it alone supplies page titles, and a window provider
//! names a browser's window for its application (section 9, revision 41).

use tfii_protocol::generated::{BundleIdentifier, DisplayName, Title};

/// A window's title as published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedTitle {
    shown: Title,
    is_own: bool,
}

impl PublishedTitle {
    /// The window's own title, or for an application in `browsers`, its name
    /// and the word window, as the browser bridge names a window whose page
    /// it withholds. Identifiers are compared without regard to ASCII case.
    /// `None` when the title is past its bound.
    #[must_use]
    pub fn of_window(
        own_title: &str,
        application: &BundleIdentifier,
        display_name: &DisplayName,
        browsers: &[&str],
    ) -> Option<Self> {
        let is_own = !browsers
            .iter()
            .any(|browser| browser.eq_ignore_ascii_case(application.as_str()));
        let shown = if is_own {
            Title::try_from(own_title)
        } else {
            Title::try_from(format!("{} window", display_name.as_str()))
        };
        shown.ok().map(|shown| Self { shown, is_own })
    }

    /// The name of an application whose windows cannot be read, standing for
    /// all of them. `None` when it is past a title's bound.
    #[must_use]
    pub fn of_application(display_name: &DisplayName) -> Option<Self> {
        let shown = Title::try_from(display_name.as_str()).ok()?;
        Some(Self {
            shown,
            is_own: false,
        })
    }

    /// The title shown and searched.
    #[must_use]
    pub const fn shown(&self) -> &Title {
        &self.shown
    }

    /// The title as an anchor other providers' Things are matched by: none
    /// when the window's own is withheld.
    #[must_use]
    pub fn anchor(&self) -> Option<Title> {
        self.is_own.then(|| self.shown.clone())
    }
}
