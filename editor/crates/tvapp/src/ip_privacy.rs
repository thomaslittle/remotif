//! Window-local presentation privacy. Never changes runtime IDs or transport inputs.
use gpui::RenderImage;
use std::net::{IpAddr, SocketAddr};
use std::{
    cell::RefCell,
    sync::{Arc, OnceLock},
};

type AddressTexture = (String, u32, Arc<RenderImage>, f32);

/// One window-local texture, rebuilt only for an address or device scale change.
#[derive(Default)]
pub struct BlurredAddress(RefCell<Option<AddressTexture>>);

impl BlurredAddress {
    pub fn image(&self, address: &str, scale: f32) -> (Arc<RenderImage>, f32) {
        let mut cache = self.0.borrow_mut();
        if let Some((raw, cached_scale, image, width)) = cache.as_ref()
            && raw == address
            && *cached_scale == scale.to_bits()
        {
            return (image.clone(), *width);
        }
        static FONT: OnceLock<fontdue::Font> = OnceLock::new();
        let font = FONT.get_or_init(|| {
            fontdue::Font::from_bytes(
                include_bytes!("../../../../launcher/app/src/main/res/font/outfit.ttf") as &[u8],
                fontdue::FontSettings::default(),
            )
            .expect("bundled Outfit font")
        });
        let size = 13. * scale;
        let pad = 6. * scale;
        let width = address
            .chars()
            .map(|c| font.metrics(c, size).advance_width)
            .sum::<f32>()
            + 2. * pad;
        let mut pixels = image::RgbaImage::from_pixel(
            width.ceil() as u32,
            (28. * scale).ceil() as u32,
            image::Rgba([0, 0, 0, 0]),
        );
        let color = crate::theme::pal().text_2;
        let mut pen = pad;
        for ch in address.chars() {
            let (metrics, bitmap) = font.rasterize(ch, size);
            for row in 0..metrics.height {
                for col in 0..metrics.width {
                    let x = pen.round() as i32 + metrics.xmin + col as i32;
                    let y = (18. * scale).round() as i32 - metrics.height as i32 - metrics.ymin
                        + row as i32;
                    if x >= 0 && y >= 0 && x < pixels.width() as i32 && y < pixels.height() as i32 {
                        pixels.put_pixel(
                            x as u32,
                            y as u32,
                            image::Rgba([
                                (color >> 16) as u8,
                                (color >> 8) as u8,
                                color as u8,
                                bitmap[row * metrics.width + col],
                            ]),
                        );
                    }
                }
            }
            pen += metrics.advance_width;
        }
        // Blur the actual glyph coverage, then restore constant RGB so transparent
        // padding cannot darken the edge. No raw text enters the hidden UI tree.
        let mut pixels = image::imageops::blur(&pixels, 3. * scale);
        for pixel in pixels.pixels_mut() {
            pixel.0[..3].copy_from_slice(&[(color >> 16) as u8, (color >> 8) as u8, color as u8]);
        }
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]));
        let logical_width = width / scale;
        *cache = Some((
            address.into(),
            scale.to_bits(),
            image.clone(),
            logical_width,
        ));
        (image, logical_width)
    }
}

pub const MASK: &str = "TV";

#[derive(Default)]
pub struct IpPrivacy {
    pub revealed: bool,
    selected: Option<String>,
}

impl IpPrivacy {
    pub fn select(&mut self, selected: Option<&str>) {
        if self.selected.as_deref() != selected {
            self.selected = selected.map(str::to_owned);
            self.revealed = false;
        }
    }

    pub fn label(&self) -> &'static str {
        if self.revealed { "Hide IP" } else { "Show IP" }
    }

    pub fn text(&self, text: &str) -> String {
        // Reveal is confined to the Connection control, never shared labels.
        self.hidden(text)
    }

    fn hidden(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut cursor = 0;
        for (start, token) in text.match_indices(|c: char| !address_char(c)) {
            let end = start + token.len();
            if start > cursor {
                mask_token(&text[cursor..start], &mut out);
            }
            out.push_str(token);
            cursor = end;
        }
        mask_token(&text[cursor..], &mut out);
        // Also cover a selected transport embedded without token boundaries.
        // Parse first: replacing a host early could leave its port visible.
        match self.selected.as_deref().filter(|id| is_address(id)) {
            Some(id) => out.replace(id, MASK),
            None => out,
        }
    }
}

fn address_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '[' | ']' | '%' | '_' | '-')
}

fn is_address(token: &str) -> bool {
    if token.parse::<IpAddr>().is_ok() || token.parse::<SocketAddr>().is_ok() {
        return true;
    }
    if token
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .is_some_and(|s| s.parse::<IpAddr>().is_ok())
    {
        return true;
    }
    // Snapshot/log filenames use an underscore in place of the transport colon.
    if let Some((host, port)) = token.rsplit_once('_')
        && host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok()
        && !port.is_empty()
        && port.bytes().all(|b| b.is_ascii_digit())
    {
        return true;
    }
    // IPv6 zone identifiers are valid local endpoints, but IpAddr omits zones.
    let unbracketed = token.strip_prefix('[').unwrap_or(token);
    if let Some((ip, zone)) = unbracketed.split_once('%') {
        return ip.parse::<std::net::Ipv6Addr>().is_ok() && !zone.trim_end_matches(']').is_empty();
    }
    false
}

fn mask_token(token: &str, out: &mut String) {
    let mut cursor = 0;
    for (start, c) in token.char_indices() {
        if start < cursor || !(c.is_ascii_hexdigit() || c == '[' || c == ':') {
            continue;
        }
        // Do not interpret v1.2.3.4 or a partial dotted number as an address.
        if start > 0
            && (token.as_bytes()[start - 1].is_ascii_alphanumeric()
                || token.as_bytes()[start - 1] == b'.')
        {
            continue;
        }
        // Longest valid endpoint wins, so its port is hidden with the host.
        let end = (start + 1..=token.len()).rev().find(|&end| {
            token.is_char_boundary(end)
                && (end == token.len()
                    || matches!(token.as_bytes()[end], b'_' | b'-')
                    || (token.as_bytes()[end] == b'.'
                        && (end + 1 == token.len()
                            || token.as_bytes()[end + 1].is_ascii_alphabetic()))
                    || (end + 1 == token.len() && token.as_bytes()[end] == b':'))
                && is_address(&token[start..end])
        });
        if let Some(end) = end {
            out.push_str(&token[cursor..start]);
            out.push_str(MASK);
            cursor = end;
        }
    }
    out.push_str(&token[cursor..]);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masks_endpoints_without_changing_versions_or_clocks() {
        let privacy = IpPrivacy::default();
        for (input, expected) in [
            ("Connected 192.0.2.44:5555.", "Connected TV."),
            ("Read [2001:db8::44]:5555 / 2001:db8::45", "Read TV / TV"),
            ("http://192.0.2.44:5555/log", "http://TV/log"),
            ("[fe80::44%eth0]:5555", "TV"),
            ("connect:192.0.2.44:5555", "connect:TV"),
            ("Saved /backup/192.0.2.44_5555.log", "Saved /backup/TV.log"),
            ("TV_198.51.100.12_backup.json", "TV_TV_backup.json"),
            (
                "Version v1.2.3.4 · 0.1.0 · 12:34:56",
                "Version v1.2.3.4 · 0.1.0 · 12:34:56",
            ),
        ] {
            assert_eq!(privacy.text(input), expected, "{input}");
        }
    }
}
