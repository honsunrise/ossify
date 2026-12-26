//! Binary frame-stream decoder for `SelectObject` and
//! `CreateSelectObjectMeta`.
//!
//! Wire format (all multi-byte integers are **big-endian**):
//!
//! ```text
//! +---------+-------------+-------------+----------+---------+----------+
//! | version | frame type  | payload len | header   | payload | payload  |
//! | (1 B)   | (3 B)       | (4 B)       | CRC-32   |         | CRC-32   |
//! |         |             |             | (4 B)    | (var)   | (4 B)    |
//! +---------+-------------+-------------+----------+---------+----------+
//! ```
//!
//! The first four bytes are read as a big-endian `u32` whose top byte (the
//! protocol version, currently `1`) is masked to `0` before matching the
//! frame-type constants. All payloads start with an 8-byte `offset`
//! indicating how far into the source object the server has scanned.
//!
//! Frame types recognised:
//!
//! | value      | meaning                                            |
//! |------------|----------------------------------------------------|
//! | `0x800001` | [`SelectFrame::Data`] — query output chunk         |
//! | `0x800004` | [`SelectFrame::Continuous`] — heartbeat (no data)  |
//! | `0x800005` | [`SelectFrame::End`] — terminal status / error     |
//! | `0x800006` | [`SelectFrame::MetaEndCsv`] — meta-index result    |
//! | `0x800007` | [`SelectFrame::MetaEndJson`] — meta-index result   |
//!
//! The payload CRC-32 is the IEEE CRC of the *entire* payload (including
//! the 8-byte offset prefix). Header CRC is the CRC of `frame_type ||
//! payload_length` but the server occasionally leaves either checksum
//! zeroed out, which the SDKs treat as "skip verification" by convention.

use std::pin::Pin;
use std::task::{Context, Poll};

use bytes::{Buf, Bytes, BytesMut};
use futures::{Stream, StreamExt};

use crate::{Error, Result};

/// Frame-type codes (with the version byte cleared).
const FRAME_DATA: u32 = 0x0080_0001;
const FRAME_CONTINUOUS: u32 = 0x0080_0004;
const FRAME_END: u32 = 0x0080_0005;
const FRAME_META_END_CSV: u32 = 0x0080_0006;
const FRAME_META_END_JSON: u32 = 0x0080_0007;

const MIN_PAYLOAD_LEN: usize = 8; // all payloads start with an 8-byte offset
/// Upper bound on a single Select frame payload to prevent unbounded buffering
/// from malformed or hostile frame headers.
const MAX_PAYLOAD_LEN: usize = 64 * 1024 * 1024;

/// A query output chunk, or a decoded `SelectObject` / `CreateSelectObjectMeta` frame.
#[derive(Debug, Clone)]
pub enum SelectFrame {
    /// Unframed output selected by OSS (`x-oss-select-output-raw: true`).
    /// No scan offset or terminal frame is sent in this mode.
    Raw(Bytes),
    /// Data chunk frame. `data` is a slice of the query output.
    Data {
        /// Number of bytes of the source object scanned so far.
        offset: u64,
        data: Bytes,
    },
    /// Heartbeat / keep-alive frame with no data.
    Continuous { offset: u64 },
    /// Terminal frame. `status` is the final HTTP-style status code —
    /// callers MUST check this and not rely on the outer HTTP response.
    End {
        offset: u64,
        total_scanned: u64,
        status: u32,
        /// "ErrorCode1,…,ErrorCodeN.Message" when `status` is non-2xx.
        error_message: String,
    },
    /// Meta-index result for `CreateSelectObjectMeta` on CSV objects.
    MetaEndCsv {
        offset: u64,
        total_scanned: u64,
        status: u32,
        splits_count: u32,
        rows_count: u64,
        cols_count: u32,
        error_message: String,
    },
    /// Meta-index result for `CreateSelectObjectMeta` on JSON objects.
    /// (No `cols_count` because JSON objects have no column concept.)
    MetaEndJson {
        offset: u64,
        total_scanned: u64,
        status: u32,
        splits_count: u32,
        rows_count: u64,
        error_message: String,
    },
}

