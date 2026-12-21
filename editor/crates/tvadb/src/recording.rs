//! `record_demo`: a screen recording straight from the TV's hardware encoder through the bundled
//! scrcpy 3.3.4 server, with an optional scripted remote-key sequence injected over scrcpy's own
//! control socket so key timing is frame-accurate and a demo is repeatable for any design.
//!
//! This module is protocol only (server arguments, key messages, step validation and a minimal
//! Matroska muxer that keeps the encoder's own frame timestamps); the desktop app does the I/O.
//! The TV has one hardware H.264 encoder: a recording replaces any running live-video session.
use serde::{Deserialize, Serialize};
use std::io::{self, Write};

/// Folder prefix on the TV. Distinct from `remotif-mirror-` so a live-video sweep never removes a
/// running recording and a recording never removes another surface's session folder.
pub const REMOTE_PREFIX: &str = "/data/local/tmp/remotif-record-";
pub const MAX_SECONDS: f64 = 120.0;
pub const MAX_STEPS: usize = 200;
pub const MAX_WAIT_MS: u32 = 15_000;
pub const LEAD_IN_MS: u32 = 1_000;
pub const TAIL_MS: u32 = 1_500;

/// Stops every running Remotif live-video server on the TV (found by its `CLASSPATH`, the same
/// test as the mirror sweep); other scrcpy users are untouched. The desktop live view reconnects
/// on its own once the recording releases the encoder.
pub const STOP_LIVE_VIDEO: &str = "for p in $(pidof app_process app_process32 app_process64); do \
tr '\\0' '\\n' < /proc/$p/environ 2>/dev/null | grep -q '^CLASSPATH=/data/local/tmp/remotif-mirror-' && kill $p; \
done; true";

pub fn remote_dir(session: &str) -> String {
    format!("{REMOTE_PREFIX}{session}")
}

/// Stops this recording's server (if it is still running) and removes its folder.
pub fn cleanup_command(session: &str) -> String {
    let dir = remote_dir(session);
    format!(
        "for p in $(pidof app_process app_process32 app_process64); do \
tr '\\0' '\\n' < /proc/$p/environ 2>/dev/null | grep -q '^CLASSPATH={dir}/' && kill $p; \
done; rm -rf {dir}; true"
    )
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// One of [`KEYS`]; omit for a pure pause.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Press the key this many times (wait_ms after each press). Default 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<u32>,
    /// Pause after the press (or the pause itself). Default 700 ms after a key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_ms: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_size: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_fps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate_mbps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead_in_ms: Option<u32>,
    #[serde(default)]
    pub steps: Vec<Step>,
}

/// Remote keys a demo script may press: navigation only. No Power, Home, volume or app keys.
pub const KEYS: [&str; 6] = ["up", "down", "left", "right", "ok", "back"];

/// Android keycodes for [`KEYS`].
pub fn keycode(key: &str) -> Option<i32> {
    Some(match key {
        "up" => 19,
        "down" => 20,
        "left" => 21,
        "right" => 22,
        "ok" => 23,
        "back" => 4,
        _ => return None,
    })
}

const DEFAULT_KEY_WAIT_MS: u32 = 700;

/// One timed action of a validated script: the key (if any) and the pause after it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Action {
    pub keycode: Option<i32>,
    pub wait_ms: u32,
}

impl Options {
    pub fn validate(&self) -> Result<(), String> {
        if let Some(name) = &self.name {
            let ok = (1..=48).contains(&name.len())
                && name.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
                && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_".contains(&b));
            if !ok {
                return Err("name is the file name without .mp4: lowercase letters, digits, dash or underscore, at most 48.".into());
            }
        }
        if self.seconds.is_some_and(|s| !(1.0..=MAX_SECONDS).contains(&s)) {
            return Err(format!("seconds must be between 1 and {MAX_SECONDS}."));
        }
        if self.max_size.is_some_and(|s| !(320..=1920).contains(&s)) {
            return Err("max_size is the longer side in pixels, 320 to 1920.".into());
        }
        if self.max_fps.is_some_and(|f| !(1..=60).contains(&f)) {
            return Err("max_fps must be 1 to 60.".into());
        }
        if self.bitrate_mbps.is_some_and(|b| !(1.0..=40.0).contains(&b)) {
            return Err("bitrate_mbps must be 1 to 40.".into());
        }
        if self.lead_in_ms.is_some_and(|w| w > MAX_WAIT_MS) {
            return Err(format!("lead_in_ms is at most {MAX_WAIT_MS}."));
        }
        if self.steps.len() > MAX_STEPS {
            return Err(format!("At most {MAX_STEPS} steps."));
        }
        for (i, step) in self.steps.iter().enumerate() {
            if let Some(key) = &step.key
                && keycode(key).is_none()
            {
                return Err(format!("steps[{i}].key must be one of {}.", KEYS.join(", ")));
            }
            if step.key.is_none() && (step.wait_ms.is_none() || step.repeat.is_some()) {
                return Err(format!("steps[{i}] needs a key, or wait_ms alone for a pause."));
            }
            if step.repeat.is_some_and(|r| !(1..=20).contains(&r)) {
                return Err(format!("steps[{i}].repeat must be 1 to 20."));
            }
            if step.wait_ms.is_some_and(|w| w > MAX_WAIT_MS) {
                return Err(format!("steps[{i}].wait_ms is at most {MAX_WAIT_MS}."));
            }
        }
        let script = self.script_ms();
        if self.seconds.is_none() && script as f64 / 1000.0 > MAX_SECONDS {
            return Err(format!("The script runs longer than {MAX_SECONDS} s."));
        }
        Ok(())
    }

