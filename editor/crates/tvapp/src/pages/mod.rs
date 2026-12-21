//! One module per workspace page. Each page renders its workspace view and its
//! contextual inspector; the shell owns layout, navigation and the queue.
use super::*;
use crate::{shell::Frame, studio::Page, ui};
use bezel::icons::glyph;

mod agents;
mod apps;
mod backups;
pub mod customize_home;
mod devices;
mod design_editor;
mod designs;
mod health;
mod helpers;
mod home;
mod media;
mod presets;
mod remote;
mod system;

impl TvApp {
    pub(super) fn page_view(
        &mut self,
        page: Page,
        state: &State,
        frame: Frame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match page {
            Page::Home => self.home_page(state, frame, cx),
            Page::Cleanup => self.debloat_panel(state, cx).into_any_element(),
            Page::Mirror => self.mirror_page(state, frame, cx),
            Page::Capture => self.capture_page(frame, cx),
            Page::Remote => self.remote_page(state, frame, cx),
            Page::Health => self.health_page(frame, cx),
            Page::Devices => self.devices_page(state, frame, cx),
            Page::HomeScreen => self.home_screen_page(frame, cx),
            Page::Presets => self.presets_page(state, cx),
            Page::Designer => self.designs_page(frame, window, cx),
            Page::Launcher => self.launcher_page(frame, cx),
            Page::Privacy => self.privacy_page(state, cx),
            Page::Performance => self.performance_page(frame, cx),
            Page::Apps => self.apps_page(frame, cx),
            Page::Backups => self.backups_page(state, frame, cx),
            Page::Routines => self.routines_page(frame, cx),
            Page::Agents => self.agents_page(state, cx),
        }
    }

    pub(super) fn page_inspector(
        &mut self,
        page: Page,
        state: &State,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let _ = window;
        match page {
            Page::Home => self.home_inspector(state, cx),
            Page::HomeScreen => self.home_screen_inspector(cx),
            Page::Presets => self.presets_inspector(cx),
            Page::Designer if self.community.show => ui::body("Shared designs stay a draft until you Preview, then Apply on your own TV. Nothing from the community can change your TV by itself.").into_any_element(),
            Page::Designer if self.designs.selected.is_some() && !self.designs.library => self.designer_inspector(window, cx),
            Page::Designer => ui::body("Select a design. Edit its draft, Preview, then Apply with exact Undo. Motif uses this same selected document.").into_any_element(),
            Page::Apps => self.apps_inspector(cx),
            Page::Backups => self.backups_inspector(state, cx),
            Page::Devices => self.devices_inspector(state),
            Page::Agents => self.agents_inspector(),
            Page::Mirror => self.mirror_inspector(state),
            Page::Launcher | Page::Performance | Page::Routines => {
                self.system_inspector(page, state)
            }
            other => self.notes_inspector(other, state),
        }
    }

    pub(super) fn settings_page(
        &mut self,
        state: &State,
        frame: Frame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .debug_selector(|| "settings-page".into())
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(if frame.compact { 12. } else { 16. }))
            .child(ui::page_header(
                "System",
                "Settings",
                "Appearance, connection, phone bridge and backups.",
                frame.display,
                None,
            ))
            .child(
                // Section list on the left, one content pane (up to 640 px) on
                // the right. The pane scrolls so no control sits under the footer.
                div()
                    .id("settings-body")
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.settings_scroll)
                    .pt(px(8.))
                    .child(self.settings_panel(state, window, cx)),
            )
            .into_any_element()
    }

    pub(super) fn cleanup_page(
        &mut self,
        state: &State,
        frame: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let count = selected_count(state);
        let apps: Vec<_> = state
            .categories
            .iter()
            .filter(|category| category.enabled)
            .flat_map(|category| {
                category
                    .entries
                    .iter()
                    .filter(|entry| entry.installed && entry.enabled && !entry.already_disabled)
                    .map(move |entry| (category.id.clone(), entry.clone()))
            })
            .collect();
        let queued = self.studio.cleanup_queued;
        let catalog = runtime::catalog();
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(if frame.compact { 12. } else { 16. }))
            .child(ui::page_header(
                "Clean up",
                "Customize cleanup",
                "Choose the Home and app changes to review before applying.",
                frame.display,
                Some(
                    components::control(
                        "queue-cleanup",
                        if queued { "Queued" } else { "Add to pending" },
                        components::ButtonKind::Secondary,
                        !queued && count > 0 && self.can_queue_cleanup(state),
                    )
                    .debug_selector(|| "queue-cleanup".into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.can_queue_cleanup(&this.runtime.state()) {
                            this.studio.cleanup_queued = true;
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
                ),
            ))
            .child(self.tv(state, cx))
            // The safety note sits outside the 16:9 frame so it is never clipped.
            .when(state.demo, |d| {
                d.child(
                    ui::meta(
                        "Illustrative Home preview · your installed TV screen stays unchanged until Apply.",
                    )
                    .debug_selector(|| "cleanup-preview-note".into()),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(ui::eyebrow(&format!(
                        "{count} {} will be turned off",
                        if count == 1 { "app" } else { "apps" }
                    )))
                    .child(ui::meta("Change the plan in the inspector →")),
            )
            .child(
                ui::card()
                    .flex_1()
                    .min_h_0()
                    .id("cleanup-app-list")
                    .overflow_y_scroll()
                    .p(px(8.))
                    .flex()
                    .flex_col()
                    .children(apps.iter().enumerate().map(|(index, (category, entry))| {
                        let ask = entry.unknown || category == "ask_first" || category == "dns"
                            || catalog.entries.iter().find(|rule| rule.package == entry.id).is_none_or(|rule| rule.risk != "low");
                        ui::row_wrap(
                            ("cleanup-app", index),
                            Some(glyph::Package),
                            self.private_text(&entry.name),
                            self.private_text(&entry.explanation),
                        )
                        .child(if ask {
                            ui::badge("Ask first", ui::Tone::Amber)
                        } else {
                            ui::badge("Supported rule", ui::Tone::Neutral)
                        })
                    }))
                    .when(apps.is_empty(), |d| {
                        d.child(ui::empty_state(
                            glyph::CircleCheck,
                            if self.connected(state) {
                                "Nothing to turn off"
                            } else {
                                "Connect your TV to see its apps"
                            },
                            "Choose a cleanup style in the inspector.",
                            None,
                        ))
                    }),
            )
            .into_any_element()
    }
}
