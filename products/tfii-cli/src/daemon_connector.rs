//! Reaching the daemon as a consumer. The connection sits behind
//! [`DaemonConnector`], so the commands are tested against a scripted daemon
//! speaking the real protocol over an in memory stream, and the executable
//! connects to the user's own endpoint.

use std::future::Future;

use tfii_client::endpoint::EndpointError;
use tfii_client::{ClientError, ConsumerClient, DaemonEndpoint};
use tfii_protocol::generated::ClientName;

/// The name this client gives itself in its hello, for the daemon's
/// diagnostics.
pub const CLIENT_NAME: &str = "tfii-cli";

/// Why no consumer session could be had.
#[derive(Debug)]
pub enum DaemonUnavailable {
    /// The daemon's address could not be formed: `HOME` is unset, the path
    /// is unusable, or this platform's transport is not built.
    Endpoint(EndpointError),
    /// Nothing answered at the address, or the daemon refused the hello.
    Session(ClientError),
}

impl std::fmt::Display for DaemonUnavailable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Endpoint(endpoint_error) => {
                write!(formatter, "cannot find the tfii daemon: {endpoint_error}")
            }
            Self::Session(client_error) => {
                write!(formatter, "cannot reach the tfii daemon: {client_error}")
            }
        }
    }
}

impl std::error::Error for DaemonUnavailable {}

/// Opens a consumer session with the daemon.
pub trait DaemonConnector {
    /// Connects and says hello as a consumer.
    ///
    /// # Errors
    ///
    /// When no session can be had.
    fn connect_consumer(&self) -> impl Future<Output = Result<ConsumerClient, DaemonUnavailable>>;
}

/// The daemon at an endpoint: the user's own, or one a test names.
pub struct EndpointConnector {
    /// Kept as found, so a missing `HOME` is reported when a command needs
    /// the daemon, and never for a command that does not, such as `summon`.
    endpoint: Result<DaemonEndpoint, EndpointError>,
}

impl EndpointConnector {
    /// The daemon of the user running this process.
    #[must_use]
    pub fn for_current_user() -> Self {
        Self {
            endpoint: DaemonEndpoint::for_current_user(),
        }
    }

    #[must_use]
    pub fn at(endpoint: DaemonEndpoint) -> Self {
        Self {
            endpoint: Ok(endpoint),
        }
    }
}

impl DaemonConnector for EndpointConnector {
    async fn connect_consumer(&self) -> Result<ConsumerClient, DaemonUnavailable> {
        let endpoint = self
            .endpoint
            .as_ref()
            .map_err(|endpoint_error| DaemonUnavailable::Endpoint(endpoint_error.clone()))?;
        ConsumerClient::connect(endpoint, client_name())
            .await
            .map_err(DaemonUnavailable::Session)
    }
}

/// [`CLIENT_NAME`] as the protocol type.
#[must_use]
pub fn client_name() -> ClientName {
    ClientName::try_from(CLIENT_NAME)
        .unwrap_or_else(|_| unreachable!("the fixed client name is within the ClientName bound"))
}