    /// Expanded, validated key presses and pauses.
    pub fn actions(&self) -> Vec<Action> {
        self.steps
            .iter()
            .flat_map(|step| {
                let keycode = step.key.as_deref().and_then(keycode);
                let wait_ms = step.wait_ms.unwrap_or(DEFAULT_KEY_WAIT_MS);
                std::iter::repeat_n(Action { keycode, wait_ms }, step.repeat.unwrap_or(1) as usize)
            })
            .collect()
    }

    pub fn lead_in(&self) -> u32 {
        self.lead_in_ms.unwrap_or(LEAD_IN_MS)
    }

    /// Lead-in plus every pause of the script, in milliseconds.
    pub fn script_ms(&self) -> u64 {
        self.lead_in() as u64 + self.actions().iter().map(|a| a.wait_ms as u64).sum::<u64>()
    }

    /// Recording length: `seconds`, else the script plus a short tail, else 10 s.
    pub fn duration_ms(&self) -> u64 {
        match self.seconds {
            Some(s) => (s * 1000.0) as u64,
            None if self.steps.is_empty() => 10_000,
            None => (self.script_ms() + TAIL_MS as u64).min((MAX_SECONDS * 1000.0) as u64),
        }
    }

    pub fn size(&self) -> u32 {
        self.max_size.unwrap_or(1920)
    }
    pub fn fps(&self) -> u32 {
        self.max_fps.unwrap_or(60)
    }
    pub fn bitrate(&self) -> u32 {
        (self.bitrate_mbps.unwrap_or(16.0) * 1_000_000.0) as u32
    }
}

/// `adb shell` arguments that start the server for one recording. Reverse tunnel (the server
/// connects to the desktop), so no adb forward exists that another surface's sweep could remove;
/// video first, then the control socket used only to inject the script's keys.
pub fn server_args(session: &str, options: &Options) -> Vec<String> {
    [
        "shell".to_owned(),
        format!("CLASSPATH={}/server.jar", remote_dir(session)),
        "app_process".to_owned(),
        "/".to_owned(),
        "com.genymobile.scrcpy.Server".to_owned(),
        crate::mirror::SERVER_VERSION.to_owned(),
        format!("scid={session}"),
        "log_level=warn".to_owned(),
        "tunnel_forward=false".to_owned(),
        "video_codec=h264".to_owned(),
        "audio=false".to_owned(),
        "control=true".to_owned(),
        "send_device_meta=false".to_owned(),
        "send_codec_meta=true".to_owned(),
        "send_frame_meta=true".to_owned(),
        "cleanup=false".to_owned(),
        "power_on=false".to_owned(),
        "power_off_on_close=false".to_owned(),
        "show_touches=false".to_owned(),
        "stay_awake=false".to_owned(),
        "clipboard_autosync=false".to_owned(),
        "video_codec_options=i-frame-interval:int=2".to_owned(),
        format!("max_size={}", options.size()),
        format!("video_bit_rate={}", options.bitrate()),
        format!("max_fps={}", options.fps()),
    ]
    .into()
}

/// scrcpy INJECT_KEYCODE control message (type 0): action, keycode, repeat, meta state.
pub fn key_message(keycode: i32, down: bool) -> [u8; 14] {
    let mut m = [0u8; 14];
    m[1] = if down { 0 } else { 1 };
    m[2..6].copy_from_slice(&keycode.to_be_bytes());
    m
}

