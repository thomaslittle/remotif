//! Live TV status; transport details stay in expandable diagnostics.
use crate::{
    actions::*,
    components::{self, ButtonKind},
    mirror_input::{Keyboard, KeyboardScope},
    mirroring::{Mirror, Status},
    theme::*,
    ui,
};
use gpui::{prelude::*, *};
pub fn panel(
    mirror: &Mirror,
    name: String,
    enabled: bool,
    focus: &FocusHandle,
    diagnostics: bool,
) -> impl IntoElement {
    let state = mirror.shared.lock().unwrap();
    let status = state.status;
    let message = state.message.clone();
    let level = state.level;
    drop(state);
    let summary = match status {
        Status::Idle => "Live video starts automatically while a TV screen is visible.",
        Status::Preparing => "Checking your TV before connecting video…",
        Status::Review => "Preparing the temporary video connection to this TV. Your Home and designs stay unchanged.",
        Status::Starting => "Connecting live video…",
        Status::Streaming => mirror.picture_status(),
        Status::Stopping => "Stopping video and releasing the connection…",
        Status::Fallback => "Live video is unavailable. Reconnecting automatically. See connection details for the cause.",
        Status::CleanupNeeded => "Releasing the previous video connection automatically before reconnecting.",
    };
    let keyboard = if status == Status::Streaming && mirror.is_fresh() {
        Keyboard::Active.message()
    } else {
        "Keyboard control starts when live video is running."
    };
    div().track_focus(focus).flex().flex_col().gap(px(12.))
        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("Live TV"))
        .child(div().text_size(px(13.)).truncate().child(name))
        .child(div().text_size(px(12.)).line_height(px(18.)).text_color(rgb(pal().text_2))
            .debug_selector(move || format!("mirror-status:{status:?}")).child(summary))
        .when(mirror.is_fresh(), |d| d.child(div().text_size(px(12.)).line_height(px(18.)).text_color(rgb(pal().text_2))
            .child("Click or swipe the mirrored picture where apps accept touch. Use the remote controls for TV-first apps.")))
        .child(div().debug_selector(|| "mirror-keyboard".into())
            .text_size(px(12.)).line_height(px(18.)).text_color(rgb(pal().text_2)).child(keyboard))
        .when(status == Status::CleanupNeeded, |d| d.child(components::action("mirror-stop", "Retry cleanup now", ButtonKind::Secondary, true, MirrorStop).debug_selector(|| "mirror-stop".into())))
        .child(components::action("mirror-diagnostics", if diagnostics { "Hide connection details" } else { "Connection details" }, ButtonKind::Ghost, true, MirrorDiagnostics))
        .when(diagnostics, |d| d.child(div().flex().flex_col().gap(px(8.))
            .child(div().text_size(px(12.)).line_height(px(16.)).text_color(rgb(pal().text_2)).child(message))
            .when(status == Status::Review, |d| d.children(mirror.operations().into_iter().map(|line| div().text_size(px(11.)).line_height(px(16.)).text_color(rgb(pal().text_2)).child(line))))
            .when(mirror.is_fresh(), |d| d.child(div().text_size(px(12.)).text_color(rgb(pal().text_2)).child(format!("Quality limit: {}px · {} Mb/s. End-to-end latency is not measured.", tvadb::mirror::QUALITIES[level].size, tvadb::mirror::QUALITIES[level].bitrate / 1_000_000))))
            .child(div().text_size(px(12.)).line_height(px(16.)).text_color(rgb(pal().text_2)).child("Protected apps may show black. A dark image alone does not identify protected content. Video transport and remote controls use separate supported paths."))))
        .when(!enabled, |d| d.child(div().text_size(px(12.)).text_color(rgb(pal().text_2)).child("Connect a TV to watch live video. Demo mode never connects to a TV.")))
}

/// A fixed stage hint. It never subscribes to video readiness, buffering,
/// snapshots or reconnects: the label, size, position and style are identical
/// for the whole Live TV page. Input dispatch has its own guards elsewhere.
pub fn keyboard_hint(scope: KeyboardScope) -> Option<AnyElement> {
    if !scope.state().hint_visible() {
        return None;
    }
    Some(
        div()
            .absolute()
            .right(px(16.))
            .bottom(px(FOOTER + 8.))
            .w(px(320.))
            .h(px(52.))
            .debug_selector(|| "live-keyboard".into())
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .rounded(px(RADIUS_CONTROL))
            .border(px(hairline()))
            .border_color(rgb(pal().border_strong))
            .bg(crate::window_effects::surface(pal().surface_1))
            .shadow(vec![BoxShadow {
                inset: false,
                color: alpha(0, 0.35),
                offset: point(px(0.), px(8.)),
                blur_radius: px(20.),
                spread_radius: px(0.),
            }])
            .child(ui::dot(GREEN))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(pal().text_1))
                    .debug_selector(|| "live-keyboard-label".into())
                    .child("Keyboard → TV"),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(ui::kbd("↑↓←→"))
                    .child(ui::kbd("Enter"))
                    .child(ui::kbd("Esc"))
                    .child(ui::kbd("="))
                    .child(ui::kbd("−"))
                    .child(ui::kbd("M")),
            )
            .into_any_element(),
    )
}
