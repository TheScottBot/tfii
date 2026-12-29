//! The Windows transport's rules that need no Win32 call (TRANSPORT.md,
//! sections 1 and 2, Windows; WD15, accepted by the author on 15 December
//! 2026, specification revision 28): the security identifier and its string
//! form, the pipe's name and security descriptor, what each Win32 error
//! means, and the client's check of the server's user. They are kept here,
//! apart from the Win32 calls, so every decision is tested on any platform;
//! the Win32 layer only reads values and hands them to these functions.

/// The namespace every local pipe name lives in.
pub const PIPE_NAMESPACE: &str = r"\\.\pipe\";

/// What the daemon's pipe name starts with inside [`PIPE_NAMESPACE`].
pub const PIPE_NAME_PREFIX: &str = "tfii-";

/// The longest pipe name, in UTF-16 units: `CreateNamedPipeW` documents the
/// whole name, namespace included, as at most 256 characters.
pub const MAXIMUM_PIPE_NAME_UNITS: usize = 256;

/// The Win32 errors the transport tells apart, as `std::io::Error` carries
/// them in `raw_os_error`. The Win32 layer checks each against `windows-sys`
/// when it compiles.
pub const ERROR_FILE_NOT_FOUND: i32 = 2;
pub const ERROR_ACCESS_DENIED: i32 = 5;
pub const ERROR_BROKEN_PIPE: i32 = 109;
pub const ERROR_PIPE_BUSY: i32 = 231;
pub const ERROR_NO_DATA: i32 = 232;
pub const ERROR_PIPE_NOT_CONNECTED: i32 = 233;

/// A security identifier in its binary form: a revision of 1, a count of
/// at most 15 sub authorities, a six byte identifier authority, big endian,
/// and the sub authorities, each four bytes, little endian as Windows holds
/// them. Kept whole in a fixed array, so a user is a plain value that can be
/// copied and compared.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct SecurityIdentifier {
    bytes: [u8; SecurityIdentifier::MAXIMUM_BYTES],
    length: u8,
}

/// Why bytes are not a security identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecurityIdentifierInvalid {
    /// Shorter than the eight byte header, or than its sub authorities.
    Truncated,
    /// Longer than the header and its sub authorities say.
    TrailingBytes,
    /// A revision other than 1.
    UnknownRevision(u8),
    /// More than 15 sub authorities.
    TooManySubAuthorities(u8),
}

impl std::fmt::Display for SecurityIdentifierInvalid {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated => write!(formatter, "the security identifier is truncated"),
            Self::TrailingBytes => {
                write!(formatter, "the security identifier has trailing bytes")
            }
            Self::UnknownRevision(revision) => {
                write!(
                    formatter,
                    "security identifier revision {revision} is unknown"
                )
            }
            Self::TooManySubAuthorities(count) => write!(
                formatter,
                "a security identifier has at most 15 sub authorities, not {count}"
            ),
        }
    }
}

impl std::error::Error for SecurityIdentifierInvalid {}

impl SecurityIdentifier {
    /// `SECURITY_MAX_SID_SIZE`: the header and 15 sub authorities.
    pub const MAXIMUM_BYTES: usize = 68;
    const HEADER_BYTES: usize = 8;
    const MAXIMUM_SUB_AUTHORITIES: u8 = 15;
    const REVISION: u8 = 1;