impl SelectFrame {
    /// Decode a single frame from the start of `buf`. Returns
    /// `Ok(Some((frame, consumed)))` when a full frame is available,
    /// `Ok(None)` when more bytes are needed, or an error on corruption.
    ///
    /// If `verify_payload_crc` is true (set by the caller when the request
    /// carried `EnablePayloadCrc=true`), the payload CRC-32 is checked
    /// against the trailing 4 bytes; a zero server-side CRC is treated as
    /// "skip verification" to match the behaviour of the Go/Python SDKs.
    pub fn decode(buf: &[u8], verify_payload_crc: bool) -> Result<Option<(Self, usize)>> {
        // Fixed-size header: frame_type(4) + payload_len(4) + header_crc(4) = 12 bytes.
        // Validate the declared payload length as soon as the 12-byte header arrives so
        // corrupt or oversized frames fail immediately without waiting for more bytes.
        if buf.len() < 12 {
            return Ok(None);
        }

        // Parse the frame type with the version byte masked out.
        let type_bytes = [0, buf[1], buf[2], buf[3]];
        let frame_type = u32::from_be_bytes(type_bytes);

        let payload_len = usize::try_from(u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]])).map_err(|_| {
            Error::Other("select frame payload length exceeds platform address space".into())
        })?;
        // header CRC at buf[8..12] — documented but not verified by SDKs.

        if payload_len < MIN_PAYLOAD_LEN {
            return Err(Error::Other(format!(
                "select frame payload too short: {payload_len} < {MIN_PAYLOAD_LEN}"
            )));
        }
        if payload_len > MAX_PAYLOAD_LEN {
            return Err(Error::Other(format!(
                "select frame payload too large: {payload_len} > {MAX_PAYLOAD_LEN}"
            )));
        }

        let payload_end = 12usize
            .checked_add(payload_len)
            .ok_or_else(|| Error::Other("select frame length overflow".into()))?;
        let total_len = payload_end
            .checked_add(4)
            .ok_or_else(|| Error::Other("select frame length overflow".into()))?; // header + payload + payload CRC
        if buf.len() < total_len {
            return Ok(None);
        }

        let payload = &buf[12..payload_end];
        let server_crc = u32::from_be_bytes([
            buf[payload_end],
            buf[payload_end + 1],
            buf[payload_end + 2],
            buf[payload_end + 3],
        ]);

        if verify_payload_crc && server_crc != 0 {
            let mut hasher = crc32fast::Hasher::new();
            hasher.update(payload);
            let client_crc = hasher.finalize();
            if client_crc != server_crc {
                return Err(Error::Other(format!(
                    "select payload CRC mismatch: server={server_crc:#010x}, \
                     client={client_crc:#010x}"
                )));
            }
        }

        let frame = decode_payload(frame_type, payload)?;
        Ok(Some((frame, total_len)))
    }

    /// Final query or metadata status; `None` for nonterminal frames and raw data.
    pub fn terminal_status(&self) -> Option<u32> {
        match self {
            SelectFrame::Raw(_) | SelectFrame::Data { .. } | SelectFrame::Continuous { .. } => None,
            SelectFrame::End { status, .. }
            | SelectFrame::MetaEndCsv { status, .. }
            | SelectFrame::MetaEndJson { status, .. } => Some(*status),
        }
    }
}

fn decode_payload(frame_type: u32, payload: &[u8]) -> Result<SelectFrame> {
    let offset = u64::from_be_bytes(payload[0..8].try_into().unwrap());
    let rest = &payload[8..];

    match frame_type {
        FRAME_DATA => Ok(SelectFrame::Data {
            offset,
            data: Bytes::copy_from_slice(rest),
        }),
        FRAME_CONTINUOUS => {
            if !rest.is_empty() {
                return Err(Error::Other("select continuous frame has trailing bytes".into()));
            }
            Ok(SelectFrame::Continuous { offset })
        },
        FRAME_END => {
            if rest.len() < 12 {
                return Err(Error::Other("select end frame truncated".into()));
            }
            let total_scanned = u64::from_be_bytes(rest[0..8].try_into().unwrap());
            let status = u32::from_be_bytes(rest[8..12].try_into().unwrap());
            let error_message = String::from_utf8_lossy(&rest[12..]).into_owned();
            Ok(SelectFrame::End {
                offset,
                total_scanned,
                status,
                error_message,
            })
        },
        FRAME_META_END_CSV => {
            // total_scanned(8) + status(4) + splits(4) + rows(8) + cols(4) = 28
            if rest.len() < 28 {
                return Err(Error::Other("select meta-end CSV frame truncated".into()));
            }
            let total_scanned = u64::from_be_bytes(rest[0..8].try_into().unwrap());
            let status = u32::from_be_bytes(rest[8..12].try_into().unwrap());
            let splits_count = u32::from_be_bytes(rest[12..16].try_into().unwrap());
            let rows_count = u64::from_be_bytes(rest[16..24].try_into().unwrap());
            let cols_count = u32::from_be_bytes(rest[24..28].try_into().unwrap());
            let error_message = String::from_utf8_lossy(&rest[28..]).into_owned();
            Ok(SelectFrame::MetaEndCsv {
                offset,
                total_scanned,
                status,
                splits_count,
                rows_count,
                cols_count,
                error_message,
            })
        },
        FRAME_META_END_JSON => {
            // total_scanned(8) + status(4) + splits(4) + rows(8) = 24
            if rest.len() < 24 {
                return Err(Error::Other("select meta-end JSON frame truncated".into()));
            }
            let total_scanned = u64::from_be_bytes(rest[0..8].try_into().unwrap());
            let status = u32::from_be_bytes(rest[8..12].try_into().unwrap());
            let splits_count = u32::from_be_bytes(rest[12..16].try_into().unwrap());
            let rows_count = u64::from_be_bytes(rest[16..24].try_into().unwrap());
            let error_message = String::from_utf8_lossy(&rest[24..]).into_owned();
            Ok(SelectFrame::MetaEndJson {
                offset,
                total_scanned,
                status,
                splits_count,
                rows_count,
                error_message,
            })
        },
        other => Err(Error::Other(format!("unknown select frame type: {other:#010x}"))),
    }
}

