//! Line framing (WD4): one JSON-RPC message per line, each ending in a line
//! feed. Every read is bounded by the protocol's `MAX_MESSAGE_BYTES` before
//! anything is parsed or kept (datum 0.10), and the same reader serves the
//! daemon, the client and the doubles, so the bound is enforced once.

use tfii_protocol::codec::{EncodeError, ProtocolMessage, encode_line};
use tfii_protocol::generated::MAX_MESSAGE_BYTES;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

/// What one read produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineRead {
    /// A whole line, without its line feed.
    Line(Vec<u8>),
    /// A line longer than the bound. Nothing past the bound was kept. The
    /// stream is no longer at a line boundary, so the caller answers once and
    /// closes, as the Plan record settles (section 7, the wire row).
    Oversized,
    /// The stream ended. A trailing fragment without a line feed is not a
    /// message, so it is dropped here and reported as the end.
    End,
}

/// What one step of reading produced: a finished read, or bytes of a line
/// not yet finished, so a caller can start a deadline for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadProgress {
    Read(LineRead),
    Partial,
}

/// Reads lines of at most a fixed number of bytes, never holding more than
/// that bound plus one byte of any line.
pub struct BoundedLineReader<Reader> {
    reader: BufReader<Reader>,
    maximum_line_bytes: usize,
    line: Vec<u8>,
}

impl<Reader: AsyncRead + Unpin> BoundedLineReader<Reader> {
    /// A reader bounded by the protocol's `MAX_MESSAGE_BYTES`.
    pub fn new(reader: Reader) -> Self {
        Self::with_maximum_line_bytes(reader, MAX_MESSAGE_BYTES)
    }

    /// A reader with a smaller bound, so tests need not send megabytes.
    pub fn with_maximum_line_bytes(reader: Reader, maximum_line_bytes: usize) -> Self {
        Self {
            reader: BufReader::new(reader),
            maximum_line_bytes,
            line: Vec::new(),
        }
    }

    /// The next line.
    ///
    /// Cancel safe: a partial line read before the future was dropped is kept
    /// in the reader and completed by the next call, so it may be a branch of
    /// `tokio::select!`.
    ///
    /// # Errors
    ///
    /// When the underlying stream fails.
    pub async fn read_line(&mut self) -> std::io::Result<LineRead> {
        loop {
            if let ReadProgress::Read(read) = self.read_line_or_partial().await? {
                return Ok(read);
            }
        }
    }

    /// As [`BoundedLineReader::read_line`], but returns
    /// [`ReadProgress::Partial`] after taking bytes of a line that has not
    /// ended yet. Cancel safe in the same way.
    ///
    /// # Errors
    ///
    /// When the underlying stream fails.
    pub async fn read_line_or_partial(&mut self) -> std::io::Result<ReadProgress> {
        {
            let available = self.reader.fill_buf().await?;
            if available.is_empty() {
                return Ok(ReadProgress::Read(LineRead::End));
            }
            let room = self.maximum_line_bytes - self.line.len();
            let newline = available.iter().position(|byte| *byte == b'\n');
            match newline {
                Some(position) if position <= room => {
                    self.line.extend_from_slice(&available[..position]);
                    self.reader.consume(position + 1);
                    Ok(ReadProgress::Read(LineRead::Line(std::mem::take(
                        &mut self.line,
                    ))))
                }
                _ if available.len() > room => {
                    // Past the bound with no line feed in reach: refused
                    // before the rest of the line is read or kept.
                    self.line.clear();
                    Ok(ReadProgress::Read(LineRead::Oversized))
                }
                _ => {
                    let taken = available.len();
                    self.line.extend_from_slice(available);
                    self.reader.consume(taken);
                    Ok(ReadProgress::Partial)
                }
            }
        }
    }
}

/// Encodes and writes one message as a line.
///
/// # Errors
///
/// When the message is oversized or the stream fails.
pub async fn write_message<Writer: AsyncWrite + Unpin>(
    writer: &mut Writer,
    message: &ProtocolMessage,
) -> Result<(), WriteError> {
    let encoded = encode_line(message).map_err(WriteError::Encode)?;
    writer.write_all(&encoded).await.map_err(WriteError::Io)?;
    writer.flush().await.map_err(WriteError::Io)
}

/// Why a message was not written.
#[derive(Debug)]
pub enum WriteError {
    Encode(EncodeError),
    Io(std::io::Error),
    /// The peer did not take the line within the write timeout. The
    /// connection is ended: part of a line may have been written.
    TimedOut,
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Encode(EncodeError::Oversized { encoded_bytes }) => write!(
                formatter,
                "the message would be {encoded_bytes} bytes, over the limit"
            ),
            Self::Io(io_error) => write!(formatter, "could not write: {io_error}"),
            Self::TimedOut => write!(
                formatter,
                "the peer did not read within the write timeout, so the connection ended"
            ),
        }
    }
}

