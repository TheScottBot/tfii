//! A peer that writes exact bytes and reads whole lines, for tests that must
//! send what no correct client would: an oversized line, broken JSON, a hello
//! at another version, a request before hello.

use serde_json::Value;
use tfii_client::DaemonEndpoint;
use tfii_client::framing::{BoundedLineReader, LineRead};
use tfii_client::transport::{ConnectError, TransportStream, connect};
use tokio::io::{AsyncWriteExt, ReadHalf, WriteHalf};

/// How long a raw peer waits for a line before concluding none is coming.
/// Real time, because it bounds a wait on a real socket in a test; it is long
/// enough for a loaded machine and short enough to keep a failing test quick.
pub const RAW_PEER_READ_BOUND: std::time::Duration = std::time::Duration::from_secs(5);

/// What a raw peer read.
#[derive(Debug, Clone, PartialEq)]
pub enum RawRead {
    /// A line, parsed as JSON.
    Message(Value),
    /// The daemon closed the connection.
    Closed,
    /// Nothing arrived within [`RAW_PEER_READ_BOUND`].
    Silent,
}

/// A connected raw peer.
pub struct RawPeer {
    lines: BoundedLineReader<ReadHalf<Box<dyn RawStream>>>,
    writer: WriteHalf<Box<dyn RawStream>>,
}

/// The stream a raw peer holds, boxed so tests need not name it.
pub trait RawStream: TransportStream {}

impl<Stream: TransportStream> RawStream for Stream {}

impl RawPeer {
    /// Connects without saying anything.
    ///
    /// # Errors
    ///
    /// When nothing is listening.
    pub async fn connect(endpoint: &DaemonEndpoint) -> Result<Self, ConnectError> {
        let stream: Box<dyn RawStream> = Box::new(connect(endpoint).await?);
        let (read_half, writer) = tokio::io::split(stream);
        Ok(Self {
            lines: BoundedLineReader::new(read_half),
            writer,
        })
    }

    /// Writes exactly these bytes.
    ///
    /// # Errors
    ///
    /// When the daemon has closed the connection.
    pub async fn send_bytes(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.writer.write_all(bytes).await?;
        self.writer.flush().await
    }

    /// Writes one JSON value as a line.
    ///
    /// # Errors
    ///
    /// When the daemon has closed the connection.
    pub async fn send_json(&mut self, message: &Value) -> std::io::Result<()> {
        let mut line = serde_json::to_vec(message).map_err(std::io::Error::other)?;
        line.push(b'\n');
        self.send_bytes(&line).await
    }

    /// The next line, the close, or silence.
    pub async fn read(&mut self) -> RawRead {
        match tokio::time::timeout(RAW_PEER_READ_BOUND, self.lines.read_line()).await {
            Err(_) => RawRead::Silent,
            Ok(Ok(LineRead::Line(line))) => {
                serde_json::from_slice(&line).map_or(RawRead::Closed, RawRead::Message)
            }
            Ok(Ok(LineRead::End | LineRead::Oversized) | Err(_)) => RawRead::Closed,
        }
    }

    /// The next line, which the test requires.
    ///
    /// # Panics
    ///
    /// When the connection closes or stays silent instead.
    pub async fn expect_message(&mut self) -> Value {
        match self.read().await {
            RawRead::Message(message) => message,
            other => panic!("expected a message, got {other:?}"),
        }
    }
}
