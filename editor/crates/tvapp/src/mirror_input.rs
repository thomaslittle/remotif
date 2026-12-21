//! Mapping between the live mirror's contained image and Android input pixels,
//! and between the desktop keyboard and the TV's d-pad.

use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point<T> {
    pub x: T,
    pub y: T,
}

/// One TV d-pad key. The label is the remote transport's own allowlist name,
/// so the keyboard can never reach a key the mouse remote cannot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PadKey {
    Up,
    Down,
    Left,
    Right,
    Select,
    Back,
    ChannelUp,
    ChannelDown,
    Menu,
}

impl PadKey {
    pub fn label(self) -> &'static str {
        match self {
            Self::Up => "Up",
            Self::Down => "Down",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Select => "OK",
            Self::Back => "Back",
            Self::ChannelUp => "Channel up",
            Self::ChannelDown => "Channel down",
            Self::Menu => "Menu",
        }
    }
    pub fn from_label(label: &str) -> Option<Self> {
        match label {
            "Up" => Some(Self::Up),
            "Down" => Some(Self::Down),
            "Left" => Some(Self::Left),
            "Right" => Some(Self::Right),
            "OK" => Some(Self::Select),
            "Back" => Some(Self::Back),
            "Channel up" => Some(Self::ChannelUp),
            "Channel down" => Some(Self::ChannelDown),
            "Menu" => Some(Self::Menu),
            _ => None,
        }
    }
}

/// What the Live TV stage can honestly promise the keyboard right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyboard {
    /// Live video is fresh and the window is visible: keys reach the TV.
    Active,
    /// The Live TV page is not on screen.
    NotLive,
    /// A panel, sheet or dialog owns the keyboard.
    Panel,
    /// A text field, search or composer owns the keyboard.
    Field,
    /// Demo mode draws a local image, never a TV.
    Demo,
    /// No TV is connected.
    NoTv,
    /// The connection cannot send input.
    ReadOnly,
    /// Remotif is minimized, occluded or behind another window.
    Covered,
    /// The mirror stopped or has not produced a fresh frame.
    Paused,
}

impl Keyboard {
    pub fn active(self) -> bool {
        self == Self::Active
    }
    /// The Live TV overlay stays mounted through stream, focus and panel
    /// transitions; only leaving the Live TV page unmounts it.
    pub fn hint_visible(self) -> bool {
        self != Self::NotLive
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::NotLive => "not-live",
            Self::Panel => "panel",
            Self::Field => "field",
            Self::Demo => "demo",
            Self::NoTv => "no-tv",
            Self::ReadOnly => "read-only",
            Self::Covered => "covered",
            Self::Paused => "paused",
        }
    }
    /// Plain sentence for the stage hint and the Live TV inspector.
    pub fn message(self) -> &'static str {
        match self {
            Self::Active => {
                "Keyboard control is on. Arrows move, Enter selects, Esc goes Back; =/− zoom and M switches radar mode."
            }
            Self::NotLive => "Open Live TV to steer the TV from the keyboard.",
            Self::Panel => "Keyboard goes to the open panel. Close it to steer the TV.",
            Self::Field => "Keyboard goes to the text field. Click the picture to steer the TV.",
            Self::Demo => "Demo mode has no TV, so keyboard presses are not sent.",
            Self::NoTv => "No TV connected. Keyboard control is off.",
            Self::ReadOnly => "This connection is read-only. Keyboard control is off.",
            Self::Covered => "Keyboard control pauses while Remotif is not the front window.",
            Self::Paused => "Keyboard control is paused. Live video is not running.",
        }
    }
    /// Compact chip label for the stage corner. The inspector keeps the full
    /// sentence; the chip only names the state.
    pub fn short(self) -> &'static str {
        match self {
            Self::Active => "Keyboard → TV",
            Self::NotLive => "Keyboard off · Live TV is not open",
            Self::Panel => "Keyboard goes to the open panel",
            Self::Field => "Keyboard goes to the text field",
            Self::Demo => "Keyboard off · demo screen",
            Self::NoTv => "Keyboard off · no TV connected",
            Self::ReadOnly => "Keyboard off · read-only connection",
            Self::Covered => "Keyboard paused · window covered",
            Self::Paused => "Keyboard paused · live video stopped",
        }
    }
}

