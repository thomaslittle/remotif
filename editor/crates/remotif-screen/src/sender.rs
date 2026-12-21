//! The PC-side TCP sender.
//!
//! One TV is served at a time. The media thread only ever publishes one frame
//! into a latest-frame slot, so a slow socket can never grow an unbounded
//! queue. If a pending reference would be lost, its dependent deltas are
//! suppressed until a fresh keyframe. A new connection also waits for a
//! keyframe rather than sending undecodable deltas. A write that cannot finish inside 250 milliseconds is
//! treated as a broken connection; the next TV connection receives a forced
//! IDR.

use std::io;
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::protocol::{
    HEADER_BYTES, Hello, HelloReply, HelloStatus, Message, PROTOCOL_VERSION, ReadOutcome,
    ReceiverStats, read_message_idle, write_hello_reply, write_message,
};
use crate::sink::{EncodedFrame, EncodedSink, SubmitOutcome};

const WRITE_TIMEOUT: Duration = Duration::from_millis(250);
const READ_TIMEOUT: Duration = Duration::from_millis(250);
const ACCEPT_POLL: Duration = Duration::from_millis(20);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(3);
const IDLE_SLEEP: Duration = Duration::from_millis(2);

#[derive(Clone, Debug, Default)]
pub struct LinkSnapshot {
    pub connected: bool,
    pub connects: u64,
    pub frames_sent: u64,
    pub keyframes_sent: u64,
    pub bytes_sent: u64,
    pub frames_dropped: u64,
    pub idr_requests: u64,
    pub bye_received: bool,
    pub last_stats: Option<ReceiverStats>,
    pub last_error: Option<String>,
}

struct LinkState {
    connected: AtomicBool,
    connects: AtomicU64,
    frames_sent: AtomicU64,
    keyframes_sent: AtomicU64,
    bytes_sent: AtomicU64,
    frames_dropped: AtomicU64,
    idr_requests: AtomicU64,
    bye_received: AtomicBool,
    force_idr: AtomicBool,
    /// Millis of the last keyframe request caused by a dropped frame.
    last_keyframe_request: AtomicU64,
    last_stats: Mutex<Option<ReceiverStats>>,
    last_error: Mutex<Option<String>>,
}

impl Default for LinkState {
    fn default() -> Self {
        Self {
            connected: AtomicBool::new(false),
            connects: AtomicU64::new(0),
            frames_sent: AtomicU64::new(0),
            keyframes_sent: AtomicU64::new(0),
            bytes_sent: AtomicU64::new(0),
            frames_dropped: AtomicU64::new(0),
            idr_requests: AtomicU64::new(0),
            bye_received: AtomicBool::new(false),
            force_idr: AtomicBool::new(false),
            last_keyframe_request: AtomicU64::new(0),
            last_stats: Mutex::new(None),
            last_error: Mutex::new(None),
        }
    }
}

impl LinkState {
    fn set_error(&self, error: impl Into<String>) {
        *self
            .last_error
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(error.into());
    }

    fn request_keyframe(&self) {
        self.force_idr.store(true, Ordering::Release);
    }

    fn take_keyframe_request(&self) -> bool {
        self.force_idr.swap(false, Ordering::AcqRel)
    }

    fn snapshot(&self) -> LinkSnapshot {
        LinkSnapshot {
            connected: self.connected.load(Ordering::Acquire),
            connects: self.connects.load(Ordering::Acquire),
            frames_sent: self.frames_sent.load(Ordering::Acquire),
            keyframes_sent: self.keyframes_sent.load(Ordering::Acquire),
            bytes_sent: self.bytes_sent.load(Ordering::Acquire),
            frames_dropped: self.frames_dropped.load(Ordering::Acquire),
            idr_requests: self.idr_requests.load(Ordering::Acquire),
            bye_received: self.bye_received.load(Ordering::Acquire),
            last_stats: *self
                .last_stats
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            last_error: self
                .last_error
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone(),
        }
    }
}

#[derive(Default)]
struct SlotInner {
    frame: Option<EncodedFrame>,
    awaiting_keyframe: bool,
    dropped: u64,
}

