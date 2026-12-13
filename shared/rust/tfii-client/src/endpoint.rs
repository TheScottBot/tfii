//! Where the daemon listens (section 11). The path is held here, once, so the
//! daemon that binds it and every client that connects to it read the same
//! value (datum 0.7). The value is open for the author (Appendix A, socket
//! directory and file path).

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

/// The daemon's address on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonEndpoint {
    socket_path: PathBuf,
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
    /// This platform's transport is not built yet (see
    /// [`crate::transport::TransportUnavailable`]).
    TransportUnavailable(crate::transport::TransportUnavailable),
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
            Self::TransportUnavailable(unavailable) => write!(formatter, "{unavailable}"),
        }
    }
}

impl std::error::Error for EndpointError {}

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
    /// When `HOME` is unset, the resulting path is unusable, or, on Windows,
    /// always, until the named pipe of WD15 is built.
    pub fn for_current_user() -> Result<Self, EndpointError> {
        if cfg!(windows) {
            return Err(EndpointError::TransportUnavailable(
                crate::transport::TransportUnavailable::WindowsNamedPipeAwaitsExperiment11,
            ));
        }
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

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{DaemonEndpoint, EndpointError, MAXIMUM_SOCKET_PATH_BYTES};

    /// The root an absolute path starts from on this platform: a path with
    /// no drive is not absolute on Windows, so `/` alone would be refused
    /// there as relative.
    #[cfg(unix)]
    const ABSOLUTE_ROOT: &str = "/";
    #[cfg(windows)]
    const ABSOLUTE_ROOT: &str = "C:\\";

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