/// Everything the app knows that decides whether a keystroke belongs to the TV.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyboardScope {
    pub live: bool,
    pub visible: bool,
    pub full_access: bool,
    pub demo: bool,
    pub connected: bool,
    pub streaming: bool,
    pub panel: bool,
    pub field: bool,
    /// The Live stage itself holds focus, so Enter may mean OK. A focused
    /// button keeps Enter for its own activation.
    pub select: bool,
}

impl KeyboardScope {
    pub fn state(self) -> Keyboard {
        if !self.live {
            Keyboard::NotLive
        } else if self.field {
            Keyboard::Field
        } else if self.panel {
            Keyboard::Panel
        } else if self.demo {
            Keyboard::Demo
        } else if !self.connected {
            Keyboard::NoTv
        } else if !self.full_access {
            Keyboard::ReadOnly
        } else if !self.visible {
            Keyboard::Covered
        } else if !self.streaming {
            Keyboard::Paused
        } else {
            Keyboard::Active
        }
    }
}

/// Map one desktop keystroke to the TV, or `None` when the keystroke belongs to
/// the app. Auto-repeat (`held`) is dropped rather than forwarded: a held arrow
/// must never queue an unbounded run of TV presses. Modified keys stay with the
/// app too, so shortcuts keep working.
pub fn shortcut(scope: KeyboardScope, key: &str, held: bool, modified: bool) -> Option<PadKey> {
    if scope.state() != Keyboard::Active || held || modified {
        return None;
    }
    match key {
        "up" => Some(PadKey::Up),
        "down" => Some(PadKey::Down),
        "left" => Some(PadKey::Left),
        "right" => Some(PadKey::Right),
        "enter" if scope.select => Some(PadKey::Select),
        "escape" => Some(PadKey::Back),
        "=" | "plus" | "]" => Some(PadKey::ChannelUp),
        "-" | "_" | "[" => Some(PadKey::ChannelDown),
        "m" => Some(PadKey::Menu),
        _ => None,
    }
}

/// X11 reports auto-repeat as fresh key presses, so `held` alone is not enough.
/// An identical d-pad key pressed again inside this window is the same press
/// still repeating: it is dropped, not queued.
pub const REPEAT_WINDOW: Duration = Duration::from_millis(90);

/// The second half of the repeat guard, shared by the real app and tests.
#[derive(Default)]
pub struct RepeatGuard {
    last: Option<(PadKey, Instant)>,
}

impl RepeatGuard {
    pub fn accept(&mut self, key: PadKey, at: Instant) -> bool {
        if let Some((last, when)) = self.last {
            if last == key && at.saturating_duration_since(when) < REPEAT_WINDOW {
                // Slide the window: a continuous hold never sends again.
                self.last = Some((key, at));
                return false;
            }
        }
        self.last = Some((key, at));
        true
    }
}

/// A touch can only target the same device that still owns a live frame.
pub fn stream_target_valid(
    streaming: bool,
    target: Option<&str>,
    expected: &str,
    has_frame: bool,
) -> bool {
    streaming && target == Some(expected) && has_frame
}

