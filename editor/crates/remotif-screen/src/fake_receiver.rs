//! A Rust stand-in for the TV.
//!
//! Used by loopback tests and by the `fake-receiver` CLI command so the whole
//! protocol can be exercised on a developer PC without an Android device. It
//! deliberately speaks only the wire format: no MediaCodec, no surface.

use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use crate::protocol::{
    CODEC_H264, CODEC_HEVC, Hello, HelloReply, HelloStatus, Message, ReceiverStats,
    read_hello_reply, read_message, write_message,
};
use crate::sink::EncodedFrame;

#[derive(Debug)]
pub struct FakeReceiver {
    stream: TcpStream,
    pub reply: HelloReply,
}

impl FakeReceiver {
    pub fn connect(address: SocketAddr, token: impl Into<String>) -> Result<Self, String> {
        Self::connect_hello(address, Hello::new(token, 1920, 1080, 60))
    }

    pub fn connect_hello(address: SocketAddr, hello: Hello) -> Result<Self, String> {
        let mut stream =
            TcpStream::connect(address).map_err(|error| format!("connect {address}: {error}"))?;
        stream
            .set_nodelay(true)
            .map_err(|error| format!("nodelay: {error}"))?;
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(|error| format!("read timeout: {error}"))?;
        let bytes = hello.encode().map_err(|error| error.to_string())?;
        use std::io::Write;
        stream
            .write_all(&bytes)
            .map_err(|error| format!("send hello: {error}"))?;
        let reply = read_hello_reply(&mut stream).map_err(|error| error.to_string())?;
        if reply.status != HelloStatus::Ok {
            return Err(format!("the sender rejected the hello: {:?}", reply.status));
        }
        if reply.codec != CODEC_H264 && reply.codec != CODEC_HEVC {
            return Err(format!(
                "the sender chose an unknown codec {:#04x}",
                reply.codec
            ));
        }
        Ok(Self { stream, reply })
    }

    /// Blocking read. `None` means the sender closed the connection.
    pub fn read(&mut self) -> Result<Option<Message>, String> {
        read_message(&mut self.stream).map_err(|error| error.to_string())
    }

    /// Read past control messages until a video frame arrives.
    pub fn read_video(&mut self) -> Result<EncodedFrame, String> {
        loop {
            match self.read()? {
                Some(Message::Video {
                    pts_us,
                    keyframe,
                    payload,
                    ..
                }) => {
                    return Ok(EncodedFrame {
                        pts_us,
                        keyframe,
                        payload,
                    });
                }
                Some(_) => continue,
                None => return Err("the sender closed the connection".into()),
            }
        }
    }

    pub fn send_stats(&mut self, stats: ReceiverStats) -> Result<(), String> {
        write_message(&mut self.stream, &Message::Stats(stats))
            .map_err(|error| format!("send stats: {error}"))
    }

    pub fn request_idr(&mut self) -> Result<(), String> {
        write_message(&mut self.stream, &Message::IdrRequest)
            .map_err(|error| format!("send IDR request: {error}"))
    }

    pub fn send_bye(&mut self) -> Result<(), String> {
        write_message(&mut self.stream, &Message::Bye).map_err(|error| format!("send bye: {error}"))
    }

    pub fn set_read_timeout(&mut self, timeout: Duration) -> Result<(), String> {
        self.stream
            .set_read_timeout(Some(timeout))
            .map_err(|error| format!("read timeout: {error}"))
    }
}
