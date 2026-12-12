//! Version negotiation (section 11). Peers with the same major version talk at
//! the lower of their two minor versions; different majors cannot talk.

use crate::generated::ProtocolVersion;

/// Two peers whose major versions differ.
#[derive(Debug, Clone)]
pub struct VersionMismatch {
    pub ours: ProtocolVersion,
    pub theirs: ProtocolVersion,
}

/// The version two peers use, or the mismatch that stops them.
///
/// # Errors
///
/// When the major versions differ.
pub fn negotiate(
    ours: &ProtocolVersion,
    theirs: &ProtocolVersion,
) -> Result<ProtocolVersion, VersionMismatch> {
    if ours.major != theirs.major {
        return Err(VersionMismatch {
            ours: ours.clone(),
            theirs: theirs.clone(),
        });
    }
    Ok(ProtocolVersion {
        major: ours.major,
        minor: ours.minor.min(theirs.minor),
    })
}

#[cfg(test)]
mod tests {
    use super::negotiate;
    use crate::bounded::BoundedInteger;
    use crate::generated::ProtocolVersion;

    fn version(major: i64, minor: i64) -> ProtocolVersion {
        let part = |number| BoundedInteger::new(number).expect("a small version number");
        ProtocolVersion {
            major: part(major),
            minor: part(minor),
        }
    }

    fn parts(negotiated: &ProtocolVersion) -> (i64, i64) {
        (negotiated.major.get(), negotiated.minor.get())
    }

    #[test]
    fn equal_versions_are_used_as_they_are() {
        let negotiated = negotiate(&version(1, 3), &version(1, 3)).expect("compatible");
        assert_eq!(parts(&negotiated), (1, 3));
    }

    #[test]
    fn a_peer_a_minor_version_ahead_talks_at_the_lower_minor() {
        let negotiated = negotiate(&version(1, 3), &version(1, 5)).expect("compatible");
        assert_eq!(parts(&negotiated), (1, 3));
        let negotiated = negotiate(&version(1, 5), &version(1, 3)).expect("compatible");
        assert_eq!(parts(&negotiated), (1, 3));
    }

    #[test]
    fn different_major_versions_are_refused() {
        let mismatch = negotiate(&version(1, 3), &version(2, 0)).expect_err("incompatible");
        assert_eq!(parts(&mismatch.ours), (1, 3));
        assert_eq!(parts(&mismatch.theirs), (2, 0));
    }

    #[test]
    fn this_build_negotiates_with_itself() {
        let ours = crate::generated::PROTOCOL_VERSION;
        assert_eq!(
            parts(&negotiate(&ours, &ours).expect("compatible")),
            parts(&ours)
        );
    }
}
