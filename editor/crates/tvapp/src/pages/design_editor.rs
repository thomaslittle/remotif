//! Settings & recovery for the selected design: return to classic Home and the
//! legacy classic Home settings operation. Apply and exact Undo keep their gates.
use super::*;

impl TvApp {
    /// Classic (pre-design) Home settings: a separate legacy TV operation, collapsed.
    fn designs_classic_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.runtime.state().busy;
        ui::disclosure(
            "designs-classic-home",
            "Classic Home settings",
            "Legacy night-sky layout and screensaver",
            false,
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(8.))
                .max_w(px(720.))
                .child(ui::body("The night-sky settings operation replaces classic Home's dock with Spotify, Netflix, Twitch and Plex; sets a quote and solid navy background; selects its screensaver; and opens classic Home. It is not a design template."))
                .child(
                    components::control("designs-legacy-review", "Review legacy settings change…", components::ButtonKind::Secondary, !busy)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.designs.legacy_review = true;
                            cx.notify();
                        })),
                )
                .when(self.designs.legacy_review, |d| {
                    d.child(ui::body(format!(
                        "Target: {}. This replaces the layout and screensaver settings and switches the visible Home. An exact device-bound recovery record is saved first.",
                        self.tv_name(&self.runtime.state())
                    )))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(components::action("designs-legacy-confirm", "Apply legacy Home settings", components::ButtonKind::Primary, !busy, PushHome))
                            .child(
                                components::control("designs-legacy-cancel", "Cancel", components::ButtonKind::Secondary, true).on_click(cx.listener(|this, _, _, cx| {
                                    this.designs.legacy_review = false;
                                    cx.notify();
                                })),
                            ),
                    )
                })
                .child(components::action("designs-legacy-undo", "Restore legacy Home settings…", components::ButtonKind::Secondary, !busy, UndoHome)),
        )
        .into_any_element()
    }
    /// Settings & recovery for the selected design.
    pub(super) fn designs_settings(&mut self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("designs-settings-scroll")
            .overflow_y_scroll()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(SECTION_GAP))
            .when(self.designs.selected.is_some(), |d| {
                d.child(ui::section_block(
                    "Return to classic Home",
                    None,
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(8.))
                        .max_w(px(720.))
                        .child(ui::meta("Removes the applied whole-Home design and opens classic Home. Your document and personal saved designs remain available; the existing exact design backup can be restored."))
                        .child(
                            components::control("designs-clear-review", "Review removing the applied design…", components::ButtonKind::Secondary, !self.runtime.state().busy)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.designs.clear_review = true;
                                    cx.notify();
                                })),
                        )
                        .when(self.designs.clear_review, |d| {
                            d.child(ui::body(format!("Target: {}. Clear the stored design and switch the visible Home?", self.tv_name(&self.runtime.state()))))
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(8.))
                                        .child(components::control("designs-clear-confirm", "Clear design from TV", components::ButtonKind::Primary, self.designer_can_apply()).on_click(cx.listener(|this, _, _, cx| {
                                            if this.designs.clear_review {
                                                this.designs.clear_review = false;
                                                this.designer_tv_op(crate::designer::TvOp::Classic, None, cx);
                                            }
                                        })))
                                        .child(components::control("designs-clear-cancel", "Cancel", components::ButtonKind::Secondary, true).on_click(cx.listener(|this, _, _, cx| {
                                            this.designs.clear_review = false;
                                            cx.notify();
                                        }))),
                                )
                        }),
                ))
            })
            .child(self.designs_classic_settings(cx))
            .into_any_element()
    }
}
