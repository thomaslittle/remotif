//! Directional focus derived from rounded device rectangles and document order.

use std::collections::BTreeMap;

use crate::{
    doc::{Override, ThemeDocument},
    geom::{DeviceRect, Dir},
    spec::Axis,
};

/// Find the next widget, retaining the first candidate on an equal score.
///
/// `order` must contain only visible, focusable widget IDs in document order.
/// `dirs` is a rectangle lookup and may also contain non-candidate widgets.
/// A focused scope owns navigation along its axis, including overrides.
pub fn focus_target(
    focused: &str,
    dir: Dir,
    scope_axis: Option<Axis>,
    dirs: &BTreeMap<String, DeviceRect>,
    order: &[String],
    overrides: &[Override],
) -> Option<String> {
    if matches!(
        (scope_axis, dir),
        (Some(Axis::Horizontal), Dir::Left | Dir::Right)
            | (Some(Axis::Vertical), Dir::Up | Dir::Down)
    ) {
        return None;
    }

    let wire_dir = match dir {
        Dir::Left => "left",
        Dir::Right => "right",
        Dir::Up => "up",
        Dir::Down => "down",
    };
    if let Some(entry) = overrides
        .iter()
        .find(|entry| entry.from == focused && entry.dir == wire_dir)
    {
        return Some(entry.to.clone());
    }

    let current = dirs.get(focused)?;
    // Widen before doubling so all i32 device coordinates remain exact.
    let cx2 = 2 * i64::from(current.left) + i64::from(current.width);
    let cy2 = 2 * i64::from(current.top) + i64::from(current.height);
    let mut best: Option<(&String, i64)> = None;

    for id in order {
        if id == focused {
            continue;
        }
        let Some(candidate) = dirs.get(id) else {
            continue;
        };
        let dx2 = 2 * i64::from(candidate.left) + i64::from(candidate.width) - cx2;
        let dy2 = 2 * i64::from(candidate.top) + i64::from(candidate.height) - cy2;
        let (primary, cross) = match dir {
            Dir::Left => (-dx2, dy2),
            Dir::Right => (dx2, dy2),
            Dir::Up => (-dy2, dx2),
            Dir::Down => (dy2, dx2),
        };
        if primary <= 0 {
            continue;
        }
        let score2 = primary + 2 * cross.abs();
        if best.is_none_or(|(_, score)| score2 < score) {
            best = Some((id, score2));
        }
    }

    best.map(|(id, _)| id.clone())
}

/// Prefer the named eligible widget, then the first eligible widget in order.
pub fn initial_focus(doc: &ThemeDocument, surface: &str) -> Option<String> {
    let eligible = || {
        doc.widgets(surface)
            .iter()
            .filter(|widget| widget.visible && widget.focusable)
    };
    doc.focus
        .initial
        .as_ref()
        .and_then(|id| eligible().find(|widget| &widget.id == id))
        .or_else(|| eligible().next())
        .map(|widget| widget.id.clone())
}
