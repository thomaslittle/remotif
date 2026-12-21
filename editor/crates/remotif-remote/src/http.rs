//! Shared bounded HTTP framing extracted from tvctl loopback MCP. No router/authority here.
use serde_json::{Value, json};
use std::io;
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::TcpStream,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
const MAX_HEADERS: usize = 16 * 1024;
const MAX_MESSAGE: usize = 64 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
pub struct Request {
    pub method: String,
    pub path: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

pub type HttpError = (u16, &'static str);

fn read_chunk(
    stream: &mut TcpStream,
    bytes: &mut [u8],
    deadline: Instant,
    running: &AtomicBool,
) -> Result<usize, HttpError> {
    loop {
        if !running.load(Ordering::Acquire) {
            return Err((503, "MCP host closed."));
        }
        if Instant::now() >= deadline {
            return Err((408, "Request timed out."));
        }
        match stream.read(bytes) {
            Ok(0) => return Err((400, "Incomplete HTTP request.")),
            Ok(size) => return Ok(size),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) => {}
            Err(_) => return Err((400, "Cannot read HTTP request.")),
        }
    }
}

pub fn read_request(stream: &mut TcpStream, running: &AtomicBool) -> Result<Request, HttpError> {
    read_request_limited(stream, running, MAX_MESSAGE)
}
pub fn read_request_limited(
    stream: &mut TcpStream,
    running: &AtomicBool,
    max_message: usize,
) -> Result<Request, HttpError> {
    let deadline = Instant::now() + REQUEST_TIMEOUT;
    let mut bytes = Vec::with_capacity(4096);
    let header_end = loop {
        if let Some(index) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break index + 4;
        }
        if bytes.len() >= MAX_HEADERS {
            return Err((431, "HTTP headers exceed 16 KiB."));
        }
        let mut chunk = [0u8; 1024];
        let limit = chunk.len().min(MAX_HEADERS - bytes.len());
        let size = read_chunk(stream, &mut chunk[..limit], deadline, running)?;
        bytes.extend_from_slice(&chunk[..size]);
    };
    let head = std::str::from_utf8(&bytes[..header_end - 4])
        .map_err(|_| (400, "Invalid HTTP headers."))?;
    let mut lines = head.split("\r\n");
    let mut start = lines.next().unwrap_or("").split(' ');
    let method = start.next().unwrap_or("").to_owned();
    let path = start.next().unwrap_or("").to_owned();
    if !matches!(start.next(), Some("HTTP/1.1"))
        || start.next().is_some()
        || method.is_empty()
        || !method.bytes().all(|byte| byte.is_ascii_uppercase())
        || path.is_empty()
        || path.bytes().any(|byte| byte <= b' ' || byte >= 127)
    {
        return Err((400, "Expected a valid HTTP/1.1 request."));
    }
    let mut headers = BTreeMap::new();
    for (index, line) in lines.enumerate() {
        if index >= 64 {
            return Err((431, "Too many HTTP headers."));
        }
        let (name, value) = line.split_once(':').ok_or((400, "Invalid HTTP header."))?;
        if name.is_empty()
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
            || value
                .bytes()
                .any(|byte| (byte < b' ' && byte != b'\t') || byte >= 127)
        {
            return Err((400, "Invalid HTTP header."));
        }
        // Repeated framing or security headers are never combined or interpreted differently.
        if headers
            .insert(name.to_ascii_lowercase(), value.trim().to_owned())
            .is_some()
        {
            return Err((400, "Duplicate HTTP headers are not supported."));
        }
    }
    if headers.contains_key("transfer-encoding") {
        return Err((400, "Transfer-Encoding is not supported."));
    }
    if headers.contains_key("expect") {
        return Err((417, "Expect is not supported."));
    }
    let length = match headers.get("content-length") {
        Some(value) if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) => {
            value
                .parse::<usize>()
                .map_err(|_| (413, "Request exceeds 64 KiB."))?
        }
        Some(_) => return Err((400, "Invalid Content-Length.")),
        None if method == "POST" => return Err((411, "Content-Length is required.")),
        None => 0,
    };
    if length > max_message.min(256 * 1024) {
        return Err((413, "Request exceeds 64 KiB."));
    }
    if bytes.len() - header_end > length {
        return Err((400, "Unexpected bytes after HTTP body."));
    }
    let mut body = bytes.split_off(header_end);
    while body.len() < length {
        let mut chunk = [0u8; 4096];
        let limit = chunk.len().min(length - body.len());
        let size = read_chunk(stream, &mut chunk[..limit], deadline, running)?;
        body.extend_from_slice(&chunk[..size]);
    }
    Ok(Request {
        method,
        path,
        headers,
        body,
    })
}

