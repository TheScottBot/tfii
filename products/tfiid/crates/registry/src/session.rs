//! Provider sessions: their epochs and the hello facts the registry keeps
//! (section 5, provider contract; section 4, identity).

use tfii_protocol::generated::{
    Epoch, HelloParams, InstanceLabel, KindDeclaration, ProviderId, SessionGrant,
};

/// A provider session's epoch: unique among every session the registry has
/// accepted since it started, across all provider ids, and never reused. The
/// protocol's `Epoch` begins at 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionEpoch(i64);

impl SessionEpoch {
    /// The epoch, or `None` when the value lies outside the protocol's `Epoch`
    /// bounds.
    #[must_use]
    pub fn new(value: i64) -> Option<Self> {
        Epoch::new(value).map(|_| Self(value))
    }

    #[must_use]
    pub const fn get(self) -> i64 {
        self.0
    }

    /// The welcome's grant for this epoch.
    #[must_use]
    pub fn grant(self) -> SessionGrant {
        // Every epoch is made by `new`, which has already checked this value
        // against the same bound, so the constant constructor cannot panic.
        SessionGrant::Provider(Epoch::new_const(self.0))
    }
}

/// The facts of a provider's hello that the registry keeps. Built only from a
/// decoded provider hello, so every value already carries the codec's bounds.
#[derive(Debug, Clone)]
pub struct ProviderSessionHello {
    pub(crate) provider_id: ProviderId,
    pub(crate) instance_label: InstanceLabel,
    pub(crate) kinds: Vec<KindDeclaration>,
}

impl ProviderSessionHello {
    #[must_use]
    pub fn provider_id(&self) -> &ProviderId {
        &self.provider_id
    }
}

/// A consumer's hello was offered where a provider's was needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAProviderHello;

impl TryFrom<HelloParams> for ProviderSessionHello {
    type Error = NotAProviderHello;

    fn try_from(hello: HelloParams) -> Result<Self, Self::Error> {
        match hello {
            HelloParams::Provider {
                provider_id,
                instance_label,
                kinds,
                ..
            } => Ok(Self {
                provider_id,
                instance_label,
                kinds: kinds.into_vec(),
            }),
            HelloParams::Consumer { .. } => Err(NotAProviderHello),
        }
    }
}

/// Why a session was not opened. Each is counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SessionRefusal {
    /// The provider id already holds the most concurrent sessions allowed.
    TooManySessionsForProvider,
    /// The hello declared one kind more than once. Refused rather than
    /// resolved, because two continuity levels for one kind would give its
    /// Things two ids.
    KindDeclaredTwice,
    /// Every epoch the protocol can express has been used.
    EpochsExhausted,
}

/// A call named a session that is not live: never opened, or already ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownSession;