impl std::error::Error for WriteError {}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncWriteExt;

    use super::{BoundedLineReader, LineRead, ReadProgress};

    async fn reads_of(input: &[u8], maximum_line_bytes: usize) -> Vec<LineRead> {
        let (mut writer, reader) = tokio::io::duplex(64);
        let owned = input.to_vec();
        let writing = tokio::spawn(async move {
            // The reader stops at an oversized line, so the rest may never
            // be read; a write that fails then is expected.
            let _ = writer.write_all(&owned).await;
        });
        let mut lines = BoundedLineReader::with_maximum_line_bytes(reader, maximum_line_bytes);
        let mut reads = Vec::new();
        loop {
            let read = lines
                .read_line()
                .await
                .expect("a duplex stream does not fail");
            let finished = matches!(read, LineRead::End | LineRead::Oversized);
            reads.push(read);
            if finished {
                break;
            }
        }
        drop(lines);
        writing.await.expect("the writer finishes");
        reads
    }

    #[tokio::test]
    async fn lines_are_split_at_each_line_feed_without_it() {
        assert_eq!(
            reads_of(b"{\"a\":1}\n{\"b\":2}\n", 16).await,
            vec![
                LineRead::Line(b"{\"a\":1}".to_vec()),
                LineRead::Line(b"{\"b\":2}".to_vec()),
                LineRead::End
            ]
        );
    }

    #[tokio::test]
    async fn a_line_exactly_at_the_bound_is_read_and_one_byte_more_is_oversized() {
        let at_bound = [b'x'; 16];
        let mut input = at_bound.to_vec();
        input.push(b'\n');
        assert_eq!(
            reads_of(&input, 16).await,
            vec![LineRead::Line(at_bound.to_vec()), LineRead::End]
        );
        let mut over_bound = [b'x'; 17].to_vec();
        over_bound.push(b'\n');
        assert_eq!(reads_of(&over_bound, 16).await, vec![LineRead::Oversized]);
    }

    #[tokio::test]
    async fn an_oversized_line_is_refused_before_its_end_arrives() {
        // No line feed at all: the bound alone ends the read.
        assert_eq!(reads_of(&[b'y'; 200], 16).await, vec![LineRead::Oversized]);
    }

    #[tokio::test]
    async fn a_trailing_fragment_without_a_line_feed_is_the_end_not_a_message() {
        assert_eq!(
            reads_of(b"{\"a\":1}\n{\"b\"", 16).await,
            vec![LineRead::Line(b"{\"a\":1}".to_vec()), LineRead::End]
        );
    }

    #[tokio::test]
    async fn an_empty_line_is_returned_as_an_empty_line_for_the_codec_to_refuse() {
        assert_eq!(
            reads_of(b"\n", 16).await,
            vec![LineRead::Line(Vec::new()), LineRead::End]
        );
    }

    #[tokio::test]
    async fn a_read_dropped_part_way_through_a_line_loses_none_of_it() {
        let (mut writer, reader) = tokio::io::duplex(64);
        let mut lines = BoundedLineReader::with_maximum_line_bytes(reader, 64);
        writer.write_all(b"{\"first\":").await.expect("written");
        // The read takes the partial line, then is dropped while it waits
        // for the rest, as a losing `select!` branch is.
        {
            let mut abandoned = std::pin::pin!(lines.read_line());
            let polled = std::future::poll_fn(|context| {
                std::task::Poll::Ready(abandoned.as_mut().poll(context))
            });
            assert!(polled.await.is_pending());
        }
        writer.write_all(b"1}\n").await.expect("written");
        assert_eq!(
            lines.read_line().await.expect("read"),
            LineRead::Line(b"{\"first\":1}".to_vec())
        );
    }

    #[tokio::test]
    async fn a_begun_line_is_reported_as_progress_and_then_completed() {
        let (mut writer, reader) = tokio::io::duplex(64);
        let mut lines = BoundedLineReader::with_maximum_line_bytes(reader, 64);
        writer.write_all(b"{\"a\":").await.expect("written");
        assert_eq!(
            lines.read_line_or_partial().await.expect("read"),
            ReadProgress::Partial
        );
        writer.write_all(b"1}\n").await.expect("written");
        assert_eq!(
            lines.read_line_or_partial().await.expect("read"),
            ReadProgress::Read(LineRead::Line(b"{\"a\":1}".to_vec()))
        );
    }
}
