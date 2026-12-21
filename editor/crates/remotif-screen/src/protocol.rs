//! Wire protocol for mirroring one PC monitor to a Remotif TV.
//!
//! The PC is the TCP server. A TV connects, authenticates with the session
//! token, and then receives length-prefixed Annex B access units. The same
//! socket carries receiver-to-sender control messages.
//!
//! Every message, video or control, has the same shape:
//!
//! ```text
//! [u32 length][u64 pts_us][u8 flags][u8 codec][body]
//! ```
//!
//! `length` counts the ten header bytes after itself plus the body, so a
//! reader can validate the size before allocating. Video bodies are Annex B
//! access units. Control bodies are fixed-size or empty; they are told apart by
//! the `codec` byte, which is a video codec id (`0x01` H.264, `0x02` HEVC) for
//! frames and `0x80 | kind` for control.
//!
//! SPS/PPS travel in-band at the start of every keyframe. The receiver also
//! extracts them for `MediaCodec`'s `csd-0`/`csd-1`, but a decoder that joins
//! on a keyframe never needs a separate configuration exchange.

use std::fmt;
use std::io::{self, Read, Write};

/// Client hello magic.
pub const CLIENT_MAGIC: [u8; 4] = *b"RMTV";
/// Server hello reply magic.
pub const SERVER_MAGIC: [u8; 4] = *b"RMTR";
pub const PROTOCOL_VERSION: u8 = 2;
/// LAN port the PC mirrors on. The TV is told the port explicitly by adb.
pub const DEFAULT_PORT: u16 = 5379;
pub const MAX_TOKEN_BYTES: usize = 64;
pub const MIN_TOKEN_BYTES: usize = 8;
/// Bounds one access unit (and every control body) at four mebibytes.
pub const MAX_BODY_BYTES: u32 = 4 * 1024 * 1024;
/// `u64 pts` + `u8 flags` + `u8 codec`.
pub const HEADER_BYTES: usize = 10;

pub const FLAG_KEYFRAME: u8 = 0x01;
/// Reserved for a future dedicated codec-configuration message.
pub const FLAG_CONFIG: u8 = 0x02;

pub const CODEC_H264: u8 = 0x01;
pub const CODEC_HEVC: u8 = 0x02;
pub const CONTROL_STATS: u8 = 0x80 | 0x01;
pub const CONTROL_IDR_REQUEST: u8 = 0x80 | 0x02;
pub const CONTROL_BYE: u8 = 0x80 | 0x03;

/// Decoder-reported statistics, sampled once a second by the TV.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReceiverStats {
    pub fps: u32,
    pub decode_ms_p50: u32,
    pub queue_depth: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Video {
        pts_us: u64,
        keyframe: bool,
        codec: u8,
        payload: Vec<u8>,
    },
    Stats(ReceiverStats),
    IdrRequest,
    Bye,
}

#[derive(Debug)]
pub enum ProtocolError {
    Io(io::Error),
    BadMagic,
    UnsupportedVersion(u8),
    BadToken,
    Invalid(String),
    TooLarge(u32),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "{error}"),
            Self::BadMagic => write!(formatter, "not a Remotif screen connection"),
            Self::UnsupportedVersion(version) => {
                write!(formatter, "unsupported screen protocol version {version}")
            }
            Self::BadToken => write!(formatter, "the session token was rejected"),
            Self::Invalid(detail) => write!(formatter, "invalid screen message: {detail}"),
            Self::TooLarge(size) => write!(formatter, "screen message is too large: {size} bytes"),
        }
    }
}

impl std::error::Error for ProtocolError {}

impl From<io::Error> for ProtocolError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

fn read_full<R: Read>(reader: &mut R, buffer: &mut [u8]) -> Result<(), ProtocolError> {
    reader.read_exact(buffer)?;
    Ok(())
}

fn write_full<W: Write>(writer: &mut W, bytes: &[u8]) -> Result<(), ProtocolError> {
    writer.write_all(bytes)?;
    writer.flush()?;
    Ok(())
}