    /// The identifier these bytes hold, exactly as long as they say.
    ///
    /// # Errors
    ///
    /// As [`SecurityIdentifierInvalid`].
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, SecurityIdentifierInvalid> {
        let [revision, count, ..] = *bytes else {
            return Err(SecurityIdentifierInvalid::Truncated);
        };
        if revision != Self::REVISION {
            return Err(SecurityIdentifierInvalid::UnknownRevision(revision));
        }
        if count > Self::MAXIMUM_SUB_AUTHORITIES {
            return Err(SecurityIdentifierInvalid::TooManySubAuthorities(count));
        }
        let expected = Self::HEADER_BYTES + 4 * usize::from(count);
        match bytes.len().cmp(&expected) {
            std::cmp::Ordering::Less => Err(SecurityIdentifierInvalid::Truncated),
            std::cmp::Ordering::Greater => Err(SecurityIdentifierInvalid::TrailingBytes),
            std::cmp::Ordering::Equal => {
                let mut held = [0; Self::MAXIMUM_BYTES];
                held[..expected].copy_from_slice(bytes);
                Ok(Self {
                    bytes: held,
                    // At most 68, checked above.
                    length: u8::try_from(expected).unwrap_or(u8::MAX),
                })
            }
        }
    }

    /// The binary form, as Windows holds it.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..usize::from(self.length)]
    }

    fn identifier_authority(&self) -> [u8; 6] {
        let mut authority = [0; 6];
        authority.copy_from_slice(&self.bytes[2..Self::HEADER_BYTES]);
        authority
    }

    fn sub_authorities(&self) -> impl Iterator<Item = u32> + '_ {
        self.as_bytes()[Self::HEADER_BYTES..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|chunk| u32::from_le_bytes(*chunk))
    }
}

/// The string form `ConvertSidToStringSidW` gives: `S-1-`, the identifier
/// authority in decimal when its two high bytes are zero and otherwise as
/// `0x` and twelve hexadecimal digits, then each sub authority in decimal.
/// Windows' own conversion is compared with this one on Windows.
impl std::fmt::Display for SecurityIdentifier {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "S-{}-", self.bytes[0])?;
        let authority = self.identifier_authority();
        if authority[0] == 0 && authority[1] == 0 {
            let low = u32::from_be_bytes([authority[2], authority[3], authority[4], authority[5]]);
            write!(formatter, "{low}")?;
        } else {
            write!(formatter, "0x")?;
            for byte in authority {
                write!(formatter, "{byte:02X}")?;
            }
        }
        for sub_authority in self.sub_authorities() {
            write!(formatter, "-{sub_authority}")?;
        }
        Ok(())
    }
}

impl std::fmt::Debug for SecurityIdentifier {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "SecurityIdentifier({self})")
    }
}

/// The daemon's pipe name for this user in this session:
/// `\\.\pipe\tfii-<user SID>-<session id>`, the session id in decimal. Every
/// process of the user in the session forms the same name, so no environment
/// variable is needed; two sessions of one user never meet.
#[must_use]
pub fn pipe_name_for(user: &SecurityIdentifier, session_id: u32) -> String {
    format!("{PIPE_NAMESPACE}{PIPE_NAME_PREFIX}{user}-{session_id}")
}

/// The pipe's security descriptor in the security descriptor definition
/// language: owned by the user, protected, so nothing is inherited, with one
/// entry granting the user full access
/// (`O:<user SID>D:P(A;;GA;;;<user SID>)`). The owner is named since Windows
/// may otherwise make it the Administrators group, for an administrator, and
/// clients check it.
#[must_use]
pub fn security_descriptor_for(user: &SecurityIdentifier) -> String {
    format!("O:{user}D:P(A;;GA;;;{user})")
}

/// Why a pipe name is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipeNameInvalid {
    /// Not in the local pipe namespace, `\\.\pipe\`.
    NotLocal,
    /// Nothing after the namespace.
    Empty,
    /// A backslash after the namespace, which a pipe name may not hold.
    HoldsBackslash,
    /// A zero character, which would end the name early.
    HoldsNul,
    /// Longer than [`MAXIMUM_PIPE_NAME_UNITS`] UTF-16 units.
    TooLong { units: usize },
}

impl std::fmt::Display for PipeNameInvalid {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotLocal => write!(formatter, "the pipe name is not in \\\\.\\pipe\\"),
            Self::Empty => write!(formatter, "the pipe name is empty"),
            Self::HoldsBackslash => write!(formatter, "the pipe name holds a backslash"),
            Self::HoldsNul => write!(formatter, "the pipe name holds a zero character"),
            Self::TooLong { units } => write!(
                formatter,
                "the pipe name is {units} characters, over the limit of {MAXIMUM_PIPE_NAME_UNITS}"
            ),
        }
    }
}

