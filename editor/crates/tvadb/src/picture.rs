//! Sony BRAVIA picture settings over the TV's own REST API (`/sony/video`).
//!
//! A second-monitor stream is materially smoother in the TV's Game picture mode:
//! measured on a BRAVIA 4K VH2, decoder latency fell from 37-67 ms to 18-22 ms
//! and the mirror went from ~53 fps to a sustained 60. This module reads the
//! current picture settings, applies the low-latency profile, and puts the TV
//! back.
//!
//! Two facts drive the design:
//!
//! - Writing `pictureMode` applies that mode's whole preset in the same call
//!   (standard -> game changed brightness, colour, sharpness and colour
//!   temperature on the test TV). A restore therefore replays every saved
//!   target after the mode, and never just the mode.
//! - Writes need the TV's Pre-Shared Key. Reads do not. The TV rejects an
//!   unauthenticated write with `403` and an `auth_url`, including when the
//!   request comes from the TV itself over loopback.
//!
//! Only the targets this API exposes can be managed: picture mode, brightness,
//! contrast, colour, hue, sharpness, colour temperature, colour space, HDR mode,
//! local dimming and the light sensor. Motion interpolation, ALLM, VRR and input
//! lag are native-menu only.

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

/// The service that owns picture quality. `/sony/avContent` answers error 12.
pub const SERVICE: &str = "/sony/video";
/// A picture-settings response is ~2 KB; anything past this is not one.
pub const MAX_RESPONSE: usize = 64 * 1024;
/// The mode a second monitor wants.
pub const LOW_LATENCY_MODE: &str = "game";

/// One picture target as the TV reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub target: String,
    pub value: String,
    /// False for entries this TV lists but will not change (`autoPictureMode`
    /// and `xtendedDynamicRange` on the VH2). They are never written back.
    pub available: bool,
}

/// Every picture value the TV reported, in the TV's own order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub settings: Vec<Setting>,
}

impl Snapshot {
    /// The current value of one target.
    pub fn value(&self, target: &str) -> Option<&str> {
        self.settings
            .iter()
            .find(|s| s.target == target)
            .map(|s| s.value.as_str())
    }

    /// Whether the TV is already in the low-latency mode.
    pub fn in_low_latency_mode(&self) -> bool {
        self.value("pictureMode") == Some(LOW_LATENCY_MODE)
    }

    /// Writable settings in the order they must be written: the picture mode
    /// first because it rewrites the preset, then everything else.
    fn write_order(&self) -> Vec<&Setting> {
        let mut order: Vec<&Setting> = self.settings.iter().filter(|s| s.available).collect();
        order.sort_by_key(|s| s.target != "pictureMode");
        order
    }
}

/// A host as `address` or `address:port`, without a scheme or trailing slash.
fn plain_address(address: &str) -> String {
    address
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches('/')
        .to_owned()
}

/// A blocking client for one TV. `address` is `host` or `host:port`.
#[derive(Clone, Debug)]
pub struct Client {
    address: String,
    psk: Option<String>,
    timeout: Duration,
}