/// Expected terminal frame kind for a framed Select response stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExpectedTerminalFrame {
    /// Accept any documented terminal frame (`End`, `MetaEndCsv`, `MetaEndJson`).
    Any,
    /// Expect [`SelectFrame::End`] (`SelectObject`).
    End,
    /// Expect [`SelectFrame::MetaEndCsv`] (`CreateSelectCsvObjectMeta`).
    MetaEndCsv,
    /// Expect [`SelectFrame::MetaEndJson`] (`CreateSelectJsonObjectMeta`).
    MetaEndJson,
}

impl ExpectedTerminalFrame {
    fn matches(self, frame: &SelectFrame) -> bool {
        match self {
            Self::Any => frame.terminal_status().is_some(),
            Self::End => matches!(frame, SelectFrame::End { .. }),
            Self::MetaEndCsv => matches!(frame, SelectFrame::MetaEndCsv { .. }),
            Self::MetaEndJson => matches!(frame, SelectFrame::MetaEndJson { .. }),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Any => "terminal frame",
            Self::End => "End",
            Self::MetaEndCsv => "MetaEndCsv",
            Self::MetaEndJson => "MetaEndJson",
        }
    }
}

/// Streaming decoder that adapts a raw byte stream (typically a
/// `reqwest::Response::bytes_stream()`) into a stream of [`SelectFrame`]s.
pub struct SelectFrameStream<S> {
    inner: S,
    buffer: BytesMut,
    exhausted: bool,
    verify_payload_crc: bool,
    expected_terminal: ExpectedTerminalFrame,
}

impl<S> SelectFrameStream<S> {
    pub fn new(inner: S, verify_payload_crc: bool) -> Self {
        Self::with_expected_terminal(inner, verify_payload_crc, ExpectedTerminalFrame::Any)
    }

    pub(crate) fn with_expected_terminal(
        inner: S,
        verify_payload_crc: bool,
        expected_terminal: ExpectedTerminalFrame,
    ) -> Self {
        Self {
            inner,
            buffer: BytesMut::new(),
            exhausted: false,
            verify_payload_crc,
            expected_terminal,
        }
    }
}