/// Convert an absolute logical point inside the view bounds to frame pixels,
/// honoring `ObjectFit::Contain` and rejecting the surrounding letterbox.
pub fn map_contained_point(
    bounds: (f32, f32, f32, f32),
    frame: Size,
    point: Point<f32>,
) -> Option<Point<u32>> {
    let (left, top, width, height) = bounds;
    if frame.width == 0
        || frame.height == 0
        || ![left, top, width, height, point.x, point.y]
            .iter()
            .all(|value| value.is_finite())
        || width <= 0.0
        || height <= 0.0
    {
        return None;
    }
    let scale = (width / frame.width as f32).min(height / frame.height as f32);
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let image_width = frame.width as f32 * scale;
    let image_height = frame.height as f32 * scale;
    let image_left = left + (width - image_width) / 2.0;
    let image_top = top + (height - image_height) / 2.0;
    let x = point.x - image_left;
    let y = point.y - image_top;
    if x < 0.0 || y < 0.0 || x >= image_width || y >= image_height {
        return None;
    }
    Some(Point {
        x: ((x / image_width) * frame.width as f32).floor() as u32,
        y: ((y / image_height) * frame.height as f32).floor() as u32,
    })
}

/// Prefer Android's active override resolution to the physical panel size.
pub fn parse_display_size(output: &str) -> Option<Size> {
    fn parse(line: &str) -> Option<Size> {
        let dimensions = line.split_once(':')?.1.trim();
        let (width, height) = dimensions.split_once('x')?;
        let size = Size {
            width: width.parse().ok()?,
            height: height.parse().ok()?,
        };
        (size.width > 0 && size.height > 0).then_some(size)
    }
    let mut physical = None;
    let mut override_size = None;
    for line in output.lines() {
        if line.starts_with("Override size:") {
            override_size = parse(line);
        } else if line.starts_with("Physical size:") {
            physical = parse(line);
        }
    }
    override_size.or(physical)
}

/// Scale frame pixels to Android input pixels, rejecting resolution changes
/// that imply a different orientation/aspect ratio.
pub fn scale_to_display(point: Point<u32>, frame: Size, display: Size) -> Option<Point<u32>> {
    if frame.width == 0 || frame.height == 0 || display.width == 0 || display.height == 0 {
        return None;
    }
    let frame_ratio = frame.width as f64 / frame.height as f64;
    let display_ratio = display.width as f64 / display.height as f64;
    if (frame_ratio - display_ratio).abs() > 0.02 {
        return None;
    }
    let x = (point.x as u64 * display.width as u64 / frame.width as u64)
        .min(display.width.saturating_sub(1) as u64) as u32;
    let y = (point.y as u64 * display.height as u64 / frame.height as u64)
        .min(display.height.saturating_sub(1) as u64) as u32;
    Some(Point { x, y })
}

#[cfg(test)]
mod tests {
    use super::{
        Keyboard, KeyboardScope, PadKey, Point, REPEAT_WINDOW, RepeatGuard, Size,
        map_contained_point, parse_display_size, scale_to_display, shortcut, stream_target_valid,
    };
    use std::time::Duration;

    fn active_scope() -> KeyboardScope {
        KeyboardScope {
            live: true,
            visible: true,
            full_access: true,
            demo: false,
            connected: true,
            streaming: true,
            panel: false,
            field: false,
            select: true,
        }
    }

    #[test]
    fn maps_live_keyboard_to_the_remote_dpad() {
        let live = active_scope();
        assert_eq!(shortcut(live, "up", false, false), Some(PadKey::Up));
        assert_eq!(shortcut(live, "down", false, false), Some(PadKey::Down));
        assert_eq!(shortcut(live, "left", false, false), Some(PadKey::Left));
        assert_eq!(shortcut(live, "right", false, false), Some(PadKey::Right));
        assert_eq!(shortcut(live, "enter", false, false), Some(PadKey::Select));
        assert_eq!(shortcut(live, "escape", false, false), Some(PadKey::Back));
        assert_eq!(shortcut(live, "=", false, false), Some(PadKey::ChannelUp));
        assert_eq!(shortcut(live, "-", false, false), Some(PadKey::ChannelDown));
        assert_eq!(shortcut(live, "m", false, false), Some(PadKey::Menu));
        assert_eq!(shortcut(live, "space", false, false), None);
        assert_eq!(shortcut(live, "tab", false, false), None);
        assert_eq!(shortcut(live, "up", false, true), None);
        // A focused button keeps Enter; arrows still steer the TV.
        let button = KeyboardScope { select: false, ..live };
        assert_eq!(shortcut(button, "enter", false, false), None);
        assert_eq!(shortcut(button, "down", false, false), Some(PadKey::Down));
    }