/// Encode one message, including its leading length.
pub fn encode(message: &Message) -> Vec<u8> {
    let (pts_us, flags, codec, body): (u64, u8, u8, Vec<u8>) = match message {
        Message::Video {
            pts_us,
            keyframe,
            codec,
            payload,
        } => (
            *pts_us,
            if *keyframe { FLAG_KEYFRAME } else { 0 },
            *codec,
            payload.clone(),
        ),
        Message::Stats(stats) => {
            let mut body = Vec::with_capacity(12);
            body.extend_from_slice(&stats.fps.to_be_bytes());
            body.extend_from_slice(&stats.decode_ms_p50.to_be_bytes());
            body.extend_from_slice(&stats.queue_depth.to_be_bytes());
            (0, 0, CONTROL_STATS, body)
        }
        Message::IdrRequest => (0, 0, CONTROL_IDR_REQUEST, Vec::new()),
        Message::Bye => (0, 0, CONTROL_BYE, Vec::new()),
    };

    let length = (HEADER_BYTES + body.len()) as u32;
    let mut out = Vec::with_capacity(4 + length as usize);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(&pts_us.to_be_bytes());
    out.push(flags);
    out.push(codec);
    out.extend_from_slice(&body);
    out
}

pub fn write_message<W: Write>(writer: &mut W, message: &Message) -> Result<(), ProtocolError> {
    write_full(writer, &encode(message))
}

/// Decode one message body. `length` is the value read from the wire: header
/// bytes plus body. The caller has already bounded it by [`MAX_BODY_BYTES`].
pub fn decode(length: u32, frame: &[u8]) -> Result<Message, ProtocolError> {
    if length as usize != frame.len() {
        return Err(ProtocolError::Invalid(
            "length does not match the frame".into(),
        ));
    }
    if frame.len() < HEADER_BYTES {
        return Err(ProtocolError::Invalid(
            "frame is shorter than its header".into(),
        ));
    }
    let pts_us = u64::from_be_bytes(frame[0..8].try_into().expect("eight bytes"));
    let flags = frame[8];
    let codec = frame[9];
    let body = &frame[HEADER_BYTES..];
    match codec {
        CODEC_H264 | CODEC_HEVC => Ok(Message::Video {
            pts_us,
            keyframe: flags & FLAG_KEYFRAME != 0,
            codec,
            payload: body.to_vec(),
        }),
        CONTROL_STATS => {
            if body.len() != 12 {
                return Err(ProtocolError::Invalid(format!(
                    "STATS body is {} bytes, expected 12",
                    body.len()
                )));
            }
            Ok(Message::Stats(ReceiverStats {
                fps: u32::from_be_bytes(body[0..4].try_into().expect("four bytes")),
                decode_ms_p50: u32::from_be_bytes(body[4..8].try_into().expect("four bytes")),
                queue_depth: u32::from_be_bytes(body[8..12].try_into().expect("four bytes")),
            }))
        }
        CONTROL_IDR_REQUEST => {
            if body.is_empty() {
                Ok(Message::IdrRequest)
            } else {
                Err(ProtocolError::Invalid("IDR_REQUEST carries a body".into()))
            }
        }
        CONTROL_BYE => {
            if body.is_empty() {
                Ok(Message::Bye)
            } else {
                Err(ProtocolError::Invalid("BYE carries a body".into()))
            }
        }
        other => Err(ProtocolError::Invalid(format!(
            "unknown codec byte {other:#04x}"
        ))),
    }
}

/// Read one message, or `None` when the peer closed cleanly between messages.
pub fn read_message<R: Read>(reader: &mut R) -> Result<Option<Message>, ProtocolError> {
    let mut length = [0u8; 4];
    match reader.read_exact(&mut length) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    let length = u32::from_be_bytes(length);
    if length < HEADER_BYTES as u32 {
        return Err(ProtocolError::Invalid(format!(
            "frame length {length} is shorter than the header"
        )));
    }
    if length > MAX_BODY_BYTES + HEADER_BYTES as u32 {
        return Err(ProtocolError::TooLarge(length));
    }
    let mut frame = vec![0u8; length as usize];
    read_full(reader, &mut frame)?;
    decode(length, &frame).map(Some)
}