/// The single in-flight frame described by the plan.
#[derive(Default)]
struct LatestSlot {
    inner: Mutex<SlotInner>,
}

impl LatestSlot {
    fn put(&self, frame: EncodedFrame) -> SubmitOutcome {
        let mut slot = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if slot.awaiting_keyframe && !frame.keyframe {
            slot.dropped += 1;
            return SubmitOutcome {
                accepted: false,
                dropped: true,
            };
        }
        if slot.frame.is_some() && !frame.keyframe {
            slot.frame = None;
            slot.awaiting_keyframe = true;
            slot.dropped += 1;
            return SubmitOutcome {
                accepted: false,
                dropped: true,
            };
        }
        if frame.keyframe {
            slot.awaiting_keyframe = false;
        }
        let replaced = slot.frame.replace(frame).is_some();
        if replaced {
            slot.dropped += 1;
        }
        SubmitOutcome {
            accepted: true,
            dropped: replaced,
        }
    }

    fn take(&self) -> Option<EncodedFrame> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .frame
            .take()
    }

    #[cfg(test)]
    fn dropped(&self) -> u64 {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .dropped
    }

    fn on_connected(&self) {
        let mut slot = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        slot.frame = None;
        slot.awaiting_keyframe = true;
    }

    fn on_disconnected(&self) {
        let mut slot = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        slot.frame = None;
        slot.awaiting_keyframe = true;
    }
}

/// A listener that serves one TV at a time with a one-session token.
pub struct StreamServer {
    local_addr: SocketAddr,
    state: Arc<LinkState>,
    slot: Arc<LatestSlot>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl StreamServer {
    pub fn bind(port: u16, token: impl Into<String>) -> io::Result<Self> {
        Self::bind_with_format(port, token, crate::protocol::CODEC_H264, (1920, 1080), 60)
    }

    pub fn bind_with_format(
        port: u16,
        token: impl Into<String>,
        codec: u8,
        size: (u32, u32),
        fps: u8,
    ) -> io::Result<Self> {
        Self::bind_on(
            "0.0.0.0",
            port,
            token,
            HelloReply::ok(codec, size.0, size.1, fps),
        )
    }

    /// Loopback only, for tests: no firewall prompt and no LAN listener.
    pub fn bind_loopback(port: u16, token: impl Into<String>) -> io::Result<Self> {
        Self::bind_on(
            "127.0.0.1",
            port,
            token,
            HelloReply::ok(crate::protocol::CODEC_H264, 1920, 1080, 60),
        )
    }

    fn bind_on(
        address: &str,
        port: u16,
        token: impl Into<String>,
        format: HelloReply,
    ) -> io::Result<Self> {
        let listener = TcpListener::bind((address, port))?;
        listener.set_nonblocking(true)?;
        let bound = listener.local_addr()?;
        // A server bound to every interface cannot be dialled at 0.0.0.0.
        let local_addr = if bound.ip().is_unspecified() {
            SocketAddr::from(([127, 0, 0, 1], bound.port()))
        } else {
            bound
        };
        let token: Arc<str> = Arc::from(token.into());
        if !(crate::protocol::MIN_TOKEN_BYTES..=crate::protocol::MAX_TOKEN_BYTES)
            .contains(&token.len())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "session token must be {}..={} bytes",
                    crate::protocol::MIN_TOKEN_BYTES,
                    crate::protocol::MAX_TOKEN_BYTES
                ),
            ));
        }
        let state = Arc::new(LinkState::default());
        let slot = Arc::new(LatestSlot::default());
        let stop = Arc::new(AtomicBool::new(false));

        let thread_state = Arc::clone(&state);
        let thread_slot = Arc::clone(&slot);
        let thread_stop = Arc::clone(&stop);
        let thread = thread::Builder::new()
            .name("remotif-screen-server".into())
            .spawn(move || {
                let _ = crate::panic_containment::run("screen-sender", || {
                    serve(
                        listener,
                        token,
                        format,
                        thread_state,
                        thread_slot,
                        thread_stop,
                    )
                });
            })?;

        Ok(Self {
            local_addr,
            state,
            slot,
            stop,
            thread: Some(thread),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn submit(&self, frame: EncodedFrame) -> SubmitOutcome {
        let outcome = self.slot.put(frame);
        if outcome.dropped {
            self.state.frames_dropped.fetch_add(1, Ordering::AcqRel);
            // The dropped frame was never sent, and the next delta frame was
            // predicted from it, so the TV shows that corruption until the next
            // keyframe. Only ask while a TV is actually reading: with nobody
            // connected every frame replaces the last one, and asking each time
            // makes the encoder produce nothing but keyframes. Ask at most four
            // times a second so a slow decoder cannot cause a keyframe storm.
            if self.state.connected.load(Ordering::Acquire) {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_millis() as u64)
                    .unwrap_or_default();
                let last = self.state.last_keyframe_request.load(Ordering::Acquire);
                if now.saturating_sub(last) >= 250 {
                    self.state
                        .last_keyframe_request
                        .store(now, Ordering::Release);
                    self.state.request_keyframe();
                }
            }
        }
        outcome
    }

    pub fn snapshot(&self) -> LinkSnapshot {
        self.state.snapshot()
    }

    /// True once per keyframe request from the TV or a fresh connection.
    pub fn take_keyframe_request(&self) -> bool {
        self.state.take_keyframe_request()
    }

    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.stop)
    }
}