impl<S> Stream for SelectFrameStream<S>
where
    S: Stream<Item = std::result::Result<Bytes, reqwest::Error>> + Unpin,
{
    type Item = Result<SelectFrame>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        if self.exhausted {
            return Poll::Ready(None);
        }
        loop {
            // Try to decode a frame from what we already buffered.
            match SelectFrame::decode(&self.buffer, self.verify_payload_crc) {
                Ok(Some((frame, consumed))) => {
                    self.buffer.advance(consumed);
                    if frame.terminal_status().is_some() {
                        self.exhausted = true;
                        if !self.expected_terminal.matches(&frame) {
                            let got = match frame {
                                SelectFrame::End { .. } => "End",
                                SelectFrame::MetaEndCsv { .. } => "MetaEndCsv",
                                SelectFrame::MetaEndJson { .. } => "MetaEndJson",
                                _ => "unknown",
                            };
                            return Poll::Ready(Some(Err(Error::Other(format!(
                                "unexpected select terminal frame: expected {}, got {got}",
                                self.expected_terminal.as_str()
                            )))));
                        }
                    }
                    return Poll::Ready(Some(Ok(frame)));
                },
                Ok(None) => {},
                Err(e) => {
                    self.exhausted = true;
                    return Poll::Ready(Some(Err(e)));
                },
            }

            match self.inner.poll_next_unpin(cx) {
                Poll::Ready(Some(Ok(chunk))) => {
                    self.buffer.extend_from_slice(&chunk);
                },
                Poll::Ready(Some(Err(e))) => {
                    self.exhausted = true;
                    return Poll::Ready(Some(Err(e.into())));
                },
                Poll::Ready(None) => {
                    self.exhausted = true;
                    let message = if self.buffer.is_empty() {
                        "missing terminal select frame"
                    } else {
                        "truncated select frame"
                    };
                    let truncated = std::io::Error::new(std::io::ErrorKind::UnexpectedEof, message);
                    return Poll::Ready(Some(Err(truncated.into())));
                },
                Poll::Pending => return Poll::Pending,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encode one frame with correct CRCs. Helper for tests only.
    fn encode_frame(frame_type: u32, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + payload.len() + 4);
        let type_with_version = frame_type | (1u32 << 24);
        out.extend_from_slice(&type_with_version.to_be_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        // Header CRC: CRC of frame_type_bytes || payload_len_bytes
        let mut header_hasher = crc32fast::Hasher::new();
        header_hasher.update(&out[0..8]);
        out.extend_from_slice(&header_hasher.finalize().to_be_bytes());
        out.extend_from_slice(payload);
        // Payload CRC
        let mut payload_hasher = crc32fast::Hasher::new();
        payload_hasher.update(payload);
        out.extend_from_slice(&payload_hasher.finalize().to_be_bytes());
        out
    }

    #[test]
    fn decode_data_frame() {
        let offset: u64 = 1234;
        let mut payload = Vec::new();
        payload.extend_from_slice(&offset.to_be_bytes());
        payload.extend_from_slice(b"hello, world");
        let bytes = encode_frame(FRAME_DATA, &payload);
        let (frame, consumed) = SelectFrame::decode(&bytes, true).unwrap().unwrap();
        assert_eq!(consumed, bytes.len());
        match frame {
            SelectFrame::Data { offset: o, data } => {
                assert_eq!(o, 1234);
                assert_eq!(&data[..], b"hello, world");
            },
            _ => panic!("expected Data frame"),
        }
    }

    #[test]
    fn decode_continuous_frame() {
        let payload = 42u64.to_be_bytes();
        let bytes = encode_frame(FRAME_CONTINUOUS, &payload);
        let (frame, _) = SelectFrame::decode(&bytes, false).unwrap().unwrap();
        assert!(matches!(frame, SelectFrame::Continuous { offset: 42 }));
    }

    #[test]
    fn decode_end_frame_success() {
        let mut payload = Vec::new();
        payload.extend_from_slice(&100u64.to_be_bytes()); // offset
        payload.extend_from_slice(&200u64.to_be_bytes()); // total_scanned
        payload.extend_from_slice(&200u32.to_be_bytes()); // status
        // no error message
        let bytes = encode_frame(FRAME_END, &payload);
        let (frame, _) = SelectFrame::decode(&bytes, false).unwrap().unwrap();
        match frame {
            SelectFrame::End {
                offset,
                total_scanned,
                status,
                error_message,
            } => {
                assert_eq!(offset, 100);
                assert_eq!(total_scanned, 200);
                assert_eq!(status, 200);
                assert!(error_message.is_empty());
            },
            _ => panic!("expected End frame"),
        }
    }

    #[test]
    fn decode_meta_end_csv() {
        let mut payload = Vec::new();
        payload.extend_from_slice(&0u64.to_be_bytes()); // offset
        payload.extend_from_slice(&1024u64.to_be_bytes()); // total_scanned
        payload.extend_from_slice(&200u32.to_be_bytes()); // status
        payload.extend_from_slice(&4u32.to_be_bytes()); // splits
        payload.extend_from_slice(&10000u64.to_be_bytes()); // rows
        payload.extend_from_slice(&5u32.to_be_bytes()); // cols
        let bytes = encode_frame(FRAME_META_END_CSV, &payload);
        let (frame, _) = SelectFrame::decode(&bytes, false).unwrap().unwrap();
        match frame {
            SelectFrame::MetaEndCsv {
                splits_count,
                rows_count,
                cols_count,
                ..
            } => {
                assert_eq!(splits_count, 4);
                assert_eq!(rows_count, 10000);
                assert_eq!(cols_count, 5);
            },
            _ => panic!("expected MetaEndCsv"),
        }
    }

    #[test]
    fn decode_meta_end_json() {
        let mut payload = Vec::new();
        payload.extend_from_slice(&0u64.to_be_bytes()); // offset
        payload.extend_from_slice(&2048u64.to_be_bytes()); // total_scanned
        payload.extend_from_slice(&200u32.to_be_bytes()); // status
        payload.extend_from_slice(&8u32.to_be_bytes()); // splits
        payload.extend_from_slice(&500u64.to_be_bytes()); // rows
        let bytes = encode_frame(FRAME_META_END_JSON, &payload);
        let (frame, _) = SelectFrame::decode(&bytes, true).unwrap().unwrap();
        match frame {
            SelectFrame::MetaEndJson {
                splits_count,
                rows_count,
                ..
            } => {
                assert_eq!(splits_count, 8);
                assert_eq!(rows_count, 500);
            },
            _ => panic!("expected MetaEndJson"),
        }
    }

    #[test]
    fn decode_returns_none_when_incomplete() {
        let mut payload = Vec::new();
        payload.extend_from_slice(&0u64.to_be_bytes());
        payload.extend_from_slice(b"data");
        let bytes = encode_frame(FRAME_DATA, &payload);
        // Feed only the first few bytes — should request more data.
        assert!(SelectFrame::decode(&bytes[..10], false).unwrap().is_none());
        assert!(SelectFrame::decode(&bytes[..20], false).unwrap().is_none());
        // Full buffer decodes successfully.
        assert!(SelectFrame::decode(&bytes, false).unwrap().is_some());
    }

    #[tokio::test]
    async fn streams_split_frames_and_reports_a_partial_final_frame_once() {
        let frame = encode_frame(FRAME_CONTINUOUS, &42u64.to_be_bytes());
        let chunks = [
            Ok(Bytes::copy_from_slice(&frame[..5])),
            Ok(Bytes::copy_from_slice(&frame[5..])),
            Ok(Bytes::copy_from_slice(&frame[..7])),
        ];
        let mut frames = SelectFrameStream::new(futures::stream::iter(chunks), true);
        assert!(matches!(frames.next().await, Some(Ok(SelectFrame::Continuous { offset: 42 }))));
        assert!(
            matches!(frames.next().await, Some(Err(Error::Io(e))) if e.kind() == std::io::ErrorKind::UnexpectedEof)
        );
        assert!(frames.next().await.is_none());
    }

    #[tokio::test]
    async fn framed_eof_requires_a_terminal_status_even_at_a_frame_boundary() {
        let chunk = Bytes::from(encode_frame(FRAME_DATA, &7u64.to_be_bytes()));
        let mut frames = SelectFrameStream::new(futures::stream::iter([Ok(chunk)]), true);
        assert!(matches!(frames.next().await, Some(Ok(SelectFrame::Data { offset: 7, .. }))));
        assert!(
            matches!(frames.next().await, Some(Err(Error::Io(e))) if e.kind() == std::io::ErrorKind::UnexpectedEof)
        );
        assert!(frames.next().await.is_none());
    }

    #[test]
    fn decode_rejects_unknown_frame_type() {
        // Build a frame with an unrecognised type.
        let mut payload = Vec::new();
        payload.extend_from_slice(&0u64.to_be_bytes());
        let bytes = encode_frame(0x00AA_BBCC, &payload);
        let err = SelectFrame::decode(&bytes, false).unwrap_err();
        let msg = format!("{err}");
        assert!(msg.contains("unknown select frame type"), "msg={msg}");
    }

    #[test]
    fn payload_crc_mismatch_is_detected() {
        let mut payload = Vec::new();
        payload.extend_from_slice(&0u64.to_be_bytes());
        payload.extend_from_slice(b"data");
        let mut bytes = encode_frame(FRAME_DATA, &payload);
        // Corrupt the payload CRC trailer.
        let len = bytes.len();
        bytes[len - 1] ^= 0xff;
        let err = SelectFrame::decode(&bytes, true).unwrap_err();
        assert!(format!("{err}").contains("CRC mismatch"));
    }

    #[test]
    fn payload_crc_zero_is_accepted() {
        let mut payload = Vec::new();
        payload.extend_from_slice(&0u64.to_be_bytes());
        payload.extend_from_slice(b"data");
        let mut bytes = encode_frame(FRAME_DATA, &payload);
        // Zero out the payload CRC: server convention for "do not verify".
        let len = bytes.len();
        bytes[len - 4..].copy_from_slice(&[0, 0, 0, 0]);
        let result = SelectFrame::decode(&bytes, true).unwrap();
        assert!(result.is_some());
    }

    #[tokio::test]
    async fn oversized_frame_header_is_rejected_without_buffering_body() {
        for (declared_len, expected) in [
            (u32::MAX, "too large"),
            ((MAX_PAYLOAD_LEN + 1) as u32, "too large"),
            ((MIN_PAYLOAD_LEN - 1) as u32, "too short"),
        ] {
            // Only the 12-byte fixed header is needed to reject invalid payload lengths immediately.
            let mut header = Vec::with_capacity(12);
            header.extend_from_slice(&(FRAME_DATA | (1u32 << 24)).to_be_bytes());
            header.extend_from_slice(&declared_len.to_be_bytes());
            header.extend_from_slice(&0u32.to_be_bytes());

            let err = SelectFrame::decode(&header, false).unwrap_err();
            assert!(format!("{err}").contains(expected), "err={err}");

            let mut stream = SelectFrameStream::new(futures::stream::iter([Ok(Bytes::from(header))]), false);
            assert!(matches!(stream.next().await, Some(Err(_))));
            assert!(stream.next().await.is_none());
        }
    }

    #[tokio::test]
    async fn mismatched_terminal_frame_errors_once_and_exhausts_stream() {
        let mut end_payload = Vec::new();
        end_payload.extend_from_slice(&0u64.to_be_bytes());
        end_payload.extend_from_slice(&0u64.to_be_bytes());
        end_payload.extend_from_slice(&200u32.to_be_bytes());
        let end_frame = Bytes::from(encode_frame(FRAME_END, &end_payload));

        let mut csv_meta_payload = Vec::new();
        csv_meta_payload.extend_from_slice(&0u64.to_be_bytes());
        csv_meta_payload.extend_from_slice(&0u64.to_be_bytes());
        csv_meta_payload.extend_from_slice(&200u32.to_be_bytes());
        csv_meta_payload.extend_from_slice(&1u32.to_be_bytes());
        csv_meta_payload.extend_from_slice(&2u64.to_be_bytes());
        csv_meta_payload.extend_from_slice(&3u32.to_be_bytes());
        let csv_meta_frame = Bytes::from(encode_frame(FRAME_META_END_CSV, &csv_meta_payload));

        let mut json_meta_payload = Vec::new();
        json_meta_payload.extend_from_slice(&0u64.to_be_bytes());
        json_meta_payload.extend_from_slice(&0u64.to_be_bytes());
        json_meta_payload.extend_from_slice(&200u32.to_be_bytes());
        json_meta_payload.extend_from_slice(&1u32.to_be_bytes());
        json_meta_payload.extend_from_slice(&2u64.to_be_bytes());
        let json_meta_frame = Bytes::from(encode_frame(FRAME_META_END_JSON, &json_meta_payload));

        // Matching terminal frames succeed and then end cleanly.
        for (expected, frame) in [
            (ExpectedTerminalFrame::End, end_frame.clone()),
            (ExpectedTerminalFrame::MetaEndCsv, csv_meta_frame.clone()),
            (ExpectedTerminalFrame::MetaEndJson, json_meta_frame.clone()),
        ] {
            let mut stream = SelectFrameStream::with_expected_terminal(
                futures::stream::iter([Ok(frame)]),
                true,
                expected,
            );
            assert!(matches!(stream.next().await, Some(Ok(_))));
            assert!(stream.next().await.is_none());
        }

        // Mismatched terminal frames fail once with a protocol error and stop the stream.
        for (expected, wrong_frame) in [
            (ExpectedTerminalFrame::End, csv_meta_frame.clone()),
            (ExpectedTerminalFrame::MetaEndCsv, json_meta_frame.clone()),
            (ExpectedTerminalFrame::MetaEndJson, end_frame.clone()),
        ] {
            let mut stream = SelectFrameStream::with_expected_terminal(
                futures::stream::iter([Ok(wrong_frame)]),
                true,
                expected,
            );
            let err = stream.next().await.unwrap().unwrap_err();
            assert!(format!("{err}").contains("unexpected select terminal frame"), "err={err}");
            assert!(stream.next().await.is_none());
        }
    }
}
