//! Where the daemon listens (section 11). The address is formed here, once,
//! so the daemon that listens on it and every client that connects to it
//! read the same value (datum 0.7): on macOS the socket path under the
//! user's home directory, on Windows the per user, per session pipe name
//! (TRANSPORT.md, section 1; both accepted by the author).

#[cfg(unix)]
use std::path::{Path, PathBuf};

/// The socket's directory, under the user's home directory. It sits beside
/// the configuration folder section 15 names, in a directory of its own, so
/// the directory can be held at mode 0700 whatever the configuration folder's
/// mode is. The home directory is used rather than `TMPDIR`, because a
/// command line client started over a remote login, or by a browser for its
/// native host, is not certain to see the same `TMPDIR` as the daemon's
/// `LaunchAgent`, while every process of the user sees the same home.
pub const SOCKET_DIRECTORY_UNDER_HOME: &str = "Library/Application Support/tfii/socket";

/// The socket's file name inside [`SOCKET_DIRECTORY_UNDER_HOME`].
pub const SOCKET_FILE_NAME: &str = "tfiid.sock";

/// The longest socket path in bytes. macOS holds a Unix socket path in
/// `sun_path`, 104 bytes including its terminating zero, so a longer path
/// cannot be bound or connected to. It is refused here, by name, rather than
/// failing later with an operating system error that does not say why.
pub const MAXIMUM_SOCKET_PATH_BYTES: usize = 103;

/// The daemon's address on this machine: a socket path on macOS, a pipe
/// name on Windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonEndpoint {
    #[cfg(unix)]
    socket_path: PathBuf,
    #[cfg(windows)]
    pipe_name: String,
}

/// Why no endpoint could be formed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndpointError {
    /// `HOME` is unset or empty, so the per user directory cannot be found.
    HomeDirectoryUnknown,
    /// A relative path would name a different socket from each working
    /// directory.
    NotAbsolute,
    /// Longer than [`MAXIMUM_SOCKET_PATH_BYTES`].
    PathTooLong { bytes: usize },
    /// A path with no parent directory to hold at mode 0700.
    NoParentDirectory,
    /// On Windows, the user's security identifier or the session id could
    /// not be read from this process, so the pipe's name cannot be formed.
    UserUnknown,
    /// On Windows, a pipe name Windows could not create.
    PipeNameInvalid(crate::named_pipe::PipeNameInvalid),
}

impl std::fmt::Display for EndpointError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HomeDirectoryUnknown => write!(formatter, "HOME is not set"),
            Self::NotAbsolute => write!(formatter, "the socket path is not absolute"),
            Self::PathTooLong { bytes } => write!(
                formatter,
                "the socket path is {bytes} bytes, over the limit of {MAXIMUM_SOCKET_PATH_BYTES}"
            ),
            Self::NoParentDirectory => write!(formatter, "the socket path has no directory"),
            Self::UserUnknown => write!(
                formatter,
                "this process's user or session could not be read, so the pipe has no name"
            ),
            Self::PipeNameInvalid(invalid) => write!(formatter, "{invalid}"),
        }
    }
}

impl std::error::Error for EndpointError {}

impl EndpointError {
    /// The start failure category for a process that has no endpoint
    /// (TRANSPORT.md, section 1, start failures): `user_unknown` when this
    /// process's user or session could not be read, as only Windows needs
    /// them for the name, and `endpoint_unknown` otherwise.
    #[must_use]
    pub const fn category(&self) -> &'static str {
        match self {
            Self::UserUnknown => "user_unknown",
            Self::HomeDirectoryUnknown
            | Self::NotAbsolute
            | Self::PathTooLong { .. }
            | Self::NoParentDirectory
            | Self::PipeNameInvalid(_) => "endpoint_unknown",
        }
    }
}

#[cfg(unix)]
impl DaemonEndpoint {
    /// An endpoint at an explicit socket path, as tests and the daemon double
    /// use.
    ///
    /// # Errors
    ///
    /// When the path is relative, too long, or has no parent directory.
    pub fn at_socket_path(socket_path: PathBuf) -> Result<Self, EndpointError> {
        if !socket_path.is_absolute() {
            return Err(EndpointError::NotAbsolute);
        }
        let bytes = socket_path.as_os_str().len();
        if bytes > MAXIMUM_SOCKET_PATH_BYTES {
            return Err(EndpointError::PathTooLong { bytes });
        }
        if socket_path
            .parent()
            .is_none_or(|parent| parent.as_os_str().is_empty())
        {
            return Err(EndpointError::NoParentDirectory);
        }
        Ok(Self { socket_path })
    }

    /// The endpoint for a user with this home directory.
    ///
    /// # Errors
    ///
    /// As [`DaemonEndpoint::at_socket_path`].
    pub fn for_home_directory(home_directory: &Path) -> Result<Self, EndpointError> {
        Self::at_socket_path(
            home_directory
                .join(SOCKET_DIRECTORY_UNDER_HOME)
                .join(SOCKET_FILE_NAME),
        )
    }