impl std::error::Error for PipeNameInvalid {}

/// Checks a pipe name is a local one Windows can create: refused here, by
/// name, rather than later with an operating system error.
///
/// # Errors
///
/// As [`PipeNameInvalid`].
pub fn check_pipe_name(name: &str) -> Result<(), PipeNameInvalid> {
    let Some(rest) = name.strip_prefix(PIPE_NAMESPACE) else {
        return Err(PipeNameInvalid::NotLocal);
    };
    if rest.is_empty() {
        return Err(PipeNameInvalid::Empty);
    }
    if rest.contains('\\') {
        return Err(PipeNameInvalid::HoldsBackslash);
    }
    if rest.contains('\0') {
        return Err(PipeNameInvalid::HoldsNul);
    }
    let units = name.encode_utf16().count();
    if units > MAXIMUM_PIPE_NAME_UNITS {
        return Err(PipeNameInvalid::TooLong { units });
    }
    Ok(())
}

/// What a failed open of the pipe means to a client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenFailure {
    /// No pipe of that name: the daemon has not created it yet, or has
    /// ended, and Windows removed the name with its last instance.
    Missing,
    /// Every instance is connected to another client for the moment.
    Busy,
    /// Anything else, which waiting will not mend.
    Other,
}

/// Classifies a failed open. A missing name and a busy pipe are what a
/// missing socket and a refused connect are on macOS: the daemon is not
/// listening for this client yet, so a provider waits and tries again with
/// backoff, and nothing else is retried (TRANSPORT.md, sections 1 and 3).
#[must_use]
pub fn open_failure(error: &std::io::Error) -> OpenFailure {
    match error.raw_os_error() {
        Some(ERROR_FILE_NOT_FOUND) => OpenFailure::Missing,
        Some(ERROR_PIPE_BUSY) => OpenFailure::Busy,
        None if error.kind() == std::io::ErrorKind::NotFound => OpenFailure::Missing,
        Some(_) | None => OpenFailure::Other,
    }
}

/// Whether creating the first instance failed because the name is already
/// held: `ERROR_ACCESS_DENIED`, which experiment 11 saw for a held name,
/// rather than `ERROR_PIPE_BUSY` or `ERROR_ALREADY_EXISTS`.
#[must_use]
pub fn first_instance_name_held(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_ACCESS_DENIED)
}

/// Whether a failed read of a connected pipe's other end means that end has
/// already gone, rather than that it could not be read.
#[must_use]
pub fn other_end_gone(error: &std::io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(ERROR_BROKEN_PIPE | ERROR_NO_DATA | ERROR_PIPE_NOT_CONNECTED)
    )
}

/// The client found the pipe, or on macOS the socket, held by a process that
/// is not its own user's, or one whose user could not be read. The pipe namespace is machine wide
/// and the name predictable, so another user may have created the name first
/// to read what the client sends. The connection is closed before anything
/// is written, and never retried as if the daemon were missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerUserMismatch {
    /// The pipe's owner, or the server process's user, is another user.
    AnotherUser,
    /// One of them, or the client's own user, could not be read,
    /// so the server cannot be shown to be the user's.
    Unreadable,
}

impl std::fmt::Display for ServerUserMismatch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AnotherUser => write!(
                formatter,
                "another user's process answers in the daemon's place, which may be keeping tfii out"
            ),
            Self::Unreadable => write!(
                formatter,
                "the user answering in the daemon's place could not be read; it may be another's"
            ),
        }
    }
}

impl std::error::Error for ServerUserMismatch {}