    #[test]
    fn labels_resolve_through_the_remote_transport_allowlist() {
        assert_eq!(PadKey::from_label("Up"), Some(PadKey::Up));
        assert_eq!(PadKey::from_label("Power"), None);
        for (key, code) in [
            (PadKey::Up, "KEYCODE_DPAD_UP"),
            (PadKey::Down, "KEYCODE_DPAD_DOWN"),
            (PadKey::Left, "KEYCODE_DPAD_LEFT"),
            (PadKey::Right, "KEYCODE_DPAD_RIGHT"),
            (PadKey::Select, "KEYCODE_DPAD_CENTER"),
            (PadKey::Back, "KEYCODE_BACK"),
            (PadKey::ChannelUp, "KEYCODE_CHANNEL_UP"),
            (PadKey::ChannelDown, "KEYCODE_CHANNEL_DOWN"),
            (PadKey::Menu, "KEYCODE_MENU"),
        ] {
            assert_eq!(tvadb::keys::keycode_for(key.label()).as_deref(), Ok(code));
        }
    }

    #[test]
    fn scopes_the_keyboard_out_of_fields_panels_and_inactive_live_view() {
        let scope = active_scope();
        assert_eq!(scope.state(), Keyboard::Active);

        // A text field or the command palette/dialog owns the keyboard.
        let field = KeyboardScope { field: true, ..scope };
        assert_eq!(field.state(), Keyboard::Field);
        assert_eq!(shortcut(field, "up", false, false), None);
        assert_eq!(shortcut(field, "enter", false, false), None);
        assert_eq!(shortcut(field, "escape", false, false), None);

        let panel = KeyboardScope { panel: true, ..scope };
        assert_eq!(panel.state(), Keyboard::Panel);
        assert_eq!(shortcut(panel, "down", false, false), None);
        assert_eq!(shortcut(panel, "escape", false, false), None);

        // Nothing is captured when Live TV is not the visible surface.
        let away = KeyboardScope { live: false, ..scope };
        assert_eq!(away.state(), Keyboard::NotLive);
        let covered = KeyboardScope { visible: false, ..scope };
        assert_eq!(covered.state(), Keyboard::Covered);
        assert_eq!(shortcut(covered, "up", false, false), None);
        assert_eq!(KeyboardScope { demo: true, ..scope }.state(), Keyboard::Demo);
        assert_eq!(KeyboardScope { connected: false, ..scope }.state(), Keyboard::NoTv);
        assert_eq!(
            KeyboardScope { full_access: false, ..scope }.state(),
            Keyboard::ReadOnly
        );
        let paused = KeyboardScope { streaming: false, ..scope };
        assert_eq!(paused.state(), Keyboard::Paused);
        assert_eq!(shortcut(paused, "enter", false, false), None);
        // Overlays outrank the stop states so Escape keeps closing them.
        let settings_with_field = KeyboardScope { panel: true, field: true, ..scope };
        assert_eq!(settings_with_field.state(), Keyboard::Field);
    }

    #[test]
    fn held_keys_do_not_storm_the_tv() {
        // The platform marks auto-repeat as held. Only the original discrete
        // press may reach the TV, however long the key stays down.
        let live = active_scope();
        assert_eq!(shortcut(live, "down", true, false), None);
        let sent = (0..1_000)
            .filter(|_| shortcut(live, "down", true, false).is_some())
            .count();
        assert_eq!(sent, 0);
        let mut presses = (0..4).map(|_| shortcut(live, "down", false, false));
        assert!(presses.all(|key| key == Some(PadKey::Down)));
    }