    /// The endpoint for the user running this process, from `HOME`.
    ///
    /// # Errors
    ///
    /// When `HOME` is unset, or the resulting path is unusable.
    pub fn for_current_user() -> Result<Self, EndpointError> {
        let home = std::env::var_os("HOME")
            .filter(|home| !home.is_empty())
            .ok_or(EndpointError::HomeDirectoryUnknown)?;
        Self::for_home_directory(Path::new(&home))
    }

    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// The directory that holds the socket, kept at mode 0700.
    #[must_use]
    pub fn socket_directory(&self) -> &Path {
        // `at_socket_path` refused any path without a parent.
        self.socket_path.parent().unwrap_or(&self.socket_path)
    }
}

#[cfg(windows)]
impl DaemonEndpoint {
    /// An endpoint at an explicit pipe name, as tests use.
    ///
    /// # Errors
    ///
    /// When the name is not a local pipe name Windows can create.
    pub fn at_pipe_name(pipe_name: String) -> Result<Self, EndpointError> {
        crate::named_pipe::check_pipe_name(&pipe_name).map_err(EndpointError::PipeNameInvalid)?;
        Ok(Self { pipe_name })
    }

    /// The endpoint for the user running this process in its session:
    /// `\\.\pipe\tfii-<user SID>-<session id>`, read from this process's
    /// token and session, so every process of the user in the session forms
    /// the same name.
    ///
    /// # Errors
    ///
    /// When the user's security identifier or the session id cannot be read.
    pub fn for_current_user() -> Result<Self, EndpointError> {
        let user = crate::win32::current_process_user().map_err(|_| EndpointError::UserUnknown)?;
        let session_id =
            crate::win32::current_session_id().map_err(|_| EndpointError::UserUnknown)?;
        Self::at_pipe_name(crate::named_pipe::pipe_name_for(&user, session_id))
    }

    #[must_use]
    pub fn pipe_name(&self) -> &str {
        &self.pipe_name
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{DaemonEndpoint, EndpointError, MAXIMUM_SOCKET_PATH_BYTES};

    const ABSOLUTE_ROOT: &str = "/";

    /// This platform's separator, so a path built here has exactly the
    /// bytes counted.
    const SEPARATOR: char = std::path::MAIN_SEPARATOR;

    #[test]
    fn the_home_endpoint_is_the_socket_in_its_own_directory_under_application_support() {
        let home = PathBuf::from(format!("{ABSOLUTE_ROOT}Users{SEPARATOR}someone"));
        let endpoint = DaemonEndpoint::for_home_directory(&home).expect("short");
        let expected_directory = home
            .join("Library")
            .join("Application Support")
            .join("tfii")
            .join("socket");
        assert_eq!(
            endpoint.socket_path(),
            expected_directory.join("tfiid.sock")
        );
        assert_eq!(endpoint.socket_directory(), expected_directory);
    }

    #[test]
    fn a_path_at_the_limit_is_accepted_and_one_byte_more_is_refused() {
        // The root, a directory of `a`, a separator and the file `s`.
        let directory_bytes = MAXIMUM_SOCKET_PATH_BYTES - ABSOLUTE_ROOT.len() - 2;
        let at_limit = format!("{ABSOLUTE_ROOT}{}{SEPARATOR}s", "a".repeat(directory_bytes));
        assert_eq!(at_limit.len(), MAXIMUM_SOCKET_PATH_BYTES);
        assert!(DaemonEndpoint::at_socket_path(PathBuf::from(&at_limit)).is_ok());
        let over_limit = format!("{at_limit}x");
        assert_eq!(
            DaemonEndpoint::at_socket_path(PathBuf::from(over_limit)),
            Err(EndpointError::PathTooLong {
                bytes: MAXIMUM_SOCKET_PATH_BYTES + 1
            })
        );
    }

    #[test]
    fn a_relative_path_and_a_bare_root_are_refused() {
        assert_eq!(
            DaemonEndpoint::at_socket_path(PathBuf::from("tfiid.sock")),
            Err(EndpointError::NotAbsolute)
        );
        assert_eq!(
            DaemonEndpoint::at_socket_path(PathBuf::from(ABSOLUTE_ROOT)),
            Err(EndpointError::NoParentDirectory)
        );
    }

    #[test]
    fn a_long_home_directory_is_refused_by_name_not_by_the_operating_system() {
        let long_home = format!("{ABSOLUTE_ROOT}Users{SEPARATOR}{}", "h".repeat(80));
        assert!(matches!(
            DaemonEndpoint::for_home_directory(Path::new(&long_home)),
            Err(EndpointError::PathTooLong { .. })
        ));
    }
}

#[cfg(test)]
mod category_tests {
    use super::EndpointError;
    use crate::named_pipe::PipeNameInvalid;

    #[test]
    fn an_unreadable_user_or_session_is_user_unknown_and_the_rest_endpoint_unknown() {
        assert_eq!(EndpointError::UserUnknown.category(), "user_unknown");
        for unknown in [
            EndpointError::HomeDirectoryUnknown,
            EndpointError::NotAbsolute,
            EndpointError::PathTooLong { bytes: 104 },
            EndpointError::NoParentDirectory,
            EndpointError::PipeNameInvalid(PipeNameInvalid::NotLocal),
        ] {
            assert_eq!(unknown.category(), "endpoint_unknown", "{unknown:?}");
        }
    }
}