impl Drop for StreamServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Adapter from the media pipeline to the socket.
pub struct NetworkSink {
    server: Arc<StreamServer>,
}

impl NetworkSink {
    pub fn new(server: Arc<StreamServer>) -> Self {
        Self { server }
    }
}

impl EncodedSink for NetworkSink {
    fn ready_to_encode(&self) -> bool {
        self.server.state.connected.load(Ordering::Acquire)
            && self
                .server
                .slot
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .frame
                .is_none()
    }

    fn submit(&self, frame: EncodedFrame) -> SubmitOutcome {
        // Encoder output may arrive in a batch. Wait for the bounded network
        // slot rather than losing a reference frame from that batch.
        while self.server.state.connected.load(Ordering::Acquire)
            && !self.server.stop.load(Ordering::Acquire)
            && self
                .server
                .slot
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .frame
                .is_some()
        {
            thread::sleep(IDLE_SLEEP);
        }
        self.server.submit(frame)
    }

    fn wants_keyframe(&self) -> bool {
        self.server.take_keyframe_request()
    }
}

fn serve(
    listener: TcpListener,
    token: Arc<str>,
    format: HelloReply,
    state: Arc<LinkState>,
    slot: Arc<LatestSlot>,
    stop: Arc<AtomicBool>,
) {
    while !stop.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _peer)) => {
                if let Err(error) = serve_connection(stream, &token, format, &state, &slot, &stop) {
                    state.set_error(error);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(ACCEPT_POLL);
            }
            Err(error) => {
                state.set_error(format!("accept: {error}"));
                thread::sleep(ACCEPT_POLL);
            }
        }
    }
}

