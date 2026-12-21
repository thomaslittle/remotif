//! Native owner visual-mode controls; never exposed as an MCP grant operation.
use crate::*;
impl TvApp {
    pub(crate) fn visual_permissions_panel(&self, state: &crate::runtime::State) -> AnyElement {
        let c = &self.visual_edit_control;
        let ready = !state.busy && !state.demo && self.connected(state) && !c.busy();
        let label = match c.known {
            Some(true) => "Allowed for this TV",
            Some(false) => "Ask each time",
            None => "Ask each time unless the owner has allowed visual mode",
        };
        ui::inner_group().flex().flex_col().gap(px(8.))
   .child(ui::title("Visual edits"))
   .child(ui::body(label))
   .child(ui::meta("Allow connected Remotif MCP clients to apply layout, color, type and decoration to this physical TV without another review, with exact Undo and a screenshot. Enable only for trusted agents. The fixed validated NASA moon source is included on launcher 22+. Accounts, other data sources and URLs, installs, services, security and destructive changes still need confirmation."))
   .when(!c.message.is_empty(),|d|d.child(ui::meta(c.message.clone())))
   .when(!c.has_prompt(),|d|d.child(div().flex().gap(px(8.))
    .child(components::action("visual-mode-review","Review owner setting",components::ButtonKind::Secondary,ready,VisualPermissionPrepare))
    .child(components::action("visual-mode-off","Turn off",components::ButtonKind::Secondary,ready,VisualPermissionDisable))))
   .when(c.has_prompt(),|d|d.child(div().flex().flex_col().gap(px(8.))
    .child(ui::body("This is a persistent permission for the verified selected TV and connected Remotif MCP clients. It does not approve an already-pending native review."))
    .child(div().flex().gap(px(8.))
      .child(components::action("visual-mode-cancel","Cancel",components::ButtonKind::Secondary,ready,VisualPermissionCancel))
      .child(components::action("visual-mode-allow","Allow visual edits for this TV",components::ButtonKind::Primary,ready,VisualPermissionEnable)))))
   .into_any_element()
    }
}
