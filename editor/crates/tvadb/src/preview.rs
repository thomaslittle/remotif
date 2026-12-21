//! Read-only, memory-only screen capture. The caller owns timeout/cancellation policy.

use crate::{SERVER_PORT, Transport};

/// Capture exactly the selected transport without involving persistent snapshot storage.
pub fn capture_png(transport: &mut impl Transport, target: &str) -> Result<Vec<u8>, String> {
    if target.trim().is_empty() || target.contains('\0') {
        return Err("No TV selected for preview.".into());
    }
    let bytes = transport.run(&[
        "-P".into(),
        SERVER_PORT.to_string(),
        "-s".into(),
        target.into(),
        "exec-out".into(),
        "screencap".into(),
        "-p".into(),
    ])?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("TV preview is temporarily unavailable.".into());
    }
    Ok(bytes)
}

/// Raw screencap (`width, height, format` little-endian header + RGBA pixels).
///
/// This skips the TV's PNG encoder, which is the slow part of `screencap -p` on the BRAVIA:
/// roughly 1.1 s instead of 2.2 s per frame in testing. The caller decodes and sizes it.
pub fn capture_raw(
    transport: &mut impl Transport,
    target: &str,
) -> Result<(u32, u32, Vec<u8>), String> {
    if target.trim().is_empty() || target.contains('\0') {
        return Err("No TV selected for preview.".into());
    }
    let bytes = transport.run(&[
        "-P".into(),
        SERVER_PORT.to_string(),
        "-s".into(),
        target.into(),
        "exec-out".into(),
        "screencap".into(),
    ])?;
    if bytes.len() < 12 {
        return Err("TV preview is temporarily unavailable.".into());
    }
    let width = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
    let height = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let format = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    let pixels = width as usize * height as usize;
    let header = bytes.len().checked_sub(pixels * 4);
    if width == 0
        || height == 0
        || width > 4096
        || height > 4096
        || pixels > 4096 * 2160
        || format != 1
        || !matches!(header, Some(12) | Some(16))
    {
        return Err(format!(
            "The TV returned an unsupported raw frame ({}x{}, format {format}, {} bytes).",
            width,
            height,
            bytes.len()
        ));
    }
    Ok((width, height, bytes[header.unwrap()..].to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Transport;

    #[test]
    fn preview_preserves_binary_png_and_targets_only_the_selected_tv() {
        struct Capture(Vec<u8>);
        impl Transport for Capture {
            fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String> {
                assert_eq!(
                    args,
                    [
                        "-P",
                        "5038",
                        "-s",
                        "living room:5555",
                        "exec-out",
                        "screencap",
                        "-p"
                    ]
                );
                Ok(self.0.clone())
            }
        }
        let png = b"\x89PNG\r\n\x1a\n\0\xff\r\n".to_vec();
        assert_eq!(
            capture_png(&mut Capture(png.clone()), "living room:5555").unwrap(),
            png
        );
        assert!(capture_png(&mut Capture(b"error: offline".to_vec()), "living room:5555").is_err());
    }
}
