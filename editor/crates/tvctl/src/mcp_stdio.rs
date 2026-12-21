//! Production MCP stdio framing. Stdout is exclusively newline-delimited JSON-RPC.
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

/// The same bounded loop serves tvctl's native inbox and AFTERLIGHT's coordinator.
/// `None` is the one-second maintenance heartbeat; it must not initiate a TV write.
pub fn serve(
    dispatch: impl FnMut(Option<&Value>) -> Result<Option<Value>, String>,
) -> Result<(), String> { serve_with_limit(tvadb::agent::MAX_MESSAGE,dispatch) }
pub fn serve_with_limit(max_bytes:usize, mut dispatch:impl FnMut(Option<&Value>)->Result<Option<Value>,String>) -> Result<(),String> {
    let (send, receive) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        loop {
            let mut line = Vec::new();
            let result = std::io::Read::take(&mut input, (max_bytes + 1) as u64)
                .read_until(b'\n', &mut line);
            match result {
                Ok(0) => break,
                Ok(_) if line.len() <= max_bytes => {
                    if send.send(Ok(line)).is_err() {
                        break;
                    }
                }
                _ => {
                    let _ = send.send(Err("MCP input exceeds the configured byte limit or could not be read."));
                    break;
                }
            }
        }
    });
    let mut output = io::stdout().lock();
    let mut heartbeat = Instant::now();
    loop {
        if heartbeat.elapsed() >= Duration::from_secs(1) {
            if let Some(notification)=dispatch(None)? {
                writeln!(output,"{notification}").and_then(|_|output.flush()).map_err(|e|e.to_string())?;
            }
            heartbeat = Instant::now();
        }
        let line = match receive.recv_timeout(Duration::from_secs(1)) {
            Ok(Ok(line)) => line,
            Ok(Err(error)) => return Err(error.into()),
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                if let Some(notification)=dispatch(None)? {
                    writeln!(output,"{notification}").and_then(|_|output.flush()).map_err(|e|e.to_string())?;
                }
                continue;
            }
        };
        let response = match serde_json::from_slice::<Value>(&line) {
            Ok(request) => dispatch(Some(&request))?,
            Err(_) => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Invalid JSON"}}),
            ),
        };
        if let Some(response) = response {
            writeln!(output, "{response}")
                .and_then(|_| output.flush())
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
