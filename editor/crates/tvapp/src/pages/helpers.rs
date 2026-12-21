//! Rows and inspectors shared by preview pages. Every control queues a change
//! in the pending tray; nothing reaches a TV from here.
use super::*;
use crate::studio::Page;

impl TvApp {
    /// Default inspector: what the page does, what is queued from it, and
    /// whether its data is real.
    pub(super) fn notes_inspector(&self, page: Page, state: &State) -> AnyElement {
        // Only pages whose controls can queue a change say anything about the
        // pending tray. Read-only pages never do.
        if !(state.demo && can_queue(page)) {
            let mut panel = div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(ui::eyebrow(page.label()))
                .child(ui::body(page_note(page)));
            if state.demo {
                panel = panel.child(ui::notice(
                    ui::NoticeTone::Info,
                    "Demo data. Nothing on this page comes from a TV.",
                    None,
                ));
            } else {
                let detail = match page {
                    Page::Remote => Some(
                        "Remote buttons act on the selected TV immediately. Use the TV screen to check the result.",
                    ),
                    Page::Capture => Some(
                        "Capture the selected TV's screen and save the result on this computer. Protected content may appear black.",
                    ),
                    Page::Health => Some(
                        "Storage, memory, network and thermal information loads when your TV connects. Use Refresh for a newer snapshot.",
                    ),
                    _ => None,
                };
                panel = panel.child(
                    ui::badge(
                        if self.connected(state) {
                            "Connected TV"
                        } else {
                            "Connect a TV"
                        },
                        ui::Tone::Neutral,
                    )
                    .self_start(),
                );
                if let Some(detail) = detail {
                    panel = panel.child(ui::divider()).child(ui::meta(detail));
                }
            }
            return panel.into_any_element();
        }
        let queued: Vec<_> = self
            .queue(state)
            .into_iter()
            .filter(|item| item.page == page)
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(ui::eyebrow(page.label()))
            .child(ui::body(page_note(page)))
            .child(ui::notice(
                ui::NoticeTone::Info,
                "Demo data. Choices here stay in this preview.",
                None,
            ))
            .child(ui::divider())
            .child(ui::eyebrow("Queued from this page"))
            .children(queued.iter().map(|item| {
                div()
                    .flex()
                    .flex_col()
                    .child(ui::title(item.title.clone()))
                    .child(ui::meta(format!("{} → {}", item.from, item.to)))
            }))
            .when(queued.is_empty(), |d| d.child(ui::meta("Nothing queued yet.")))
            .child(ui::divider())
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .child(ui::icon(glyph::ShieldCheck))
                    .child(
                        ui::meta(
                            "Changes wait in the pending tray. Nothing reaches your TV until you confirm.",
                        )
                        .flex_1()
                        .min_w_0(),
                    ),
            )
            .into_any_element()
    }

    /// A switch row for a preview setting. Clicking queues the change.
    pub(super) fn setting_row(
        &self,
        key: &'static str,
        page: Page,
        name: &'static str,
        description: &'static str,
        risk: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let on = self.studio.value(key) == "On";
        let pending = self.studio.is_pending(key);
        ui::row(
            SharedString::from(format!("row-{key}")),
            None,
            name,
            description,
        )
        .debug_selector(move || format!("row-{key}"))
        .cursor_pointer()
        .when(pending, |d| d.child(ui::badge("Pending", ui::Tone::Amber)))
        .when_some(risk, |d, risk| d.child(ui::badge(risk, ui::Tone::Amber)))
        .child(components::switch(
            SharedString::from(format!("switch-{key}")).into(),
            on,
            true,
        ).tab_stop(true).accessibility_label(name).on_change(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.studio.toggle(key, page, name);
            cx.notify();
        })))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.studio.toggle(key, page, name);
            cx.notify();
        }))
    }

    /// A row with a segmented choice on the right. Choosing queues the change.
    pub(super) fn choice_row(
        &self,
        key: &'static str,
        page: Page,
        name: &'static str,
        description: &'static str,
        options: &'static [&'static str],
        cx: &mut Context<Self>,
    ) -> Div {
        let pending = self.studio.is_pending(key);
        div()
            .debug_selector(move || format!("row-{key}"))
            .min_h(px(56.))
            .px(px(12.))
            .py(px(8.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(ui::title(name).font_weight(FontWeight::MEDIUM))
                    .child(ui::meta(description)),
            )
            .when(pending, |d| d.child(ui::badge("Pending", ui::Tone::Amber)))
            .child(
                div()
                    .w(px(64. * options.len() as f32 + 16.))
                    .flex_shrink_0()
                    .child(self.segment_for(key, page, name, options, cx)),
            )
    }

    /// Full-width segmented choice for the inspector.
    pub(super) fn inspector_choice(
        &self,
        key: &'static str,
        name: &'static str,
        options: &'static [&'static str],
        cx: &mut Context<Self>,
    ) -> Div {
        self.segment_for(key, self.studio.page, name, options, cx)
    }

    fn segment_for(
        &self,
        key: &'static str,
        page: Page,
        name: &'static str,
        options: &'static [&'static str],
        cx: &mut Context<Self>,
    ) -> Div {
        let value = self.studio.value(key);
        let selected = options.iter().position(|o| *o == value).unwrap_or(0);
        let this = cx.entity().downgrade();
        ui::segmented(key, options, selected, move |index, _, cx| {
            let _ = this.update(cx, |this, cx| {
                this.studio.propose(key, page, name, options[index], 6);
                cx.notify();
            });
        })
    }
}