impl Client {
    pub fn new(address: impl Into<String>, psk: Option<String>) -> Self {
        let address = plain_address(&address.into());
        Self {
            address,
            psk: psk.filter(|k| !k.trim().is_empty()),
            timeout: Duration::from_secs(3),
        }
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    pub fn has_psk(&self) -> bool {
        self.psk.is_some()
    }

    /// Every picture setting the TV reports. No PSK needed.
    pub fn read(&self) -> Result<Snapshot, String> {
        let body = json!({
            "method": "getPictureQualitySettings",
            "id": 1,
            "params": [{"target": ""}],
            "version": "1.0",
        });
        let reply = self.post(&body)?;
        let settings = reply
            .get("result")
            .and_then(|r| r.get(0))
            .and_then(|r| r.as_array())
            .ok_or("Your TV did not report its picture settings.")?
            .iter()
            .filter_map(|entry| {
                let target = entry.get("target")?.as_str()?.to_owned();
                Some(Setting {
                    value: entry
                        .get("currentValue")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_owned(),
                    available: entry
                        .get("isAvailable")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    target,
                })
            })
            .collect::<Vec<_>>();
        if settings.is_empty() {
            return Err("Your TV did not report its picture settings.".into());
        }
        Ok(Snapshot { settings })
    }

    /// Write one target. Requires the PSK.
    pub fn write(&self, target: &str, value: &str) -> Result<(), String> {
        // The accepted shape. `currentValue` (the getter's field) and a
        // top-level `target` are both rejected with error 3.
        let body = json!({
            "method": "setPictureQualitySettings",
            "id": 1,
            "params": [{"settings": [{"target": target, "value": value}]}],
            "version": "1.0",
        });
        self.post(&body).map(|_| ())
    }

    /// Switch to the low-latency picture mode, returning what the TV had
    /// before so the caller can put it back. Writing the mode is skipped when
    /// the TV is already in it.
    pub fn apply_low_latency(&self) -> Result<Snapshot, String> {
        let before = self.read()?;
        if !before.in_low_latency_mode() {
            self.write("pictureMode", LOW_LATENCY_MODE)?;
        }
        Ok(before)
    }

    /// Put every saved value back. When the picture mode itself changes, the
    /// preset rewrite means every other target must follow it, so all of them
    /// are written; otherwise only the values that drifted are.
    pub fn restore(&self, snapshot: &Snapshot) -> Result<(), String> {
        if snapshot.settings.is_empty() {
            return Err("There is no picture snapshot to restore.".into());
        }
        let current = self.read()?;
        let mode_changed = current.value("pictureMode") != snapshot.value("pictureMode");
        let mut failures = Vec::new();
        for setting in snapshot.write_order() {
            let unchanged = current.value(&setting.target) == Some(setting.value.as_str());
            if unchanged && (!mode_changed || setting.target == "pictureMode") {
                continue;
            }
            if let Err(error) = self.write(&setting.target, &setting.value) {
                failures.push(error);
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join(" "))
        }
    }

    fn post(&self, body: &Value) -> Result<Value, String> {
        let payload = serde_json::to_string(body).map_err(|e| e.to_string())?;
        let address = if self.address.contains(':') {
            self.address.clone()
        } else {
            format!("{}:80", self.address)
        };
        let socket = address
            .to_socket_addrs()
            .map_err(|_| "The TV address is invalid.".to_string())?
            .next()
            .ok_or("The TV address is invalid.")?;
        let mut stream = TcpStream::connect_timeout(&socket, self.timeout)
            .map_err(|_| format!("Could not reach {} for picture settings.", self.address))?;
        stream
            .set_read_timeout(Some(self.timeout))
            .map_err(|e| e.to_string())?;
        stream
            .set_write_timeout(Some(self.timeout))
            .map_err(|e| e.to_string())?;
        let mut request = format!(
            "POST {SERVICE} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            self.address,
            payload.len()
        );
        if let Some(psk) = &self.psk {
            request.push_str(&format!("X-Auth-PSK: {psk}\r\n"));
        }
        request.push_str("\r\n");
        request.push_str(&payload);
        stream
            .write_all(request.as_bytes())
            .map_err(|e| format!("Could not send the picture request: {e}"))?;
        let mut response = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    response.extend_from_slice(&chunk[..n]);
                    if response.len() > MAX_RESPONSE {
                        return Err("Your TV's picture reply was too large.".into());
                    }
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    break;
                }
                Err(error) => return Err(format!("Could not read the picture reply: {error}")),
            }
        }
        parse_reply(&response)
    }
}

