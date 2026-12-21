//! First-connection onboarding: Find → Enable → Allow → Backup, then the app.
//! It reuses the existing guarded connect, pairing and setup-guide controls.
use super::*;
use crate::ui;
use bezel::icons::glyph;
use components::{self as c, ButtonKind as Kind};

const STEPS: [&str; 4] = ["Find", "Enable", "Allow", "Backup"];

impl TvApp {
    fn onboarding_step(&self, state: &State) -> usize {
        let tv = self.selected_tv(state);
        if state.phase == Phase::Found && tv.is_some_and(|tv| tv.state == "device") {
            3
        } else if tv.is_some_and(|tv| tv.state == "unauthorized" || tv.state == "pairing") {
            2
        } else if !self.setup_started {
            0
        } else {
            match self.setup_step {
                0 => 0,
                1 | 2 => 1,
                _ => 2,
            }
        }
    }

    pub(super) fn onboarding(
        &mut self,
        state: &State,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let step = self.onboarding_step(state);
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height);
        let display = if height >= 860. { 72. } else { 56. };
        let column = width - 2. * 48. - 48. - 400.;
        let available = height - TITLEBAR - FOOTER - 40. - 40. - 32. - (display + 72.) - 24.;
        self.grid.preview_w = column.min(available.max(200.) * 16. / 9.).max(240.);
        self.grid.row_h = self.grid.preview_w * 9. / 16.;
        self.grid.page_x = 48.;
        let elapsed = self.phase_started.elapsed().as_secs();
        let (title, subtitle) = match step {
            0 if elapsed >= 45 => (
                "Need a hand?",
                "Pick your TV brand and we’ll walk through it together.",
            ),
            0 if elapsed >= 15 => (
                "Still looking…",
                "Keep your TV awake and on the same Wi-Fi as this computer.",
            ),
            0 => (
                "Connect your TV.",
                "Then Home. Remotif looks for Google TV and Android TV on your Wi-Fi.",
            ),
            1 => (
                "Turn on developer mode.",
                "A hidden switch on your TV lets this computer connect. No root needed.",
            ),
            2 => (
                "Allow this computer.",
                "Your TV asks once. Choose Always allow, then OK.",
            ),
            _ => (
                "Your TV is ready.",
                "Remotif saves a backup before every change, so you can always go back.",
            ),
        };
        // Manual connection lives in Settings > Connection, which replaces this view.
        let panel = if step == 3 {
            self.backup_step(state, cx).into_any_element()
        } else if state.phase == Phase::Error {
            self.error(state, cx).into_any_element()
        } else if step == 2 && self.selected_tv(state).is_some() {
            self.allow_waiting().into_any_element()
        } else {
            self.connect_panel(state, cx).into_any_element()
        };
        let has_frame = state.demo
            || self.live_image.is_some()
            || self.previous_image.is_some()
            || self.before_memory.is_some()
            || self.after_memory.is_some()
            || state.before.is_some()
            || state.after.is_some()
            || state.preview.is_some();
        let illustration = if step == 3 && !has_frame {
            self.tv_placeholder(state).into_any_element()
        } else if step == 3 || (step == 0 && !self.setup_started) {
            self.tv(state, cx).into_any_element()
        } else {
            let (_, labels) = setup_picture(self.brand, self.setup_step.min(3));
            tv_menu(
                &labels,
                self.grid.preview_w,
                self.grid.row_h,
                setup::guide(self.brand).label,
            )
            .into_any_element()
        };
        div()
            .id("onboarding")
            .debug_selector(|| "onboarding".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(48.))
            .py(px(32.))
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(stepper(step))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(48.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(24.))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.))
                                    .child(ui::eyebrow(&format!("Step {} of 4", step + 1)))
                                    .child(ui::display(title, display))
                                    .child(ui::body(subtitle)),
                            )
                            .child(illustration),
                    )
                    .child(
                        ui::card()
                            .w(px(400.))
                            .flex_shrink_0()
                            .p(px(24.))
                            .flex()
                            .flex_col()
                            .gap(px(16.))
                            .when(self.onboarding_forced, |d| {
                                d.child(
                                    c::control(
                                        "onboarding-back",
                                        "Back to Remotif",
                                        Kind::Ghost,
                                        true,
                                    )
                                    .self_start()
                                    .on_click(cx.listener(
                                        |this, _, window, cx| {
                                            this.onboarding_forced = false;
                                            this.focus.focus(window, cx);
                                            cx.notify();
                                        },
                                    )),
                                )
                            })
                            .child(panel),
                    ),
            )
            .into_any_element()
    }


    /// Step 4 with no screenshot yet: an illustrated TV, never an empty frame.
    fn tv_placeholder(&self, state: &State) -> Div {
        let connected = self.selected_tv(state).is_some_and(|tv| tv.state == "device");
        div()
            .debug_selector(|| "onboarding-tv-placeholder".into())
            .w(px(self.grid.preview_w))
            .h(px(self.grid.row_h))
            .flex_shrink_0()
            .rounded(px(RADIUS_MEDIA))
            .border(px(hairline()))
            .border_color(rgb(pal().border))
            .bg(rgb(pal().preview))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .child(
                div()
                    .size(px(56.))
                    .rounded(px(RADIUS))
                    .bg(crate::window_effects::surface(pal().surface_2))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ui::icon(glyph::Tv).size(px(28.)).text_color(rgb(pal().text_2))),
            )
            .child(ui::title("Your TV"))
            .child(
                ui::meta(if connected {
                    "Connected. A screenshot of your Home screen appears here once Remotif has one."
                } else {
                    "A screenshot of your Home screen appears here once your TV is connected."
                })
                .max_w(px(320.))
                .text_center(),
            )
    }

    /// The first-run card: brand picker, then the settings path as breadcrumb
    /// text. The page title already says "Need a hand?", so the card names the
    /// brand and step instead of repeating it.
    fn connect_panel(&self, state: &State, _cx: &mut Context<Self>) -> impl IntoElement {
        let guide = setup::guide(self.brand);
        let elapsed = self.phase_started.elapsed().as_secs();
        let guiding = self.setup_started || elapsed >= 45;
        let step = self.setup_step.min(3);
        let (instruction, labels) = setup_picture(self.brand, step);
        let title = if guiding {
            format!("{} · step {} of 4", guide.label, step + 1)
        } else {
            "Choose your TV brand".to_owned()
        };
        let path = labels
            .iter()
            .skip(labels.len().saturating_sub(3))
            .copied()
            .collect::<Vec<_>>()
            .join(" › ");
        let status = if guide.verified {
            "Setup checked for this TV."
        } else if self.brand == 0 {
            "Tested Bravia connection. Setup switch still needs checking."
        } else {
            "Not tested yet. These steps may differ on your TV."
        };
        let source = guide.source;
        div()
            .flex()
            .flex_col()
            .gap(px(STACK))
            .child(ui::heading(title))
            .when(
                self.runtime.access == runtime::DeviceAccess::Offline && !state.demo,
                |d| {
                    d.child(muted(
                        "TV connections are off in this preview. Setup controls and guides still work.",
                    ))
                },
            )
            .when(!guiding, |d| {
                d.child(muted("Keep your TV awake and on the same Wi-Fi.")).child(
                    div().flex().flex_col().gap(px(STACK_TIGHT)).children(
                        BRANDS.chunks(3).enumerate().map(|(row, labels)| {
                            div().flex().gap(px(STACK_TIGHT)).children(
                                labels.iter().enumerate().map(move |(col, label)| {
                                    let i = row * 3 + col;
                                    let selected = self.brand == i;
                                    button(("brand", i), *label)
                                        .debug_selector(move || format!("brand-{i}"))
                                        .flex_1()
                                        .min_w_0()
                                        .h(px(40.))
                                        .when(selected, |d| {
                                            d.bg(rgb(pal().amber_tint))
                                                .border_color(rgb(pal().focus))
                                                .font_weight(FontWeight::SEMIBOLD)
                                        })
                                        .on_click(trigger(ChooseBrand { index: i }))
                                }),
                            )
                        }),
                    ),
                )
            })
            .when(guiding, |d| {
                d.child(
                    div()
                        .debug_selector(|| "setup-path".into())
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .text_color(rgb(pal().text_1))
                        .child(path.clone()),
                )
                .child(muted(instruction))
            })
            .child(ui::meta(status))
            .child(
                c::control(
                    "primary",
                    if guiding {
                        if step == 3 { "Look for my TV" } else { "Next step" }
                    } else {
                        "Show setup steps"
                    },
                    Kind::Secondary,
                    true,
                )
                .w_full()
                .track_focus(&self.connect_focus)
                .debug_selector(|| "setup-next".into())
                .on_click(trigger(SetupNext)),
            )
            .child(
                button("manual-toggle", "Enter TV address")
                    .track_focus(&self.manual_focus)
                    .debug_selector(|| "manual-toggle".into())
                    .w_full()
                    .py(px(INSET))
                    .border_0()
                    .on_click(trigger(ManualConnection)),
            )
            .child(
                div()
                    .id("setup-source")
                    .debug_selector(|| "setup-source".into())
                    .self_start()
                    .tab_index(0)
                    .cursor_pointer()
                    .rounded(px(RADIUS_CONTROL))
                    .focus_visible(crate::theme::focus_ring)
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(pal().text_2))
                    .underline()
                    .child(format!("About these steps · {}", guide.checked_on))
                    .on_click(move |_, _, cx| cx.open_url(source)),
            )
            // While guiding, the preview already says it is looking for the TV.
            .when(!guiding, |d| {
                d.child(ui::meta(if state.phase == Phase::Searching {
                    "Looking for your TV while you read…"
                } else {
                    "Choose your TV brand to begin."
                }))
            })
    }

    /// Step 4: read the TV's current setup and save it on this computer before
    /// the app opens. Only a verified backup enables Open Remotif.
    fn backup_step(&self, state: &State, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::runtime::FirstBackup;
        let backed_up = self.has_backup(state);
        let saving = state.first_backup == FirstBackup::Saving;
        let failure = match &state.first_backup {
            FirstBackup::Failed(error) => Some(self.private_text(error)),
            _ => None,
        };
        div()
            .debug_selector(|| "onboarding-backup".into())
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .size(px(40.))
                            .rounded(px(RADIUS))
                            .bg(crate::window_effects::surface(pal().surface_2))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ui::icon(glyph::Tv)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(ui::title(self.tv_name(state)))
                            .child(ui::badge("Connected", ui::Tone::Success).self_start()),
                    ),
            )
            .child(ui::divider())
            .child(ui::eyebrow("Your first backup"))
            .child(ui::body(if backed_up {
                "A backup of this TV’s apps, Home screen and settings is saved on this computer."
            } else if saving {
                "Reading your TV’s apps, Home screen and settings. Nothing on the TV is changed."
            } else {
                "Before Remotif opens, it reads your TV’s apps, Home screen and settings and saves them on this computer. Nothing on the TV is changed."
            }))
            .when(state.demo, |d| {
                d.child(ui::meta("Demo TV: the backup is simulated and nothing is saved."))
            })
            .when_some(failure, |d, error| {
                d.child(
                    div()
                        .debug_selector(|| "first-backup-error".into())
                        .flex()
                        .items_start()
                        .gap(px(8.))
                        .child(ui::icon(glyph::TriangleAlert).text_color(rgb(pal().danger)))
                        .child(ui::meta(error).text_color(rgb(pal().text_1)).flex_1().min_w_0()),
                )
            })
            .when(backed_up, |d| {
                d.child(
                    div()
                        .debug_selector(|| "first-backup-saved".into())
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(check_line("Backup saved and read back"))
                        .child(check_line("Preview and confirm each change"))
                        .child(check_line("One-click undo")),
                )
            })
            .when(!backed_up, |d| {
                d.child(
                    c::control(
                        "save-first-backup",
                        if saving {
                            "Saving backup…"
                        } else if state.first_backup == FirstBackup::Idle {
                            "Save first backup"
                        } else {
                            "Try again"
                        },
                        Kind::Primary,
                        !saving && !state.busy,
                    )
                    .debug_selector(|| "save-first-backup".into())
                    .w_full()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !saving {
                            this.runtime.save_first_backup();
                        }
                        cx.notify();
                    })),
                )
            })
            .child(
                c::action(
                    "finish-onboarding",
                    "Go to Home",
                    if backed_up { Kind::Primary } else { Kind::Secondary },
                    backed_up,
                    FinishOnboarding,
                )
                .debug_selector(|| "finish-onboarding".into())
                .w_full(),
            )
            .when(!backed_up, |d| {
                d.child(
                    ui::meta(if saving {
                        "Available when the backup is saved."
                    } else {
                        "Save the first backup to continue."
                    })
                    .debug_selector(|| "finish-onboarding-reason".into())
                    .text_center(),
                )
            })
    }
}