/// Frame header flags of `send_frame_meta`.
pub const CONFIG_FLAG: u64 = 1 << 63;
pub const KEY_FLAG: u64 = 1 << 62;
pub const PTS_MASK: u64 = KEY_FLAG - 1;

/// NAL units of an Annex B buffer, without start codes.
pub fn nal_units(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    starts
        .iter()
        .enumerate()
        .map(|(n, &s)| {
            let mut end = starts.get(n + 1).map_or(data.len(), |&next| next - 3);
            while end > s && data[end - 1] == 0 && n + 1 < starts.len() {
                end -= 1; // the leading zero of a four-byte start code
            }
            &data[s..end]
        })
        .filter(|nal| !nal.is_empty())
        .collect()
}

/// AVCDecoderConfigurationRecord from the encoder's SPS and PPS.
pub fn avcc(config: &[u8]) -> Result<Vec<u8>, String> {
    let nals = nal_units(config);
    let sps = nals.iter().find(|n| n[0] & 0x1f == 7 && n.len() >= 4).ok_or("The encoder sent no SPS.")?;
    let pps = nals.iter().find(|n| n[0] & 0x1f == 8).ok_or("The encoder sent no PPS.")?;
    let mut out = vec![1, sps[1], sps[2], sps[3], 0xff, 0xe1];
    out.extend_from_slice(&(sps.len() as u16).to_be_bytes());
    out.extend_from_slice(sps);
    out.push(1);
    out.extend_from_slice(&(pps.len() as u16).to_be_bytes());
    out.extend_from_slice(pps);
    Ok(out)
}

/// Annex B to four-byte length prefixes; parameter sets stay in the track header.
fn length_prefixed(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 16);
    for nal in nal_units(data) {
        if matches!(nal[0] & 0x1f, 7 | 8) {
            continue;
        }
        out.extend_from_slice(&(nal.len() as u32).to_be_bytes());
        out.extend_from_slice(nal);
    }
    out
}

fn element(id: u32, body: &[u8]) -> Vec<u8> {
    let id = id.to_be_bytes();
    let skip = id.iter().position(|&b| b != 0).unwrap_or(3);
    let mut out = id[skip..].to_vec();
    out.push(0x01); // eight-byte size
    out.extend_from_slice(&(body.len() as u64).to_be_bytes()[1..]);
    out.extend_from_slice(body);
    out
}
fn uint(id: u32, value: u64) -> Vec<u8> {
    let bytes = value.to_be_bytes();
    let skip = bytes.iter().position(|&b| b != 0).unwrap_or(7);
    element(id, &bytes[skip..])
}

/// Minimal Matroska writer: one H.264 track at millisecond timestamps taken from the encoder,
/// so a variable frame rate (scrcpy sends a frame only when the screen changes) stays exact.
pub struct Matroska<W: Write> {
    out: W,
    cluster: Vec<u8>,
    cluster_ms: i64,
    first_pts: Option<u64>,
    pub frames: u64,
    pub last_ms: i64,
}

impl<W: Write> Matroska<W> {
    pub fn new(mut out: W, width: u32, height: u32, avcc: &[u8]) -> io::Result<Self> {
        let header = [
            uint(0x4286, 1),
            uint(0x42F7, 1),
            uint(0x42F2, 4),
            uint(0x42F3, 8),
            element(0x4282, b"matroska"),
            uint(0x4287, 4),
            uint(0x4285, 2),
        ]
        .concat();
        out.write_all(&element(0x1A45DFA3, &header))?;
        out.write_all(&[0x18, 0x53, 0x80, 0x67, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff])?; // Segment, unknown size
        let info = [uint(0x2AD7B1, 1_000_000), element(0x4D80, b"Remotif"), element(0x5741, b"Remotif record_demo")].concat();
        out.write_all(&element(0x1549A966, &info))?;
        let video = [uint(0xB0, width as u64), uint(0xBA, height as u64)].concat();
        let track = [
            uint(0xD7, 1),
            uint(0x73C5, 1),
            uint(0x83, 1),
            element(0x86, b"V_MPEG4/ISO/AVC"),
            element(0x63A2, avcc),
            element(0xE0, &video),
        ]
        .concat();
        out.write_all(&element(0x1654AE6B, &element(0xAE, &track)))?;
        Ok(Self { out, cluster: Vec::new(), cluster_ms: 0, first_pts: None, frames: 0, last_ms: 0 })
    }