/// Outcome of a read on a socket whose idle periods are normal.
#[derive(Debug)]
pub enum ReadOutcome {
    Message(Message),
    Idle,
    Eof,
}

/// Read one message without treating an idle socket as a closed one.
///
/// The first byte alone may wait indefinitely; once a message has started,
/// every remaining byte is expected promptly. Callers set a socket read timeout
/// larger than the pause between control messages.
pub fn read_message_idle<R: Read>(reader: &mut R) -> Result<ReadOutcome, ProtocolError> {
    let mut first = [0u8; 1];
    loop {
        match reader.read(&mut first) {
            Ok(0) => return Ok(ReadOutcome::Eof),
            Ok(1) => break,
            Ok(_) => unreachable!("one-byte read returned more than one byte"),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                return Ok(ReadOutcome::Idle);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        }
    }
    let mut length = [0u8; 4];
    length[0] = first[0];
    read_full(reader, &mut length[1..])?;
    let length = u32::from_be_bytes(length);
    if length < HEADER_BYTES as u32 {
        return Err(ProtocolError::Invalid(format!(
            "frame length {length} is shorter than the header"
        )));
    }
    if length > MAX_BODY_BYTES + HEADER_BYTES as u32 {
        return Err(ProtocolError::TooLarge(length));
    }
    let mut frame = vec![0u8; length as usize];
    read_full(reader, &mut frame)?;
    decode(length, &frame).map(ReadOutcome::Message)
}

/// The first message on every connection. The TV arrives knowing the port and
/// the one-session token because adb passed them to the activity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hello {
    pub token: String,
    pub width: u32,
    pub height: u32,
    pub fps: u8,
    pub version: u8,
}

impl Hello {
    pub fn new(token: impl Into<String>, width: u32, height: u32, fps: u8) -> Self {
        Self {
            token: token.into(),
            width,
            height,
            fps,
            version: PROTOCOL_VERSION,
        }
    }