pub fn authenticated(header: Option<&String>, token: &str) -> bool {
    let Some(candidate) = header.and_then(|value| value.strip_prefix("Bearer ")) else {
        return false;
    };
    if candidate.len() != token.len() {
        return false;
    }
    candidate
        .bytes()
        .zip(token.bytes())
        .fold(0u8, |difference, (a, b)| difference | (a ^ b))
        == 0
}

pub struct Response {
    status: u16,
    body: Vec<u8>,
    session: Option<String>,
    headers: Vec<(String, String)>,
    content_type: &'static str,
}
impl Response {
    pub fn json(status: u16, value: Value) -> Self {
        Self {
            status,
            body: value.to_string().into_bytes(),
            session: None,
            headers: Vec::new(),
            content_type: "application/json",
        }
    }
    pub fn error(status: u16, message: &'static str) -> Self {
        Self::json(status, json!({"error":message}))
    }
    pub fn empty(status: u16) -> Self {
        Self {
            status,
            body: Vec::new(),
            session: None,
            headers: Vec::new(),
            content_type: "application/json",
        }
    }
    pub fn session(mut self, id: String) -> Self {
        self.session = Some(id);
        self
    }
    pub fn header(mut self, name: &str, value: &str) -> Self {
        assert!(
            name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && !value.contains(['\r', '\n'])
        );
        self.headers.push((name.into(), value.into()));
        self
    }
    pub fn html(status: u16, body: String) -> Self {
        let mut r = Self::empty(status);
        r.body = body.into_bytes();
        r.content_type = "text/html; charset=utf-8";
        r
    }
    pub fn write(self, stream: &mut TcpStream) -> io::Result<()> {
        let reason = match self.status {
            200 => "OK",
            202 => "Accepted",
            204 => "No Content",
            303 => "See Other",
            400 => "Bad Request",
            401 => "Unauthorized",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            406 => "Not Acceptable",
            408 => "Request Timeout",
            411 => "Length Required",
            413 => "Content Too Large",
            415 => "Unsupported Media Type",
            417 => "Expectation Failed",
            429 => "Too Many Requests",
            431 => "Request Header Fields Too Large",
            503 => "Service Unavailable",
            _ => "Internal Server Error",
        };
        write!(
            stream,
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n",
            self.status,
            reason,
            self.content_type,
            self.body.len()
        )?;
        if self.status == 405 {
            write!(stream, "Allow: POST, DELETE\r\n")?;
        }
        if self.status == 401
            && !self
                .headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("WWW-Authenticate"))
        {
            write!(stream, "WWW-Authenticate: Bearer\r\n")?;
        }
        for (name, value) in self.headers {
            write!(stream, "{name}: {value}\r\n")?;
        }
        if let Some(id) = self.session {
            write!(
                stream,
                "Mcp-Session-Id: {id}\r\nMCP-Protocol-Version: {}\r\n",
                "2025-06-18"
            )?;
        }
        stream.write_all(b"\r\n")?;
        stream.write_all(&self.body)?;
        stream.flush()
    }
}
