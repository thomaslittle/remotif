//! Uniform canvas-to-device geometry, with half-away-from-zero edge rounding.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    doc::{Rect, ThemeDocument},
    spec::WidgetSpec,
};

pub const CANVAS_WIDTH: i32 = 1920;
pub const CANVAS_HEIGHT: i32 = 1080;

/// A widget's rectangle in device pixels after rounding and minimum sizing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

pub fn round_half_away(v: f64) -> i32 {
    v.round() as i32
}

/// Scale and round each edge before deriving dimensions and applying minima.
pub fn scale_rect(rect: Rect, device_width: i32, min_width: i32, min_height: i32) -> DeviceRect {
    let scale = device_width as f64 / CANVAS_WIDTH as f64;
    scale_rect_with_scale(rect, scale, min_width, min_height)
}

fn scale_rect_with_scale(rect: Rect, scale: f64, min_width: i32, min_height: i32) -> DeviceRect {
    let left = round_half_away(rect.x as f64 * scale);
    let top = round_half_away(rect.y as f64 * scale);
    let right = round_half_away((rect.x as f64 + rect.w as f64) * scale);
    let bottom = round_half_away((rect.y as f64 + rect.h as f64) * scale);

    DeviceRect {
        left,
        top,
        width: (right - left).max(min_width),
        height: (bottom - top).max(min_height),
    }
}

/// Place every widget, including hidden widgets and types absent from `specs`.
///
/// The returned map is keyed and sorted by widget ID. Callers needing document
/// order (including focus tie breaking) retrieve entries using `doc.widgets`.
/// An undeclared surface produces an empty map.
pub fn scale_surface(
    doc: &ThemeDocument,
    surface: &str,
    device_width: i32,
    specs: &BTreeMap<String, WidgetSpec>,
) -> BTreeMap<String, DeviceRect> {
    let scale = device_width as f64 / CANVAS_WIDTH as f64;
    doc.widgets(surface)
        .iter()
        .map(|widget| {
            let (min_width, min_height) = specs
                .get(&widget.type_name)
                .map(|spec| (spec.min_width, spec.min_height))
                .unwrap_or((1, 1));
            let rect =
                scale_rect_with_scale(widget.resolved_rect(specs), scale, min_width, min_height);
            (widget.id.clone(), rect)
        })
        .collect()
}