    #[test]
    fn repeat_guard_swallows_x11_auto_repeat_without_queueing() {
        let start = std::time::Instant::now();
        let mut guard = RepeatGuard::default();
        // X11 cannot mark repeats, so the same key arrives every ~30 ms.
        let accepted = (0..200)
            .filter(|step| {
                guard.accept(PadKey::Down, start + Duration::from_millis(step * 30))
            })
            .count();
        assert_eq!(accepted, 1, "a held arrow must send one press, not a storm");
        // A deliberate second press after release is accepted.
        assert!(guard.accept(
            PadKey::Down,
            start + Duration::from_millis(200 * 30) + REPEAT_WINDOW + Duration::from_millis(1)
        ));
        // A different key is never mistaken for the same repeat.
        assert!(guard.accept(
            PadKey::Up,
            start + Duration::from_millis(200 * 30) + REPEAT_WINDOW + Duration::from_millis(2)
        ));
    }

    #[test]
    fn maps_points_through_contain_letterboxing() {
        let frame = Size { width: 1920, height: 1080 };
        let bounds = (0.0, 0.0, 100.0, 100.0);

        assert_eq!(
            map_contained_point(bounds, frame, Point { x: 50.0, y: 21.875 }),
            Some(Point { x: 960, y: 0 })
        );
        assert_eq!(
            map_contained_point(bounds, frame, Point { x: 50.0, y: 78.124 }),
            Some(Point { x: 960, y: 1079 })
        );
    }

    #[test]
    fn rejects_points_in_letterboxes_and_invalid_sizes() {
        let frame = Size { width: 1920, height: 1080 };
        assert_eq!(
            map_contained_point((0.0, 0.0, 100.0, 100.0), frame, Point { x: 50.0, y: 10.0 }),
            None
        );
        assert_eq!(
            map_contained_point((0.0, 0.0, 0.0, 100.0), frame, Point { x: 0.0, y: 50.0 }),
            None
        );
    }

    #[test]
    fn parses_active_override_display_size() {
        assert_eq!(
            parse_display_size("Physical size: 3840x2160\nOverride size: 1920x1080\n"),
            Some(Size { width: 1920, height: 1080 })
        );
        assert_eq!(
            parse_display_size("Physical size: 3840x2160\n"),
            Some(Size { width: 3840, height: 2160 })
        );
    }

    #[test]
    fn scales_frame_pixels_to_device_input_pixels() {
        assert_eq!(
            scale_to_display(
                Point { x: 960, y: 540 },
                Size { width: 1920, height: 1080 },
                Size { width: 3840, height: 2160 }
            ),
            Some(Point { x: 1920, y: 1080 })
        );
        assert_eq!(
            scale_to_display(
                Point { x: 960, y: 540 },
                Size { width: 1920, height: 1080 },
                Size { width: 2160, height: 3840 }
            ),
            None
        );
    }

    #[test]
    fn rejects_disconnected_stale_or_frame_less_targets() {
        assert!(stream_target_valid(true, Some("tv-a"), "tv-a", true));
        assert!(!stream_target_valid(false, Some("tv-a"), "tv-a", true));
        assert!(!stream_target_valid(true, Some("tv-b"), "tv-a", true));
        assert!(!stream_target_valid(true, Some("tv-a"), "tv-a", false));
    }
    #[test]
    fn hint_stays_visible_through_stream_and_focus_transitions() {
        for state in [
            Keyboard::Active,
            Keyboard::Paused,
            Keyboard::Panel,
            Keyboard::Field,
            Keyboard::Demo,
            Keyboard::NoTv,
            Keyboard::ReadOnly,
            Keyboard::Covered,
        ] {
            assert!(state.hint_visible(), "{} must keep the overlay mounted", state.name());
        }
        assert!(!Keyboard::NotLive.hint_visible());
    }

}
