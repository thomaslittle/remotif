//! Ready-made Home styles.
//!
//! A style changes the Home background and the screensaver colour through the
//! reviewed native Home plan; it never replaces the layout, dock or apps.
//! Whole-Home layout documents live on the Designs page, so this page does not
//! host a second editor or a retired scene library.
use super::*;
use components::{self as c, ButtonKind as Kind};

#[derive(Default)]
pub struct Presets {
    pub community_preview: Option<usize>,
}

impl Presets {
    pub fn new() -> Self {
        Self::default()
    }
}

impl TvApp {
    pub(super) fn presets_actions(
        &self,
        root: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        root.on_action(cx.listener(|this, _: &OpenStyles, window, cx| {
            this.dismiss_mirror(window, cx);
            this.set_settings(false);
            this.palette = false;
            this.go(studio::Page::Presets, window, cx);
            cx.notify();
        }))
        .on_action(cx.listener(|this, action: &PreviewCommunityHome, _, cx| {
            if !this.runtime.state().busy
                && !this.agent_bridge.busy
                && community_presets::get(action.index).is_some()
            {
                this.agent_bridge.cancel_home_preview();
                this.agent_bridge.message.clear();
                this.presets.community_preview = Some(action.index);
            }
            cx.notify();
        }))
        .on_action(cx.listener(|this, action: &ApplyCommunityHome, _, cx| {
            if !this.runtime.state().busy
                && this.presets.community_preview == Some(action.index)
                && let Some(preset) = community_presets::get(action.index)
            {
                this.agent_bridge.apply_community_home(
                    &this.runtime,
                    community_presets::layout(preset),
                    preset.name,
                );
            }
            cx.notify();
        }))
        .on_action(cx.listener(|this, _: &ReviewCommunityHome, _, cx| {
            if let Some(preset) = self_community_preset(this) {
                this.agent_bridge
                    .request_community_home_review(&this.runtime, preset);
            }
            cx.notify();
        }))
    }

    pub(super) fn presets_panel(&self, state: &State, _cx: &mut Context<Self>) -> impl IntoElement {
        let enabled = !state.busy && !self.agent_bridge.busy;
        let mut list = div()
            .w(px(260.))
            .flex_shrink_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(ui::label("Home styles"))
            .child(muted(
                "Ready-made colour moods. Your layout, dock and apps stay as they are.",
            ))
            .children(
                community_presets::PRESETS
                    .iter()
                    .enumerate()
                    .map(|(index, preset)| {
                        c::action(
                            ("community-home", index),
                            preset.name,
                            Kind::Secondary,
                            enabled,
                            PreviewCommunityHome { index },
                        )
                        .truncate()
                        .min_w_0()
                        .justify_start()
                        .when(self.presets.community_preview == Some(index), |d| {
                            d.bg(crate::window_effects::surface(pal().surface_2)).text_color(rgb(pal().text_1))
                        })
                        .debug_selector(move || format!("community-home-{index}"))
                    }),
            )
            .child(div().pt(px(12.)).child(ui::label("Something bigger")))
            .child(c::action(
                "presets-open-designer",
                "Design a whole Home",
                Kind::Ghost,
                true,
                crate::designer::DesignerOpen {
                    design: String::new(),
                },
            ))
            .self_start()
            .debug_selector(|| "presets-open-designer".into());
        let _ = &mut list;

        let preview = if let Some(preset) = self.presets.community_preview.and_then(community_presets::get) {
            let color =
                u32::from_str_radix(preset.home.trim_start_matches('#'), 16).unwrap_or(0x17191d);
            let source_url = preset.source_url;
            let has_plan = self.agent_bridge.community_home_matches(preset);
            let mut panel = ui::pane()
                .debug_selector(|| "community-home-preview".into())
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(px(10.))
                .p(px(14.))
                .child(display_heading(preset.name, 18.));
            if has_plan {
                panel = panel.child(self.live_home_review_panel(state));
                if self.agent_bridge.home_pending.is_none() {
                    panel = panel.child(
                        c::action(
                            "review-community-home",
                            "Review changes",
                            Kind::Primary,
                            enabled,
                            ReviewCommunityHome,
                        )
                        .debug_selector(|| "review-community-home".into())
                        .self_start(),
                    );
                }
            } else {
                panel = panel
                    .child(ui::body(preset.mood.to_string()))
                    .child(
                        div()
                            .h(px(150.))
                            .flex_shrink_0()
                            .rounded(px(10.))
                            .p(px(16.))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .bg(rgb(color))
                            .child(
                                div()
                                    .flex()
                                    .items_start()
                                    .justify_between()
                                    .child(ui::eyebrow("PALETTE PREVIEW"))
                                    .child(
                                        div()
                                            .text_size(px(22.))
                                            .text_color(rgb(0xf6f7f8))
                                            .child("8:42"),
                                    ),
                            )
                            .child(div().flex().gap(px(8.)).children(
                                ["Video", "Music", "Photos"].map(|name| {
                                    div()
                                        .flex_1()
                                        .h(px(40.))
                                        .rounded(px(7.))
                                        .bg(alpha(0xffffff, 0.16))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_color(rgb(0xf6f7f8))
                                        .text_size(px(13.))
                                        .child(name)
                                }),
                            )),
                    )
                    .child(ui::body(
                        "Changes the Home background and screensaver colour. Your apps, dock and widgets stay as they are.",
                    ))
                    .child(muted(preset.provenance))
                    .child(
                        c::control(
                            "community-source",
                            format!("Inspired by {}", preset.source_name),
                            Kind::Secondary,
                            true,
                        )
                        .self_start()
                        .on_click(move |_, _, cx| cx.open_url(source_url)),
                    )
                    .child(div().flex_1())
                    .when(!self.agent_bridge.message.is_empty(), |d| {
                        d.child(muted(&self.agent_bridge.message))
                    })
                    .child(
                        c::action(
                            "preview-community-home",
                            "Apply style",
                            Kind::Primary,
                            enabled,
                            ApplyCommunityHome {
                                index: self.presets.community_preview.unwrap_or_default(),
                            },
                        )
                        .debug_selector(|| "preview-community-home".into())
                        .self_start(),
                    );
            }
            panel.into_any_element()
        } else {
            ui::pane()
                .flex_1()
                .child(ui::empty_state(
                    bezel::icons::glyph::Layers,
                    "Choose a style to preview",
                    "A style shows its colours here first. Nothing reaches your TV until you review and confirm.",
                    None,
                ))
                .into_any_element()
        };

        div()
            .debug_selector(|| "presets-pane".into())
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(16.))
            .child(ui::page_header(
                "Make it yours",
                "Home styles",
                "Start from a colour mood, then preview and review before anything changes.",
                self.grid.headline,
                None,
            ))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(20.))
                    .child(list)
                    .child(preview),
            )
    }
}

fn self_community_preset(app: &TvApp) -> Option<&'static community_presets::CommunityPreset> {
    app.presets
        .community_preview
        .and_then(community_presets::get)
}
