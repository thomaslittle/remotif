//! Captures of each built-in template running on a Sony BRAVIA (960x540 WebP, shared with the
//! phone app in `web/public/designs`). Template cards show these instead of a layout drawn on
//! this computer, which cannot show photographic cities, live weather glyphs or shaders.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

macro_rules! renders {
    ($($id:literal),* $(,)?) => {
        &[$(($id, include_bytes!(concat!("../../../../web/public/designs/", $id, ".webp")) as &[u8])),*]
    };
}

const RENDERS: &[(&str, &[u8])] = renders!(
    "remotif-signature", "almanac", "night-drive", "window-seat", "northern", "helios", "shakedown", "canvas-lab", "broadsheet",
    "departures", "bauhaus", "ma", "terminal", "sunroom", "marquee", "neon-glass",
);

/// The TV capture of a built-in template, decoded once per process.
pub fn image(id: &str) -> Option<Arc<gpui::Image>> {
    static CACHE: OnceLock<HashMap<&'static str, Arc<gpui::Image>>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            RENDERS
                .iter()
                .map(|(id, bytes)| (*id, Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Webp, bytes.to_vec()))))
                .collect()
        })
        .get(id)
        .cloned()
}