/// Split `HTTP/1.1 200 OK` + headers + body, then apply `status`.
fn parse_reply(response: &[u8]) -> Result<Value, String> {
    let split = response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("Your TV sent an incomplete picture reply.")?;
    let head = String::from_utf8_lossy(&response[..split]);
    let body = &response[split + 4..];
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or("Your TV sent an unreadable picture reply.")?;
    // A 404 from the TV carries no body at all, so only a 200 must be JSON.
    let json = serde_json::from_slice::<Value>(body).ok();
    match status {
        200 => {
            let json = json.ok_or("Your TV sent an unreadable picture reply.")?;
            if let Some(error) = json.get("error") {
                let code = error.get(0).and_then(|c| c.as_i64()).unwrap_or_default();
                return Err(format!(
                    "Your TV rejected that picture change (error {code}). Nothing was changed."
                ));
            }
            Ok(json)
        }
        401 | 403 => Err(
            if json
                .as_ref()
                .is_some_and(|j| j.pointer("/auth_url").is_some())
            {
                "Your TV needs its Pre-Shared Key before it will change picture settings.".into()
            } else {
                "Your TV refused picture changes. Enable its Pre-Shared Key and try again.".into()
            },
        ),
        404 => Err("This TV does not have the Sony picture API.".into()),
        other => Err(format!(
            "Your TV answered the picture request with {other}."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    /// One scripted TV: answers `responses` in order and records each request.
    /// Stops rather than hanging when fewer requests arrive than scripted.
    fn tv(
        responses: Vec<(u16, String)>,
    ) -> (Client, Arc<Mutex<Vec<String>>>, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let address = listener.local_addr().expect("address");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recorded = seen.clone();
        let handle = std::thread::spawn(move || {
            listener.set_nonblocking(true).expect("nonblocking");
            for (status, body) in responses {
                let deadline = Instant::now() + Duration::from_secs(5);
                let mut accepted = None;
                while Instant::now() < deadline {
                    match listener.accept() {
                        Ok(pair) => {
                            accepted = Some(pair);
                            break;
                        }
                        Err(ref error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(2));
                        }
                        Err(_) => return,
                    }
                }
                let Some((mut stream, _)) = accepted else {
                    return;
                };
                let _ = stream.set_nonblocking(false);
                let mut request = Vec::new();
                let mut chunk = [0u8; 1024];
                while let Ok(n) = stream.read(&mut chunk) {
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&chunk[..n]);
                    if let Some(split) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&request[..split]).to_ascii_lowercase();
                        let length = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        if request.len() >= split + 4 + length {
                            break;
                        }
                    }
                }
                recorded
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&request).into_owned());
                let _ = stream.write_all(
                    format!(
                        "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                );
            }
        });
        (
            Client::new(address.to_string(), Some("1234".into())),
            seen,
            handle,
        )
    }

    /// A picture reply with the mode/values the test wants to see.
    fn picture(mode: &str, brightness: &str) -> String {
        format!(
            r#"{{"result":[[{{"target":"brightness","currentValue":"{brightness}","isAvailable":true,"candidate":[{{"max":50}}]}},{{"target":"pictureMode","currentValue":"{mode}","isAvailable":true,"candidate":[{{"value":"game"}},{{"value":"standard"}}]}},{{"target":"xtendedDynamicRange","currentValue":"off","isAvailable":false,"candidate":[]}}]],"id":1}}"#
        )
    }

    const OK: &str = r#"{"result":[],"id":1}"#;

    #[test]
    fn a_read_needs_no_psk_and_parses_availability() {
        let (client, seen, handle) = tv(vec![(200, picture("standard", "35"))]);
        let no_psk = Client::new(client.address(), None);
        let snapshot = no_psk.read().expect("read");
        handle.join().unwrap();
        assert_eq!(snapshot.value("pictureMode"), Some("standard"));
        assert_eq!(snapshot.value("xtendedDynamicRange"), Some("off"));
        assert!(!snapshot.in_low_latency_mode());
        let requests = seen.lock().unwrap().join("\n");
        let lower = requests.to_ascii_lowercase();
        assert!(lower.contains("post /sony/video"));
        assert!(!lower.contains("x-auth-psk"));
        // Reading asks for every target with an empty target name.
        assert!(requests.contains(r#""target":"""#));
    }

    #[test]
    fn a_write_uses_the_accepted_shape() {
        let (client, seen, handle) = tv(vec![(200, OK.into())]);
        client.write("brightness", "40").expect("write");
        handle.join().unwrap();
        let requests = seen.lock().unwrap().join("\n");
        assert!(requests.to_ascii_lowercase().contains("x-auth-psk: 1234"));
        assert!(requests.contains(r#""settings":[{"target":"brightness","value":"40"}]"#));
        // The getter's field name and a top-level target are both rejected.
        assert!(!requests.contains(r#""currentValue":"40""#));
        assert!(!requests.contains(r#""params":[{"target""#));
    }

    #[test]
    fn a_write_without_the_psk_reports_the_key() {
        let (client, _, handle) = tv(vec![(
            403,
            r#"{"auth_url":{"default":"http://tv/sony/webauth/auth_default"},"error":[403,"Forbidden"],"id":1}"#.into(),
        )]);
        let error = client.write("pictureMode", "game").unwrap_err();
        handle.join().unwrap();
        assert!(error.contains("Pre-Shared Key"), "{error}");
    }

    #[test]
    fn apply_switches_mode_and_returns_the_previous_snapshot() {
        let (client, seen, handle) = tv(vec![(200, picture("standard", "35")), (200, OK.into())]);
        let before = client.apply_low_latency().expect("apply");
        handle.join().unwrap();
        assert_eq!(before.value("pictureMode"), Some("standard"));
        let requests = seen.lock().unwrap().join("\n");
        assert!(requests.contains(r#""target":"pictureMode","value":"game""#));
    }

    #[test]
    fn applying_when_already_in_game_writes_nothing() {
        let (client, seen, handle) = tv(vec![(200, picture("game", "35"))]);
        let before = client.apply_low_latency().expect("apply");
        handle.join().unwrap();
        assert!(before.in_low_latency_mode());
        assert_eq!(seen.lock().unwrap().len(), 1, "only the read");
    }

    #[test]
    fn restore_rewrites_every_target_after_the_mode_and_skips_unavailable_ones() {
        // The TV sits in game/35; the snapshot wants standard/40.
        let snapshot = Snapshot {
            settings: vec![
                Setting {
                    target: "brightness".into(),
                    value: "40".into(),
                    available: true,
                },
                Setting {
                    target: "xtendedDynamicRange".into(),
                    value: "off".into(),
                    available: false,
                },
                Setting {
                    target: "pictureMode".into(),
                    value: "standard".into(),
                    available: true,
                },
            ],
        };
        let (client, seen, handle) = tv(vec![
            (200, picture("game", "35")),
            (200, OK.into()),
            (200, OK.into()),
        ]);
        client.restore(&snapshot).expect("restore");
        handle.join().unwrap();
        let requests = seen.lock().unwrap().join("\n");
        let mode = requests.find(r#""target":"pictureMode","value":"standard""#);
        let brightness = requests.find(r#""target":"brightness","value":"40""#);
        assert!(mode.is_some() && brightness.is_some());
        assert!(mode < brightness, "picture mode must be written first");
        assert!(!requests.contains("xtendedDynamicRange"));
    }

    #[test]
    fn restore_skips_values_that_already_match() {
        let snapshot = Snapshot {
            settings: vec![
                Setting {
                    target: "brightness".into(),
                    value: "35".into(),
                    available: true,
                },
                Setting {
                    target: "pictureMode".into(),
                    value: "standard".into(),
                    available: true,
                },
            ],
        };
        let (client, seen, handle) = tv(vec![(200, picture("standard", "35"))]);
        client.restore(&snapshot).expect("restore");
        handle.join().unwrap();
        assert_eq!(seen.lock().unwrap().len(), 1, "the read only");
    }

    #[test]
    fn restore_reports_a_rejected_target() {
        let snapshot = Snapshot {
            settings: vec![Setting {
                target: "pictureMode".into(),
                value: "standard".into(),
                available: true,
            }],
        };
        let (client, _, handle) = tv(vec![
            (200, picture("game", "35")),
            (200, r#"{"error":[3,"Illegal Argument"],"id":1}"#.into()),
        ]);
        let error = client.restore(&snapshot).unwrap_err();
        handle.join().unwrap();
        assert!(error.contains("error 3"), "{error}");
    }

    #[test]
    fn a_missing_service_is_reported() {
        let (client, _, handle) = tv(vec![(404, String::new())]);
        let error = client.read().unwrap_err();
        handle.join().unwrap();
        assert!(
            error.contains("does not have the Sony picture API"),
            "{error}"
        );
    }
}