    pub fn validate(&self) -> Result<(), ProtocolError> {
        if self.version != PROTOCOL_VERSION {
            return Err(ProtocolError::UnsupportedVersion(self.version));
        }
        let token = self.token.as_bytes();
        if token.len() < MIN_TOKEN_BYTES || token.len() > MAX_TOKEN_BYTES {
            return Err(ProtocolError::Invalid(format!(
                "token must be {MIN_TOKEN_BYTES}..={MAX_TOKEN_BYTES} bytes"
            )));
        }
        if self.width == 0 || self.height == 0 || self.fps == 0 {
            return Err(ProtocolError::Invalid(
                "the hello must carry a non-zero size and frame rate".into(),
            ));
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>, ProtocolError> {
        self.validate()?;
        let token = self.token.as_bytes();
        let mut out = Vec::with_capacity(16 + token.len());
        out.extend_from_slice(&CLIENT_MAGIC);
        out.push(self.version);
        out.extend_from_slice(&(token.len() as u16).to_be_bytes());
        out.extend_from_slice(token);
        out.extend_from_slice(&self.width.to_be_bytes());
        out.extend_from_slice(&self.height.to_be_bytes());
        out.push(self.fps);
        Ok(out)
    }

    pub fn read<R: Read>(reader: &mut R) -> Result<Self, ProtocolError> {
        let mut fixed = [0u8; 7];
        read_full(reader, &mut fixed)?;
        if fixed[..4] != CLIENT_MAGIC {
            return Err(ProtocolError::BadMagic);
        }
        let version = fixed[4];
        let token_len = u16::from_be_bytes([fixed[5], fixed[6]]) as usize;
        if !(MIN_TOKEN_BYTES..=MAX_TOKEN_BYTES).contains(&token_len) {
            return Err(ProtocolError::Invalid(format!(
                "hello token length {token_len} is out of range"
            )));
        }
        let mut token = vec![0u8; token_len];
        read_full(reader, &mut token)?;
        let mut tail = [0u8; 9];
        read_full(reader, &mut tail)?;
        let token = String::from_utf8(token)
            .map_err(|_| ProtocolError::Invalid("token is not UTF-8".into()))?;
        let hello = Self {
            token,
            version,
            width: u32::from_be_bytes(tail[0..4].try_into().expect("four bytes")),
            height: u32::from_be_bytes(tail[4..8].try_into().expect("four bytes")),
            fps: tail[8],
        };
        hello.validate()?;
        Ok(hello)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum HelloStatus {
    Ok = 0,
    BadToken = 1,
    UnsupportedVersion = 2,
    BadRequest = 3,
}

impl HelloStatus {
    fn from_byte(value: u8) -> Self {
        match value {
            0 => Self::Ok,
            1 => Self::BadToken,
            2 => Self::UnsupportedVersion,
            _ => Self::BadRequest,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HelloReply {
    pub status: HelloStatus,
    pub codec: u8,
    pub width: u32,
    pub height: u32,
    pub fps: u8,
}

impl HelloReply {
    pub fn ok(codec: u8, width: u32, height: u32, fps: u8) -> Self {
        Self {
            status: HelloStatus::Ok,
            codec,
            width,
            height,
            fps,
        }
    }

    pub fn encode(&self) -> [u8; 15] {
        let mut out = [0u8; 15];
        out[..4].copy_from_slice(&SERVER_MAGIC);
        out[4] = self.status as u8;
        out[5] = self.codec;
        out[6..10].copy_from_slice(&self.width.to_be_bytes());
        out[10..14].copy_from_slice(&self.height.to_be_bytes());
        out[14] = self.fps;
        out
    }

    pub fn read<R: Read>(reader: &mut R) -> Result<Self, ProtocolError> {
        let mut bytes = [0u8; 15];
        read_full(reader, &mut bytes)?;
        if bytes[..4] != SERVER_MAGIC {
            return Err(ProtocolError::BadMagic);
        }
        Ok(Self {
            status: HelloStatus::from_byte(bytes[4]),
            codec: bytes[5],
            width: u32::from_be_bytes(bytes[6..10].try_into().unwrap()),
            height: u32::from_be_bytes(bytes[10..14].try_into().unwrap()),
            fps: bytes[14],
        })
    }
}

pub fn write_hello_reply<W: Write>(
    writer: &mut W,
    reply: &HelloReply,
) -> Result<(), ProtocolError> {
    write_full(writer, &reply.encode())
}

pub fn read_hello_reply<R: Read>(reader: &mut R) -> Result<HelloReply, ProtocolError> {
    HelloReply::read(reader)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn a_video_frame_is_the_documented_golden_bytes() {
        let message = Message::Video {
            pts_us: 1_234_567_890,
            keyframe: true,
            codec: CODEC_H264,
            payload: vec![0, 0, 0, 1, 0x65, 0xAA],
        };
        let expected = vec![
            0x00, 0x00, 0x00, 0x10, // length: 10 header + 6 payload
            0x00, 0x00, 0x00, 0x00, 0x49, 0x96, 0x02, 0xD2, // pts_us
            0x01, // flags: keyframe
            0x01, // codec: H.264
            0x00, 0x00, 0x00, 0x01, 0x65, 0xAA, // Annex B payload
        ];
        assert_eq!(encode(&message), expected);
    }

    #[test]
    fn decoder_stats_are_a_fixed_golden_body() {
        let message = Message::Stats(ReceiverStats {
            fps: 60,
            decode_ms_p50: 7,
            queue_depth: 2,
        });
        let expected = vec![
            0x00, 0x00, 0x00, 0x16, // length: 10 + 12
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // pts
            0x00, // flags
            0x81, // STATS
            0x00, 0x00, 0x00, 0x3C, // fps
            0x00, 0x00, 0x00, 0x07, // p50 decode ms
            0x00, 0x00, 0x00, 0x02, // queue depth
        ];
        assert_eq!(encode(&message), expected);
    }

    #[test]
    fn idr_request_and_bye_are_empty_body_controls() {
        assert_eq!(
            encode(&Message::IdrRequest),
            vec![0, 0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x82]
        );
        assert_eq!(
            encode(&Message::Bye),
            vec![0, 0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x83]
        );
    }

    #[test]
    fn every_message_round_trips() {
        let messages = [
            Message::Video {
                pts_us: 7,
                keyframe: false,
                codec: CODEC_H264,
                payload: vec![1, 2, 3, 4],
            },
            Message::Stats(ReceiverStats {
                fps: 59,
                decode_ms_p50: 12,
                queue_depth: 0,
            }),
            Message::IdrRequest,
            Message::Bye,
        ];
        for message in messages {
            let mut cursor = Cursor::new(encode(&message));
            assert_eq!(read_message(&mut cursor).expect("frame"), Some(message));
        }
    }

    #[test]
    fn a_body_longer_than_the_cap_is_refused_before_allocating() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(MAX_BODY_BYTES + HEADER_BYTES as u32 + 1).to_be_bytes());
        let error = read_message(&mut Cursor::new(bytes)).expect_err("oversized");
        assert!(matches!(error, ProtocolError::TooLarge(_)));
    }

    #[test]
    fn a_clean_close_between_messages_is_not_an_error() {
        assert_eq!(read_message(&mut Cursor::new(Vec::new())).unwrap(), None);
    }

    #[test]
    fn a_mid_frame_close_is_an_error() {
        let mut bytes = encode(&Message::Video {
            pts_us: 1,
            keyframe: false,
            codec: CODEC_H264,
            payload: vec![9; 20],
        });
        bytes.truncate(8);
        assert!(read_message(&mut Cursor::new(bytes)).is_err());
    }

    #[test]
    fn hello_is_the_documented_golden_bytes() {
        let hello = Hello::new("abcd1234", 1920, 1080, 60);
        let expected = vec![
            b'R', b'M', b'T', b'V', 0x02, // magic + version
            0x00, 0x08, // token length
            b'a', b'b', b'c', b'd', b'1', b'2', b'3', b'4', // token
            0x00, 0x00, 0x07, 0x80, // width 1920
            0x00, 0x00, 0x04, 0x38, // height 1080
            0x3C, // fps 60
        ];
        assert_eq!(hello.encode().unwrap(), expected);
        assert_eq!(Hello::read(&mut Cursor::new(expected)).unwrap(), hello);
    }

    #[test]
    fn a_short_or_non_utf8_token_never_reaches_capture() {
        assert!(Hello::new("short", 1920, 1080, 60).encode().is_err());
        let mut bytes = Hello::new("abcdefgh", 1920, 1080, 60).encode().unwrap();
        bytes[7] = 0xFF;
        assert!(Hello::read(&mut Cursor::new(bytes)).is_err());
    }

    #[test]
    fn an_unsupported_version_is_reported_as_such() {
        let mut bytes = Hello::new("abcdefgh", 1920, 1080, 60).encode().unwrap();
        bytes[4] = 99;
        let error = Hello::read(&mut Cursor::new(bytes)).expect_err("must fail");
        assert!(matches!(error, ProtocolError::UnsupportedVersion(99)));
    }

    #[test]
    fn hello_reply_carries_the_source_video_format() {
        let reply = HelloReply::ok(CODEC_H264, 1920, 1080, 60);
        assert_eq!(
            reply.encode().as_slice(),
            b"RMTR\x00\x01\x00\x00\x07\x80\x00\x00\x04\x38\x3c"
        );
        assert_eq!(
            read_hello_reply(&mut Cursor::new(reply.encode().to_vec())).unwrap(),
            reply
        );
    }
}