/// Section of setting rows inside one card.
pub fn section(label: &'static str, rows: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(ui::eyebrow(label))
        .child(ui::card().p(px(4.)).flex().flex_col().children(rows))
}

fn page_note(page: Page) -> &'static str {
    match page {
        Page::Mirror => "Near-realtime view of your TV. Protected apps such as Netflix show black.",
        Page::Remote => {
            "Control your TV from this computer with the keyboard, mouse or the on-screen pad."
        }
        Page::Capture => "Capture stills and clips of your TV for sharing or bug reports.",
        Page::Health => "Storage, memory, temperature and Wi-Fi, with a plain-language report.",
        Page::Devices => "Every TV in your home, with one setup you can push to all of them.",
        Page::HomeScreen => "Widgets, app row and wallpaper for the Remotif launcher.",
        Page::Presets => "Ready-made Home colour styles. Review before applying.",
        Page::Designer => "Move widgets, change fonts, colors, backgrounds and motion, then apply.",
        Page::Launcher => "Make Remotif your TV’s Home screen, or go back to stock in one click.",
        Page::Cleanup => "Turn off preinstalled apps per user. Every change is backed up first.",
        Page::Privacy => "Ad ID, recommendation services, sponsored rows and Private DNS.",
        Page::Performance => "Animation speed, screensaver and sleep timers, and display options.",
        Page::Apps => "Installed apps with their storage. Drop an APK here to install it.",
        Page::Backups => "A snapshot is saved before every change.",
        Page::Routines => "A clock for the snappier routine. It stays off until you arm it.",
        Page::Agents => "Give your own coding agent a safe, confirmed way to change your TV.",
        Page::Home => "Your TV at a glance.",
    }
}

/// Pages whose demo controls can queue a pending change.
pub(super) fn can_queue(page: Page) -> bool {
    matches!(
        page,
        Page::HomeScreen
            | Page::Presets
            | Page::Launcher
            | Page::Performance
            | Page::Routines
            | Page::Apps
            | Page::Designer
    )
}

/// Wrap demo imagery in the shared dashed frame with its one provenance caption.
/// `width` is the inner image width; the frame adds 8 px.
pub(super) fn demo_frame(content: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .p(px(3.))
                .rounded(px(RADIUS))
                .border(px(hairline()))
                .border_dashed()
                .border_color(rgb(pal().border_strong))
                .child(content),
        )
        .child(ui::provenance(ui::Provenance::Demo, None))
}

/// Refresh glyph (Lucide rotate-cw geometry); the bundled set has none.
pub(super) const REFRESH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/></svg>"#;

/// One demo TV health report, shared by Overview and Health. Same line format
/// as `tvadb::health::format_health`; the storage fraction is the used share.
pub(super) const DEMO_HEALTH: &str = "Storage|4.8 GB free of 16.0 GB|0.700\nMemory|640 MB free of 2048 MB|0.688\nWi-Fi|-52 dBm|0.633\nTemperature|Status 0\nLog|12 recent lines, 0 ANR, 0 low-memory";

impl TvApp {
    /// The health report behind both Overview and Health: the demo sample in
    /// demo mode, the last TV read otherwise.
    pub(super) fn health_report(&self, state: &State) -> String {
        if state.demo {
            DEMO_HEALTH.to_owned()
        } else {
            self.runtime.health_text.lock().unwrap().clone()
        }
    }
}