/// The client's check of the server's user (TRANSPORT.md, section 1,
/// Windows, step 3): the user read, the pipe's owner or the server process's
/// token user, must be the client's own, and both must have been read.
///
/// # Errors
///
/// As [`ServerUserMismatch`].
pub fn check_server_user<User: PartialEq, ReadError>(
    own_user: Result<User, ReadError>,
    server_user: Result<User, ReadError>,
) -> Result<(), ServerUserMismatch> {
    match (own_user, server_user) {
        (Ok(own), Ok(server)) if own == server => Ok(()),
        (Ok(_), Ok(_)) => Err(ServerUserMismatch::AnotherUser),
        _ => Err(ServerUserMismatch::Unreadable),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        MAXIMUM_PIPE_NAME_UNITS, OpenFailure, PipeNameInvalid, SecurityIdentifier,
        SecurityIdentifierInvalid, ServerUserMismatch, check_pipe_name, check_server_user,
        first_instance_name_held, open_failure, other_end_gone, pipe_name_for,
        security_descriptor_for,
    };

    /// A security identifier from its parts, written out independently of
    /// the parser: revision, count, authority big endian, sub authorities
    /// little endian.
    fn identifier(authority: [u8; 6], sub_authorities: &[u32]) -> SecurityIdentifier {
        let mut bytes = vec![1, u8::try_from(sub_authorities.len()).expect("few")];
        bytes.extend_from_slice(&authority);
        for sub_authority in sub_authorities {
            bytes.extend_from_slice(&sub_authority.to_le_bytes());
        }
        SecurityIdentifier::from_bytes(&bytes).expect("well formed")
    }

    const NT_AUTHORITY: [u8; 6] = [0, 0, 0, 0, 0, 5];

    fn a_user() -> SecurityIdentifier {
        identifier(
            NT_AUTHORITY,
            &[21, 1_004_336_348, 1_177_238_915, 682_003_330, 1001],
        )
    }

    #[test]
    fn a_users_identifier_reads_as_windows_writes_it() {
        assert_eq!(
            a_user().to_string(),
            "S-1-5-21-1004336348-1177238915-682003330-1001"
        );
        assert_eq!(identifier(NT_AUTHORITY, &[18]).to_string(), "S-1-5-18");
        assert_eq!(identifier([0; 6], &[]).to_string(), "S-1-0");
        assert_eq!(
            identifier([0, 0, 0, 0, 0, 12], &[1, u32::MAX]).to_string(),
            "S-1-12-1-4294967295"
        );
    }

    #[test]
    fn an_authority_with_its_high_bytes_set_is_written_in_hexadecimal() {
        assert_eq!(
            identifier([0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC], &[1]).to_string(),
            "S-1-0x123456789ABC-1"
        );
        assert_eq!(
            identifier([0, 1, 0, 0, 0, 0], &[]).to_string(),
            "S-1-0x000100000000"
        );
        // Only the two high bytes decide: the low four may fill a u32.
        assert_eq!(
            identifier([0, 0, 0xFF, 0xFF, 0xFF, 0xFF], &[]).to_string(),
            "S-1-4294967295"
        );
    }

    #[test]
    fn the_binary_form_is_kept_exactly() {
        let user = a_user();
        assert_eq!(user.as_bytes().len(), 8 + 4 * 5);
        assert_eq!(SecurityIdentifier::from_bytes(user.as_bytes()), Ok(user));
        let fullest = identifier(NT_AUTHORITY, &[7; 15]);
        assert_eq!(fullest.as_bytes().len(), SecurityIdentifier::MAXIMUM_BYTES);
    }

    #[test]
    fn malformed_bytes_are_refused_by_name() {
        assert_eq!(
            SecurityIdentifier::from_bytes(&[]),
            Err(SecurityIdentifierInvalid::Truncated)
        );
        assert_eq!(
            SecurityIdentifier::from_bytes(&[2, 0, 0, 0, 0, 0, 0, 5]),
            Err(SecurityIdentifierInvalid::UnknownRevision(2))
        );
        assert_eq!(
            SecurityIdentifier::from_bytes(&[1, 16, 0, 0, 0, 0, 0, 5]),
            Err(SecurityIdentifierInvalid::TooManySubAuthorities(16))
        );
        assert_eq!(
            SecurityIdentifier::from_bytes(&[1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0]),
            Err(SecurityIdentifierInvalid::Truncated)
        );
        assert_eq!(
            SecurityIdentifier::from_bytes(&[1, 0, 0, 0, 0, 0, 0, 5, 0]),
            Err(SecurityIdentifierInvalid::TrailingBytes)
        );
    }

    #[test]
    fn two_users_differ_and_one_user_equals_itself() {
        let other = identifier(
            NT_AUTHORITY,
            &[21, 1_004_336_348, 1_177_238_915, 682_003_330, 1002],
        );
        assert_ne!(a_user(), other);
        assert_eq!(a_user(), a_user());
    }

    #[test]
    fn the_pipe_name_is_the_users_identifier_and_the_session_in_decimal() {
        assert_eq!(
            pipe_name_for(&a_user(), 1),
            r"\\.\pipe\tfii-S-1-5-21-1004336348-1177238915-682003330-1001-1"
        );
        assert_eq!(
            pipe_name_for(&a_user(), u32::MAX),
            r"\\.\pipe\tfii-S-1-5-21-1004336348-1177238915-682003330-1001-4294967295"
        );
        assert_ne!(pipe_name_for(&a_user(), 1), pipe_name_for(&a_user(), 2));
    }

    #[test]
    fn every_users_pipe_name_is_one_windows_can_create() {
        let longest = identifier([0xFF; 6], &[u32::MAX; 15]);
        let name = pipe_name_for(&longest, u32::MAX);
        assert!(name.len() <= MAXIMUM_PIPE_NAME_UNITS, "{}", name.len());
        assert_eq!(check_pipe_name(&name), Ok(()));
        assert_eq!(check_pipe_name(&pipe_name_for(&a_user(), 0)), Ok(()));
    }

    #[test]
    fn the_security_descriptor_is_owned_by_the_user_and_admits_only_them() {
        assert_eq!(
            security_descriptor_for(&a_user()),
            "O:S-1-5-21-1004336348-1177238915-682003330-1001\
             D:P(A;;GA;;;S-1-5-21-1004336348-1177238915-682003330-1001)"
        );
    }

    #[test]
    fn a_pipe_name_outside_the_local_namespace_or_malformed_is_refused() {
        assert_eq!(
            check_pipe_name(r"\\server\pipe\tfii"),
            Err(PipeNameInvalid::NotLocal)
        );
        assert_eq!(check_pipe_name("tfii"), Err(PipeNameInvalid::NotLocal));
        assert_eq!(check_pipe_name(r"\\.\pipe\"), Err(PipeNameInvalid::Empty));
        assert_eq!(
            check_pipe_name(r"\\.\pipe\tfii\x"),
            Err(PipeNameInvalid::HoldsBackslash)
        );
        assert_eq!(
            check_pipe_name("\\\\.\\pipe\\tfii\0x"),
            Err(PipeNameInvalid::HoldsNul)
        );
    }

    #[test]
    fn a_pipe_name_at_the_limit_is_accepted_and_one_unit_more_is_refused() {
        let at_limit = format!(r"\\.\pipe\{}", "n".repeat(MAXIMUM_PIPE_NAME_UNITS - 9));
        assert_eq!(at_limit.encode_utf16().count(), MAXIMUM_PIPE_NAME_UNITS);
        assert_eq!(check_pipe_name(&at_limit), Ok(()));
        assert_eq!(
            check_pipe_name(&format!("{at_limit}n")),
            Err(PipeNameInvalid::TooLong {
                units: MAXIMUM_PIPE_NAME_UNITS + 1
            })
        );
        // Counted in UTF-16 units, as Windows counts, not in bytes.
        let wide = format!(r"\\.\pipe\{}", "é".repeat(MAXIMUM_PIPE_NAME_UNITS - 9));
        assert_eq!(check_pipe_name(&wide), Ok(()));
        // A character outside the basic plane is two UTF-16 units, so half
        // as many fill the name, and one more is over.
        let astral_count = (MAXIMUM_PIPE_NAME_UNITS - 9) / 2;
        let astral = format!(r"\\.\pipe\{}", "𝄞".repeat(astral_count));
        assert_eq!(check_pipe_name(&astral), Ok(()));
        assert_eq!(
            check_pipe_name(&format!("{astral}𝄞")),
            Err(PipeNameInvalid::TooLong {
                units: 9 + 2 * (astral_count + 1)
            })
        );
    }

    #[test]
    fn a_missing_or_busy_pipe_waits_and_nothing_else_does() {
        let raw = std::io::Error::from_raw_os_error;
        assert_eq!(open_failure(&raw(2)), OpenFailure::Missing);
        assert_eq!(open_failure(&raw(231)), OpenFailure::Busy);
        assert_eq!(open_failure(&raw(5)), OpenFailure::Other);
        assert_eq!(open_failure(&raw(1)), OpenFailure::Other);
        assert_eq!(
            open_failure(&std::io::ErrorKind::NotFound.into()),
            OpenFailure::Missing
        );
        assert_eq!(
            open_failure(&std::io::ErrorKind::PermissionDenied.into()),
            OpenFailure::Other
        );
    }

    #[test]
    fn only_access_denied_means_the_first_instances_name_is_held() {
        let raw = std::io::Error::from_raw_os_error;
        assert!(first_instance_name_held(&raw(5)));
        for other in [2, 183, 231] {
            assert!(!first_instance_name_held(&raw(other)), "{other}");
        }
        assert!(!first_instance_name_held(
            &std::io::ErrorKind::PermissionDenied.into()
        ));
    }

    #[test]
    fn a_broken_closing_or_disconnected_pipe_means_the_other_end_has_gone() {
        let raw = std::io::Error::from_raw_os_error;
        for gone in [109, 232, 233] {
            assert!(other_end_gone(&raw(gone)), "{gone}");
        }
        for not_gone in [5, 6, 87] {
            assert!(!other_end_gone(&raw(not_gone)), "{not_gone}");
        }
    }

    #[test]
    fn a_server_of_the_clients_own_user_passes_and_any_other_is_refused() {
        // Another user of the same domain differs only in the last sub
        // authority, the relative identifier.
        let same_domain = identifier(
            NT_AUTHORITY,
            &[21, 1_004_336_348, 1_177_238_915, 682_003_330, 1002],
        );
        assert_eq!(
            check_server_user::<_, ()>(Ok(a_user()), Ok(same_domain)),
            Err(ServerUserMismatch::AnotherUser)
        );
        // And one of another domain with the same relative identifier.
        let other_domain = identifier(
            NT_AUTHORITY,
            &[21, 1_004_336_348, 1_177_238_915, 682_003_331, 1001],
        );
        assert_eq!(
            check_server_user::<_, ()>(Ok(a_user()), Ok(other_domain)),
            Err(ServerUserMismatch::AnotherUser)
        );
        let other = identifier(NT_AUTHORITY, &[18]);
        assert_eq!(
            check_server_user::<_, ()>(Ok(a_user()), Ok(a_user())),
            Ok(())
        );
        assert_eq!(
            check_server_user::<_, ()>(Ok(a_user()), Ok(other)),
            Err(ServerUserMismatch::AnotherUser)
        );
        assert_eq!(
            check_server_user(Ok(a_user()), Err(())),
            Err(ServerUserMismatch::Unreadable)
        );
        assert_eq!(
            check_server_user(Err(()), Ok(a_user())),
            Err(ServerUserMismatch::Unreadable)
        );
        assert_eq!(
            check_server_user::<SecurityIdentifier, ()>(Err(()), Err(())),
            Err(ServerUserMismatch::Unreadable)
        );
    }
}
