//! Native messaging framing: each message is a 32 bit length in native byte
//! order, then that many bytes of UTF-8 JSON, the same in Chrome, Edge and
//! Firefox (Plan record, browser reading, section 3). Both directions are
//! bounded by the bridge's `maximum_native_message_bytes` before anything is
//! read or kept (datum 0.10), so a frame declaring more is refused without
//! reading its body.

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// What one read produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameRead {
    /// A whole message's bytes.
    Message(Vec<u8>),
    /// The stream ended between messages: the browser closed the port.
    End,
    /// A length past the bound. The body was not read, so the stream is no
    /// longer at a message boundary and the caller ends.
    Oversized { declared_bytes: u64 },
    /// The stream ended inside a length or a body.
    Truncated,
}

/// The bytes of the length that opens every frame.
const LENGTH_BYTES: usize = 4;

/// Reads frames one after another, each of at most `maximum_bytes`.
pub struct FrameReader<Reader> {
    reader: Reader,
    maximum_bytes: usize,
    /// What has come of the frame being read, its length first. Never more
    /// than one frame within the bound.
    received: Vec<u8>,
}

impl<Reader: AsyncRead + Unpin> FrameReader<Reader> {
    pub fn new(reader: Reader, maximum_bytes: usize) -> Self {
        Self {
            reader,
            maximum_bytes,
            received: Vec::new(),
        }
    }

    /// Reads the next frame.
    ///
    /// Cancel safe: a read dropped part way keeps what came, and the next
    /// one goes on from there.
    ///
    /// # Errors
    ///
    /// When the stream fails.
    pub async fn read_frame(&mut self) -> std::io::Result<FrameRead> {
        if !self.receive(LENGTH_BYTES).await? {
            return Ok(if self.received.is_empty() {
                FrameRead::End
            } else {
                FrameRead::Truncated
            });
        }
        let mut length_bytes = [0u8; LENGTH_BYTES];
        length_bytes.copy_from_slice(&self.received[..LENGTH_BYTES]);
        let declared = u32::from_ne_bytes(length_bytes);
        let within_bound = usize::try_from(declared)
            .ok()
            .filter(|length| *length <= self.maximum_bytes);
        let Some(length) = within_bound else {
            return Ok(FrameRead::Oversized {
                declared_bytes: u64::from(declared),
            });
        };
        if !self.receive(LENGTH_BYTES + length).await? {
            return Ok(FrameRead::Truncated);
        }
        let payload = self.received.split_off(LENGTH_BYTES);
        self.received.clear();
        Ok(FrameRead::Message(payload))
    }

    /// Reads until `wanted` bytes of the frame have come, and no further.
    /// Whether they came before the stream ended.
    async fn receive(&mut self, wanted: usize) -> std::io::Result<bool> {
        while let Some(missing) = wanted.checked_sub(self.received.len())
            && missing > 0
        {
            self.received.reserve_exact(missing);
            let limit = u64::try_from(missing).unwrap_or(u64::MAX);
            let mut rest = (&mut self.reader).take(limit);
            if rest.read_buf(&mut self.received).await? == 0 {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// Reads one frame of at most `maximum_bytes`, and nothing past it, for a
/// caller that sees each read through; [`FrameReader`] is for one that does
/// not.
///
/// # Errors
///
/// When the stream fails.
pub async fn read_frame<Reader: AsyncRead + Unpin>(
    reader: &mut Reader,
    maximum_bytes: usize,
) -> std::io::Result<FrameRead> {
    FrameReader::new(reader, maximum_bytes).read_frame().await
}

/// Why a frame was not written.
#[derive(Debug)]
pub enum FrameWriteError {
    /// The message is past the bound, so it was not written at all.
    Oversized {
        bytes: usize,
    },
    Io(std::io::Error),
}

impl std::fmt::Display for FrameWriteError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Oversized { bytes } => {
                write!(formatter, "a {bytes} byte native message is past the bound")
            }
            Self::Io(io_error) => write!(formatter, "could not write: {io_error}"),
        }
    }
}

impl std::error::Error for FrameWriteError {}

/// Writes one frame and flushes it.
///
/// # Errors
///
/// When the payload is past `maximum_bytes`, or the stream fails.
pub async fn write_frame<Writer: AsyncWrite + Unpin>(
    writer: &mut Writer,
    payload: &[u8],
    maximum_bytes: usize,
) -> Result<(), FrameWriteError> {
    let oversized = FrameWriteError::Oversized {
        bytes: payload.len(),
    };
    if payload.len() > maximum_bytes {
        return Err(oversized);
    }
    let length = u32::try_from(payload.len()).map_err(|_| oversized)?;
    writer
        .write_all(&length.to_ne_bytes())
        .await
        .map_err(FrameWriteError::Io)?;
    writer
        .write_all(payload)
        .await
        .map_err(FrameWriteError::Io)?;
    writer.flush().await.map_err(FrameWriteError::Io)
}

#[cfg(test)]
mod tests {
    use tfii_provider_contract::waits::within_backstop;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::{FrameRead, FrameReader, FrameWriteError, read_frame, write_frame};

