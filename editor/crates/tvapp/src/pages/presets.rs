//! Shell route for ready-made Home styles.
//!
//! The panel itself lives in `presets_library`; whole-Home layout documents open
//! on the Designs page, so this route stays a small, single-purpose gallery.
use super::*;

impl TvApp {
    pub(super) fn presets_page(&mut self, state: &State, cx: &mut Context<Self>) -> AnyElement {
        self.presets_panel(state, cx).into_any_element()
    }

    pub(super) fn presets_inspector(&self, _cx: &mut Context<Self>) -> AnyElement {
        ui::body(
            "A Home style changes the background and screensaver colour through the reviewed native Home plan. Whole-Home layouts open on the Designs page.",
        )
        .into_any_element()
    }
}
