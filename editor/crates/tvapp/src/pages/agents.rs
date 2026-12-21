//! Shell route for the implemented native Agent controller.
use super::*;
impl TvApp {
    pub(super) fn agents_page(&self, state: &State, cx: &Context<Self>) -> AnyElement {
        if self.agent_docked || self.agent_motion.value() > 0. {
            return div().flex().flex_col().gap(px(16.))
                .child(ui::heading("Motif is beside you"))
                .child(ui::body("Keep working in any page while your conversation stays open in the Motif panel."))
                .child(components::action("agent-return-home", "Open Home", components::ButtonKind::Secondary, true,
                    Navigate { page: Page::Home }))
                .into_any_element();
        }
        self.agent_panel(state, cx).into_any_element()
    }
    pub(super) fn agents_inspector(&self) -> AnyElement {
        ui::body("Review requests and exact Undo in the Motif workspace.").into_any_element()
    }
}