fn serve_connection(
    stream: TcpStream,
    token: &str,
    format: HelloReply,
    state: &Arc<LinkState>,
    slot: &Arc<LatestSlot>,
    stop: &Arc<AtomicBool>,
) -> Result<(), String> {
    // Windows accepted sockets can inherit the non-blocking listener's mode.
    // The handshake must wait for the TV's hello, so force blocking and use
    // read/write timeouts for every bounded wait below.
    stream
        .set_nonblocking(false)
        .map_err(|error| format!("make the screen connection blocking: {error}"))?;
    stream
        .set_nodelay(true)
        .map_err(|error| error.to_string())?;
    stream
        .set_read_timeout(Some(HANDSHAKE_TIMEOUT))
        .map_err(|error| error.to_string())?;
    let mut handshake = stream
        .try_clone()
        .map_err(|error| format!("clone the handshake socket: {error}"))?;
    let hello = match Hello::read(&mut handshake) {
        Ok(hello) => hello,
        Err(crate::protocol::ProtocolError::UnsupportedVersion(version)) => {
            let _ = write_hello_reply(
                &mut handshake,
                &HelloReply {
                    status: HelloStatus::UnsupportedVersion,
                    ..format
                },
            );
            return Err(format!(
                "TV protocol version {version} is not supported (PC is {PROTOCOL_VERSION})"
            ));
        }
        Err(error) => {
            let _ = write_hello_reply(
                &mut handshake,
                &HelloReply {
                    status: HelloStatus::BadRequest,
                    ..format
                },
            );
            return Err(format!("screen handshake: {error}"));
        }
    };
    if hello.token != token {
        let _ = write_hello_reply(
            &mut handshake,
            &HelloReply {
                status: HelloStatus::BadToken,
                ..format
            },
        );
        return Err("the TV sent a different session token".into());
    }
    write_hello_reply(&mut handshake, &format)
        .map_err(|error| format!("screen handshake reply: {error}"))?;

    stream
        .set_write_timeout(Some(WRITE_TIMEOUT))
        .map_err(|error| error.to_string())?;
    stream
        .set_read_timeout(Some(READ_TIMEOUT))
        .map_err(|error| error.to_string())?;

    state.connected.store(true, Ordering::Release);
    state.connects.fetch_add(1, Ordering::AcqRel);
    state.bye_received.store(false, Ordering::Release);
    *state
        .last_stats
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    slot.on_connected();
    // A decoder joining here, and any decoder that just lost sync, can only
    // start from an IDR.
    state.request_keyframe();

    let closed = Arc::new(AtomicBool::new(false));
    let reader_stream = stream
        .try_clone()
        .map_err(|error| format!("clone the control socket: {error}"))?;
    let reader_state = Arc::clone(state);
    let reader_closed = Arc::clone(&closed);
    let reader_stop = Arc::clone(stop);
    let reader = thread::Builder::new()
        .name("remotif-screen-control".into())
        .spawn(move || {
            let mut reader_stream = reader_stream;
            loop {
                if reader_closed.load(Ordering::Acquire) || reader_stop.load(Ordering::Acquire) {
                    break;
                }
                match read_message_idle(&mut reader_stream) {
                    Ok(ReadOutcome::Message(Message::Stats(stats))) => {
                        *reader_state
                            .last_stats
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(stats);
                    }
                    Ok(ReadOutcome::Message(Message::IdrRequest)) => {
                        reader_state.idr_requests.fetch_add(1, Ordering::AcqRel);
                        reader_state.request_keyframe();
                    }
                    Ok(ReadOutcome::Message(Message::Bye)) => {
                        reader_state.bye_received.store(true, Ordering::Release);
                        break;
                    }
                    // A TV has no business sending video this way.
                    Ok(ReadOutcome::Message(Message::Video { .. })) => {}
                    Ok(ReadOutcome::Idle) => {}
                    Ok(ReadOutcome::Eof) | Err(_) => break,
                }
            }
            reader_closed.store(true, Ordering::Release);
        })
        .map_err(|error| format!("start the control reader: {error}"))?;

    let mut stream = stream;
    while !closed.load(Ordering::Acquire) && !stop.load(Ordering::Acquire) {
        let Some(frame) = slot.take() else {
            thread::sleep(IDLE_SLEEP);
            continue;
        };
        let message = Message::Video {
            pts_us: frame.pts_us,
            keyframe: frame.keyframe,
            codec: format.codec,
            payload: frame.payload,
        };
        match write_message(&mut stream, &message) {
            Ok(()) => {
                let payload_bytes = match &message {
                    Message::Video { payload, .. } => payload.len(),
                    _ => 0,
                };
                state.frames_sent.fetch_add(1, Ordering::AcqRel);
                state
                    .bytes_sent
                    .fetch_add((HEADER_BYTES + payload_bytes) as u64, Ordering::AcqRel);
                if frame.keyframe {
                    state.keyframes_sent.fetch_add(1, Ordering::AcqRel);
                }
            }
            Err(error) => {
                state.set_error(format!("send to the TV: {error}"));
                break;
            }
        }
    }

    closed.store(true, Ordering::Release);
    let _ = stream.shutdown(Shutdown::Both);
    drop(stream);
    let _ = reader.join();
    state.connected.store(false, Ordering::Release);
    slot.on_disconnected();
    state.request_keyframe();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_receiver::FakeReceiver;
    use std::time::Instant;

    fn keyframe(pts_us: u64, tag: u8) -> EncodedFrame {
        EncodedFrame {
            pts_us,
            keyframe: true,
            payload: vec![0, 0, 0, 1, 0x65, tag],
        }
    }

    fn delta(pts_us: u64, tag: u8) -> EncodedFrame {
        EncodedFrame {
            pts_us,
            keyframe: false,
            payload: vec![0, 0, 0, 1, 0x41, tag],
        }
    }

    fn wait_for(mut condition: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if condition() {
                return true;
            }
            thread::sleep(Duration::from_millis(2));
        }
        false
    }

    #[test]
    fn receiver_ui_size_does_not_override_the_source_format() {
        let server = StreamServer::bind_on(
            "127.0.0.1",
            0,
            "session-token-1234",
            HelloReply::ok(crate::protocol::CODEC_HEVC, 3840, 2160, 60),
        )
        .unwrap();
        // FakeReceiver advertises its 1080p UI, just like the real TV.
        let receiver = FakeReceiver::connect(server.local_addr(), "session-token-1234").unwrap();
        assert_eq!(
            (
                receiver.reply.width,
                receiver.reply.height,
                receiver.reply.fps
            ),
            (3840, 2160, 60)
        );
        assert_eq!(receiver.reply.codec, crate::protocol::CODEC_HEVC);
    }

    #[test]
    fn replacing_a_reference_waits_for_a_new_keyframe() {
        let slot = LatestSlot::default();
        slot.put(keyframe(1, 1));
        slot.take();
        slot.put(delta(2, 2));
        assert!(!slot.put(delta(3, 3)).accepted);
        assert!(slot.take().is_none());
        assert!(!slot.put(delta(4, 4)).accepted);
        assert!(slot.put(keyframe(5, 5)).accepted);
        assert!(slot.take().unwrap().keyframe);
    }

    #[test]
    fn the_slot_holds_exactly_one_frame() {
        let slot = LatestSlot::default();
        slot.on_connected();
        assert!(slot.put(keyframe(1, 1)).accepted);
        slot.take();
        assert!(slot.put(delta(2, 2)).accepted);
        let taken = slot.take().expect("one frame");
        assert_eq!(taken.pts_us, 2);
        assert!(slot.take().is_none());
        assert_eq!(slot.dropped(), 0);
    }

    #[test]
    fn while_a_keyframe_is_awaited_only_keyframes_are_kept() {
        let slot = LatestSlot::default();
        slot.on_connected();
        assert!(!slot.put(delta(1, 1)).accepted);
        assert!(slot.put(keyframe(2, 2)).accepted);
        slot.take();
        assert!(slot.put(delta(3, 3)).accepted);
        assert_eq!(slot.take().expect("newest").pts_us, 3);
    }

    #[test]
    fn a_client_that_pauses_before_its_hello_still_connects() {
        use std::io::Write;
        use std::net::TcpStream;

        let server = StreamServer::bind_loopback(0, "session-token-1234").expect("bind");
        let mut stream = TcpStream::connect(server.local_addr()).expect("connect");
        // The listener is non-blocking. A TV can connect before its Hello is
        // written; the sender must wait rather than reject it.
        thread::sleep(Duration::from_millis(100));
        stream
            .write_all(
                &Hello::new("session-token-1234", 1920, 1080, 60)
                    .encode()
                    .unwrap(),
            )
            .expect("hello");
        let reply = crate::protocol::read_hello_reply(&mut stream).expect("reply");
        assert_eq!(reply.status, HelloStatus::Ok);
        assert!(wait_for(|| server.snapshot().connected));
    }

    #[test]
    fn a_short_session_token_is_refused() {
        let error = StreamServer::bind_loopback(0, "short")
            .err()
            .expect("token must be long enough");
        assert!(error.to_string().contains("token"), "{error}");
    }

    #[test]
    fn a_wrong_token_is_rejected_and_the_right_one_connects() {
        let server = StreamServer::bind_loopback(0, "session-token-1234").expect("bind");
        let address = server.local_addr();
        let error = FakeReceiver::connect(address, "wrong-token-0000").expect_err("rejected");
        assert!(error.to_lowercase().contains("token"), "{error}");
        let _receiver = FakeReceiver::connect(address, "session-token-1234").expect("accepted");
        assert!(wait_for(|| server.snapshot().connected));
    }

    #[test]
    fn frames_arrive_in_order_with_the_keyframe_flag_intact() {
        let server = StreamServer::bind_loopback(0, "session-token-1234").expect("bind");
        let mut receiver =
            FakeReceiver::connect(server.local_addr(), "session-token-1234").expect("connect");
        assert!(wait_for(|| server.snapshot().connected));
        assert!(server.submit(keyframe(11, 1)).accepted);
        assert!(wait_for(|| server.snapshot().frames_sent >= 1));
        assert!(server.submit(delta(22, 2)).accepted);
        assert!(wait_for(|| server.snapshot().frames_sent >= 2));

        let first = receiver.read_video().expect("first frame");
        assert_eq!(first.pts_us, 11);
        assert!(first.keyframe);
        let second = receiver.read_video().expect("second frame");
        assert_eq!(second.pts_us, 22);
        assert!(!second.keyframe);
        assert_eq!(server.snapshot().keyframes_sent, 1);
    }

    #[test]
    fn reconnecting_needs_a_fresh_keyframe_before_deltas() {
        let server = StreamServer::bind_loopback(0, "session-token-1234").expect("bind");
        let address = server.local_addr();
        let mut first =
            FakeReceiver::connect(address, "session-token-1234").expect("first connect");
        assert!(wait_for(|| server.snapshot().connected));
        assert!(server.submit(keyframe(1, 1)).accepted);
        assert!(wait_for(|| server.snapshot().frames_sent >= 1));
        first.send_bye().expect("bye");
        assert!(wait_for(|| !server.snapshot().connected));

        let mut second =
            FakeReceiver::connect(address, "session-token-1234").expect("second connect");
        assert!(wait_for(|| server.snapshot().connected));
        assert!(server.take_keyframe_request(), "a reconnect forces an IDR");
        assert!(!server.submit(delta(2, 2)).accepted);
        assert!(server.submit(keyframe(3, 3)).accepted);
        let frame = second.read_video().expect("keyframe");
        assert_eq!(frame.pts_us, 3);
        assert!(frame.keyframe);
    }

    #[test]
    fn an_idr_request_from_the_tv_becomes_a_keyframe_request() {
        let server = StreamServer::bind_loopback(0, "session-token-1234").expect("bind");
        let mut receiver =
            FakeReceiver::connect(server.local_addr(), "session-token-1234").expect("connect");
        assert!(wait_for(|| server.snapshot().connected));
        let _ = server.take_keyframe_request();
        receiver.request_idr().expect("request");
        assert!(wait_for(|| server.snapshot().idr_requests >= 1));
        assert!(wait_for(|| server.take_keyframe_request()));
    }

    #[test]
    fn stats_from_the_tv_reach_the_link_snapshot() {
        let server = StreamServer::bind_loopback(0, "session-token-1234").expect("bind");
        let mut receiver =
            FakeReceiver::connect(server.local_addr(), "session-token-1234").expect("connect");
        assert!(wait_for(|| server.snapshot().connected));
        receiver
            .send_stats(ReceiverStats {
                fps: 60,
                decode_ms_p50: 6,
                queue_depth: 1,
            })
            .expect("stats");
        assert!(wait_for(|| server.snapshot().last_stats.is_some()));
        assert_eq!(
            server.snapshot().last_stats.unwrap(),
            ReceiverStats {
                fps: 60,
                decode_ms_p50: 6,
                queue_depth: 1,
            }
        );
    }
}