fn check_line(text: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(ui::icon(glyph::Check).text_color(rgb(pal().success)))
        .child(ui::body(text).text_color(rgb(pal().text_1)))
}

/// Four 2px bars with uppercase labels. Completed steps are off-white, the
/// current step amber.
pub fn stepper(current: usize) -> Div {
    div()
        .debug_selector(|| "onboarding-stepper".into())
        .flex()
        .gap(px(8.))
        .children(STEPS.iter().enumerate().map(|(index, label)| {
            let (bar, ink) = if index == current {
                (ACCENT, pal().text_1)
            } else if index < current {
                (pal().text_1, pal().text_2)
            } else {
                (pal().border_strong, pal().text_3)
            };
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().h(px(2.)).w_full().bg(rgb(bar)))
                .child(ui::eyebrow(label).text_color(rgb(ink)))
        }))
}

/// TV-side illustration: the settings path the user follows on the TV.
fn tv_menu(labels: &[&'static str], width: f32, height: f32, brand: &str) -> Div {
    let last = labels.len().saturating_sub(1);
    div()
        .w(px(width))
        .h(px(height))
        .flex_shrink_0()
        .rounded(px(RADIUS_MEDIA))
        .border(px(hairline()))
        .border_color(rgb(pal().border))
        .bg(rgb(pal().preview))
        .overflow_hidden()
        .flex()
        .child(
            div()
                .w(relative(0.38))
                .h_full()
                .p(px(24.))
                .flex()
                .flex_col()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(ui::eyebrow("On your TV"))
                        .child(
                            div()
                                .text_size(px(28.))
                                .line_height(px(36.))
                                .font_weight(FontWeight(300.))
                                .child(labels.first().copied().unwrap_or("Settings")),
                        ),
                )
                .child(ui::meta(format!("{brand} · illustration"))),
        )
        .child(
            div()
                .flex_1()
                .h_full()
                .bg(crate::window_effects::surface(pal().surface_1))
                .p(px(16.))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(8.))
                .children(labels.iter().enumerate().skip(1).map(|(index, label)| {
                    let current = index == last;
                    div()
                        .h(px(48.))
                        .px(px(16.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .rounded(px(RADIUS))
                        .text_size(px(15.))
                        .line_height(px(20.))
                        .text_color(rgb(if current { ON_PRIMARY } else { pal().text_2 }))
                        .bg(if current { rgb(pal().text_1) } else { rgb(pal().surface_2) })
                        .child(*label)
                        .when(current, |d| {
                            d.child(ui::icon(glyph::ChevronRight).text_color(rgb(ON_PRIMARY)))
                        })
                })),
        )
}