    /// One encoded frame with the encoder's presentation time in microseconds.
    pub fn frame(&mut self, pts_us: u64, key: bool, annex_b: &[u8]) -> io::Result<()> {
        let first = *self.first_pts.get_or_insert(pts_us);
        let ms = (pts_us.saturating_sub(first) / 1000) as i64;
        if self.cluster.is_empty() || key || ms - self.cluster_ms > 30_000 {
            self.flush()?;
            self.cluster_ms = ms;
            self.cluster = uint(0xE7, ms as u64);
        }
        let mut block = vec![0x81];
        block.extend_from_slice(&((ms - self.cluster_ms) as i16).to_be_bytes());
        block.push(if key { 0x80 } else { 0 });
        block.extend_from_slice(&length_prefixed(annex_b));
        self.cluster.extend_from_slice(&element(0xA3, &block));
        self.frames += 1;
        self.last_ms = ms;
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.cluster.is_empty() {
            self.out.write_all(&element(0x1F43B675, &std::mem::take(&mut self.cluster)))?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<W> {
        self.flush()?;
        self.out.flush()?;
        Ok(self.out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &[u8] = &[0, 0, 0, 1, 0x67, 0x64, 0, 0x28, 0xAC, 0, 0, 0, 1, 0x68, 0xEE, 0x3C, 0x80];

    #[test]
    fn steps_validate_and_expand() {
        let o: Options = serde_json::from_value(serde_json::json!({
            "steps": [{"key":"right","repeat":3,"wait_ms":400},{"wait_ms":1200},{"key":"ok","wait_ms":2500},{"key":"back"}]
        }))
        .unwrap();
        o.validate().unwrap();
        let a = o.actions();
        assert_eq!(a.len(), 6);
        assert_eq!(a[0], Action { keycode: Some(22), wait_ms: 400 });
        assert_eq!(a[3], Action { keycode: None, wait_ms: 1200 });
        assert_eq!(a[5].wait_ms, 700);
        assert_eq!(o.script_ms(), 1000 + 1200 + 1200 + 2500 + 700);
        assert_eq!(o.duration_ms(), o.script_ms() + 1500);
        for bad in [
            serde_json::json!({"steps":[{"key":"power"}]}),
            serde_json::json!({"steps":[{"key":"home"}]}),
            serde_json::json!({"steps":[{}]}),
            serde_json::json!({"steps":[{"key":"up","repeat":0}]}),
            serde_json::json!({"seconds":500}),
            serde_json::json!({"max_size":4000}),
            serde_json::json!({"name":"../x"}),
            serde_json::json!({"bitrate_mbps":100}),
        ] {
            let o: Options = serde_json::from_value(bad.clone()).unwrap();
            assert!(o.validate().is_err(), "{bad}");
        }
        assert!(serde_json::from_value::<Options>(serde_json::json!({"path":"/etc"})).is_err());
    }

    #[test]
    fn server_uses_its_own_folder_and_reverse_tunnel() {
        let args = server_args("0a1b2c3d", &Options { max_size: Some(960), ..serde_json::from_str("{}").unwrap() });
        assert!(args.contains(&"CLASSPATH=/data/local/tmp/remotif-record-0a1b2c3d/server.jar".to_owned()));
        assert!(args.contains(&"tunnel_forward=false".to_owned()));
        assert!(args.contains(&"max_size=960".to_owned()));
        assert!(!STOP_LIVE_VIDEO.contains("remotif-record-"));
        assert!(cleanup_command("0a1b2c3d").contains("rm -rf /data/local/tmp/remotif-record-0a1b2c3d;"));
        assert_eq!(key_message(23, true), [0, 0, 0, 0, 0, 23, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(key_message(4, false)[1], 1);
    }

    #[test]
    fn matroska_keeps_avcc_and_timestamps() {
        let avc = avcc(CONFIG).unwrap();
        assert_eq!(&avc[..6], &[1, 0x64, 0, 0x28, 0xff, 0xe1]);
        let mut mkv = Matroska::new(Vec::new(), 960, 540, &avc).unwrap();
        mkv.frame(5_000_000, true, &[0, 0, 0, 1, 0x65, 1, 2, 3]).unwrap();
        mkv.frame(5_016_667, false, &[0, 0, 1, 0x41, 9]).unwrap();
        assert_eq!((mkv.frames, mkv.last_ms), (2, 16));
        let bytes = mkv.finish().unwrap();
        assert_eq!(&bytes[..4], &[0x1A, 0x45, 0xDF, 0xA3]);
        let block = bytes.windows(4).position(|w| w == [0, 0, 0, 4]).expect("length-prefixed key frame");
        assert_eq!(&bytes[block + 4..block + 8], &[0x65, 1, 2, 3]);
        assert!(bytes.windows(5).any(|w| w == [0, 0, 0, 2, 0x41]));
    }
}
