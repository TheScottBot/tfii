//! Fixtures shared by the contract suite, the doubles and the daemon's own
//! tests, so no test file builds its own Things or hellos (datum 0.7). Every
//! value is invented: no real title, path or application (datum 0.17 item
//! 17).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use tfii_client::ProviderHello;
use tfii_protocol::generated::{
    Application, BundleIdentifier, Continuity, DisplayName, Focusability, InstanceLabel, Kind,
    KindDeclaration, LocalId, ProvidedThing, ProviderId, ThingDetails, Title,
};

/// The one kind fixture providers offer.
pub const FIXTURE_KIND: &str = "double.thing";

/// A kind no fixture hello declares.
pub const UNDECLARED_KIND: &str = "double.undeclared";

/// Builds a generated string value from fixture text, which always fits.
fn fixture_value<Value: TryFrom<String>>(text: &str) -> Value {
    Value::try_from(text.to_owned())
        .unwrap_or_else(|_| panic!("fixture text {text} is within the schema's bound"))
}

#[must_use]
pub fn provider_id(text: &str) -> ProviderId {
    fixture_value(text)
}

#[must_use]
pub fn local_id(text: &str) -> LocalId {
    fixture_value(text)
}

/// The fixture kind, declared with session continuity.
#[must_use]
pub fn kind_declaration() -> KindDeclaration {
    KindDeclaration {
        continuity: Continuity::Session,
        display_name: Some(fixture_value("Double thing")),
        kind: fixture_value(FIXTURE_KIND),
    }
}

/// A provider's hello declaring the fixture kind.
#[must_use]
pub fn provider_hello(provider: &str, instance_label: &str) -> ProviderHello {
    ProviderHello {
        provider_id: provider_id(provider),
        display_name: fixture_value::<DisplayName>(&format!("{provider} display")),
        instance_label: fixture_value::<InstanceLabel>(instance_label),
        kinds: vec![kind_declaration()],
        can_focus: true,
    }
}

/// A focusable Thing of the fixture kind.
#[must_use]
pub fn provided_thing(local: &str, title: &str) -> ProvidedThing {
    provided_thing_of_kind(local, title, FIXTURE_KIND)
}

/// A focusable Thing of any kind, for Things a hello did not declare.
#[must_use]
pub fn provided_thing_of_kind(local: &str, title: &str, kind: &str) -> ProvidedThing {
    ProvidedThing {
        details: ThingDetails {
            anchors: None,
            application: Application {
                bundle_identifier: fixture_value::<BundleIdentifier>("org.example.double"),
                display_name: fixture_value::<DisplayName>("Double"),
            },
            focusable: Focusability::Focusable,
            icon: None,
            kind: fixture_value::<Kind>(kind),
            metadata: None,
            position: None,
            title: fixture_value::<Title>(title),
        },
        local_id: local_id(local),
        parent_local_id: None,
    }
}

/// A directory of its own under a short temporary directory, removed
/// when dropped. Names are short, because a socket path inside one must stay
/// within `MAXIMUM_SOCKET_PATH_BYTES`.
pub struct ScratchDirectory {
    path: PathBuf,
}

impl ScratchDirectory {
    /// # Panics
    ///
    /// When the directory cannot be made, which no test can recover from.
    #[must_use]
    pub fn new() -> Self {
        static NEXT_NUMBER: AtomicU64 = AtomicU64::new(0);
        let number = NEXT_NUMBER.fetch_add(1, Ordering::Relaxed);
        let path = scratch_root().join(format!("tfii{}-{number}", std::process::id()));
        // A directory left by an earlier run with the same process id is
        // stale; it is this fixture's own, so it is replaced.
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path)
            .unwrap_or_else(|error| panic!("cannot make {}: {error}", path.display()));
        Self { path }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Where scratch directories go. A socket path on macOS may be at most 103
/// bytes, and the per user temporary directory, or a sandbox's, can take
/// most of that before the daemon's own directories are added, so the short
/// `/tmp` is used where it exists.
fn scratch_root() -> PathBuf {
    let short_root = Path::new("/tmp");
    if cfg!(unix) && short_root.is_dir() {
        short_root.to_path_buf()
    } else {
        std::env::temp_dir()
    }
}

impl Default for ScratchDirectory {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ScratchDirectory {
    fn drop(&mut self) {
        // Removal is best effort: a test's result does not depend on it.
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Listens at `socket_path` as the daemon does: under another name, then
/// renamed.
///
/// # Panics
///
/// When the socket cannot be bound there.
#[cfg(unix)]
#[must_use]
pub fn listen_at(socket_path: &Path) -> std::os::unix::net::UnixListener {
    let new_path = socket_path.with_extension("new");
    let listener = std::os::unix::net::UnixListener::bind(&new_path).expect("binds");
    std::fs::rename(&new_path, socket_path).expect("renamed");
    listener
}