    async fn reads_of(input: Vec<u8>, maximum_bytes: usize) -> Vec<FrameRead> {
        let (mut writer, mut reader) = tokio::io::duplex(64);
        let writing = tokio::spawn(async move {
            // The reader stops at an oversized frame, so the rest may never
            // be read; a write that fails then is expected.
            let _ = writer.write_all(&input).await;
        });
        let mut reads = Vec::new();
        loop {
            let read = within_backstop("a frame", read_frame(&mut reader, maximum_bytes))
                .await
                .expect("a duplex stream does not fail");
            let finished = !matches!(read, FrameRead::Message(_));
            reads.push(read);
            if finished {
                break;
            }
        }
        drop(reader);
        writing.await.expect("the writer finishes");
        reads
    }

    fn framed(payload: &[u8]) -> Vec<u8> {
        let length = u32::try_from(payload.len()).expect("small");
        let mut frame = length.to_ne_bytes().to_vec();
        frame.extend_from_slice(payload);
        frame
    }

    #[tokio::test]
    async fn frames_are_read_by_their_native_order_length() {
        let mut input = framed(b"{\"a\":1}");
        input.extend(framed(b"[]"));
        assert_eq!(
            reads_of(input, 64).await,
            vec![
                FrameRead::Message(b"{\"a\":1}".to_vec()),
                FrameRead::Message(b"[]".to_vec()),
                FrameRead::End
            ]
        );
    }

    #[tokio::test]
    async fn a_frame_at_the_bound_is_read_and_one_byte_more_is_refused_unread() {
        let at_bound = vec![b'x'; 16];
        assert_eq!(
            reads_of(framed(&at_bound), 16).await,
            vec![FrameRead::Message(at_bound), FrameRead::End]
        );
        // Only the length is sent: the refusal must not wait for a body.
        let declared = 17u32.to_ne_bytes().to_vec();
        assert_eq!(
            reads_of(declared, 16).await,
            vec![FrameRead::Oversized { declared_bytes: 17 }]
        );
    }

    #[tokio::test]
    async fn a_stream_ending_inside_a_length_or_a_body_is_truncated() {
        assert_eq!(reads_of(vec![1, 0], 16).await, vec![FrameRead::Truncated]);
        let mut cut_body = 8u32.to_ne_bytes().to_vec();
        cut_body.extend_from_slice(b"abc");
        assert_eq!(reads_of(cut_body, 16).await, vec![FrameRead::Truncated]);
    }

    /// The relay stops a read whenever something else comes first, at any
    /// byte, and must lose nothing by it.
    #[tokio::test]
    async fn a_read_dropped_at_any_byte_goes_on_from_there() {
        let (mut writer, reader) = tokio::io::duplex(64);
        let mut frames = FrameReader::new(reader, 16);
        for payload in [b"{\"a\":1}", b"{\"b\":2}"] {
            let frame = framed(payload);
            let (last, first) = frame.split_last().expect("not empty");
            for byte in first {
                writer.write_all(&[*byte]).await.expect("room");
                tokio::select! {
                    biased;
                    read = frames.read_frame() => panic!("too soon: {read:?}"),
                    () = std::future::ready(()) => {}
                }
            }
            writer.write_all(&[*last]).await.expect("room");
            let read = within_backstop("the rest", frames.read_frame()).await;
            let read = read.expect("read");
            assert_eq!(read, FrameRead::Message(payload.to_vec()));
        }
        drop(writer);
        assert_eq!(frames.read_frame().await.expect("read"), FrameRead::End);
    }

    #[tokio::test]
    async fn a_written_frame_reads_back_and_an_oversized_one_is_not_written() {
        let (mut writer, mut reader) = tokio::io::duplex(256);
        write_frame(&mut writer, b"{\"b\":2}", 16)
            .await
            .expect("within the bound");
        let refused = write_frame(&mut writer, &[b'y'; 17], 16).await;
        assert!(matches!(
            refused,
            Err(FrameWriteError::Oversized { bytes: 17 })
        ));
        drop(writer);
        let mut written = Vec::new();
        reader.read_to_end(&mut written).await.expect("read");
        assert_eq!(written, framed(b"{\"b\":2}"));
    }
}
