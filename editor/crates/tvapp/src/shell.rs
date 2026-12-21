//! Persistent app shell after onboarding: sidebar, workspace, contextual
//! inspector, status bar, pending-changes tray, Apply sheet, palette and toasts.
use super::*;
use crate::{
    runtime::{BackupId, FirstBackup},
    studio::{ApplyRun, Page, Pending, RunOutcome, Undo},
    ui,
};
use bezel::icons::glyph;
use components::{self as c, ButtonKind as Kind};

pub const SIDEBAR: f32 = 216.;
pub const RAIL: f32 = 60.;
pub const INSPECTOR: f32 = 300.;
pub const TRAY: f32 = 56.;
pub const PAGE_PAD: f32 = 24.;

/// Saved-backup facts for the selected TV, re-read from disk at most every
/// 1.5 s or when the selection changes.
#[derive(Default)]
pub struct BackupFacts {
    pub latest: Option<BackupId>,
    pub restore_point: Option<BackupId>,
    pub first: Option<BackupId>,
    device: Option<String>,
    checked: Option<Instant>,
}

/// What actually happened after a real run failed, from the Engine's message.
#[derive(Clone, Copy, PartialEq)]
enum Rollback {
    NotStarted,
    Restored,
    RestoreFailed,
    Unknown,
}

fn rollback(detail: &str) -> Rollback {
    if detail.contains("Automatic restore also failed") {
        Rollback::RestoreFailed
    } else if detail.contains("original settings were restored") {
        Rollback::Restored
    } else if detail.contains("No changes were made") {
        Rollback::NotStarted
    } else {
        Rollback::Unknown
    }
}

#[derive(Clone, Copy)]
pub struct Frame {
    pub sidebar: f32,
    pub inspector: f32,
    pub display: f32,
    pub agent: f32,
    pub compact: bool,
    /// Expanded rows stay in place while a panel slides; the edge clips them.
    pub sidebar_expanded: bool,
    /// Page content box (inside the canvas padding), for pages that size
    /// media to fit instead of scrolling.
    pub work: f32,
    pub body: f32,
}

impl TvApp {
    fn undo_available(&self, state: &State, undo: &Undo) -> bool {
        !undo.real
            || (!state.busy
                && self.runtime.access == runtime::DeviceAccess::Full
                && undo.backup.as_ref().is_some_and(|backup| {
                    runtime::check_backup(
                        self.runtime.saved_backup().as_ref(),
                        backup,
                        self.selected_tv(state).map(|tv| tv.id.as_str()),
                    )
                    .is_ok()
                }))
    }
    pub(super) fn selected_tv<'a>(&self, state: &'a State) -> Option<&'a runtime::Tv> {
        state.selected_device.and_then(|i| state.devices.get(i))
    }
    pub(super) fn connected(&self, state: &State) -> bool {
        self.selected_tv(state)
            .is_some_and(|tv| tv.state == "device")
    }
    /// Name-only TV label. Addresses never appear outside Settings > Connection.
    pub(super) fn tv_name(&self, state: &State) -> String {
        self.selected_tv(state)
            .map(|tv| self.private_text(&tv.name))
            .unwrap_or_else(|| "No TV connected".into())
    }
    pub(super) fn refresh_backups(&mut self, state: &State) {
        let device = self.selected_tv(state).map(|tv| tv.id.clone());
        let stale = self
            .backups
            .checked
            .is_none_or(|checked| checked.elapsed() > Duration::from_millis(1500))
            || self.backups.device != device;
        if self.backups.device != device {
            // Switching TVs drops any restore the user was confirming for another TV.
            self.studio.restore_confirm = None;
        }
        if stale {
            self.backups.latest = self.runtime.saved_backup();
            self.backups.restore_point = self.runtime.saved_restore_point();
            self.backups.first = device
                .as_deref()
                .and_then(|device| self.runtime.first_backup_for(device));
            self.backups.device = device;
            self.backups.checked = Some(Instant::now());
        }
        if let FirstBackup::Saved(id) = &state.first_backup
            && self.backups.device.as_deref() == Some(id.device.as_str())
        {
            self.backups.first = Some(id.clone());
        }
    }
    /// Whether the selected TV has any backup saved on this computer.
    pub(super) fn has_backup(&self, state: &State) -> bool {
        self.selected_tv(state).is_some_and(|tv| {
            [&self.backups.first, &self.backups.latest]
                .iter()
                .any(|backup| backup.as_ref().is_some_and(|b| b.device == tv.id))
        })
    }
    /// The backup this run saved: same TV, and not the one that existed before.
    fn run_backup(&self, run: &ApplyRun) -> Option<BackupId> {
        self.backups
            .latest
            .clone()
            .filter(|b| Some(&b.device) == run.device.as_ref() && Some(b) != run.prior.as_ref())
    }
    /// First connection only. Once the app has landed, losing the TV shows the
    /// shell's disconnected states rather than the wizard again.
    pub(super) fn in_onboarding(&mut self, state: &State) -> bool {
        if self.onboarding_forced {
            return true;
        }
        if self.onboarded {
            return false;
        }
        let tv = self.selected_tv(state);
        let connected = tv.is_some_and(|tv| tv.state == "device");
        let land = match state.phase {
            // A real TV lands only once a backup of it exists on this computer.
            Phase::Found => connected && (state.demo || self.has_backup(state)),
            Phase::Applying | Phase::Done | Phase::Restoring => true,
            Phase::Error => state.interrupted_apply || state.interrupted_restore,
            Phase::Setup | Phase::Searching => false,
        };
        if land {
            self.onboarded = true;
        }
        !land
    }
    /// Every queued change. The cleanup plan is the one item that runs through
    /// the guarded Runtime path; everything else is a labelled preview.
    pub(super) fn can_queue_cleanup(&self, state: &State) -> bool {
        !state.busy
            && self
                .studio
                .run
                .as_ref()
                .is_none_or(|run| !run.real || run.settled)
    }
    pub(super) fn queue(&self, state: &State) -> Vec<Pending> {
        let mut items = Vec::new();
        // The reviewed setup installs Remotif Home whenever it is missing, so
        // the plan must say so before the person confirms.
        if self.studio.cleanup_queued && state.home.missing() {
            items.push(Pending {
                key: "install-home",
                page: Page::Launcher,
                title: "Install Remotif Home".into(),
                from: "Not installed".into(),
                to: "Launcher inside Remotif".into(),
                seconds: 20,
                real: true,
            });
        }
        if self.studio.cleanup_queued {
            let count = selected_count(state);
            items.push(Pending {
                key: "cleanup",
                page: Page::Cleanup,
                title: format!(
                    "Turn off {count} {}",
                    if count == 1 { "app" } else { "apps" }
                ),
                from: "On".into(),
                to: match customize::matching_preset(state) {
                    Some(0) => "Off · Light".into(),
                    Some(1) => "Off · Clean".into(),
                    Some(_) => "Off · Max".into(),
                    None => "Off · Custom".into(),
                },
                seconds: 30,
                real: true,
            });
        }
        items.extend(self.studio.pending.iter().cloned());
        items
    }
    pub(super) fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if page == Page::Agents {
            self.set_agent_docked(true, window, cx);
            return;
        }
        // Remote is a compatibility route into the shared watch/control workspace.
        let page = match page {
            Page::Remote => Page::Mirror,
            Page::HomeScreen => {
                self.designs.tab = crate::design_workspace::WorkspaceTab::Cards;
                Page::Designer
            }
            _ => page,
        };
        if !self.studio.navigating_history { self.studio.navigation.visit(crate::studio::Route::Page(page)); }
        self.set_settings(false);
        self.manual = false;
        self.studio.switcher = false;
        self.studio.page = page;
        // Pages re-read saved backups on arrival rather than trusting the cache.
        self.backups = BackupFacts::default();
        // A single stream follows the selected TV across actual-TV surfaces.
        // poll_preview stops it when no visible surface consumes it.
        self.studio.open_home_review = false;
        self.agent.open = self.agent_docked;
        self.debloat_open = page == Page::Cleanup;
        self.cleanup.open = page == Page::Privacy;
        self.cleanup.confirming = false;
        self.cleanup.return_to_custom = false;
        self.cleanup.return_to_settings = false;
        self.customize = false;
        self.confirming = false;
        self.review_identity = None;
        self.mirror_panel = page == Page::Mirror;
        self.selected_category = None;
        self.app_categories = false;
        self.reset_custom_scroll();
        self.workspace_scroll.set_offset(point(px(0.), px(0.)));
        self.inspector_scroll.set_offset(point(px(0.), px(0.)));
        self.settings_scroll.set_offset(point(px(0.), px(0.)));
        if self.debloat_open && self.runtime.state().debloat.inventory.is_none() {
            self.runtime.debloat_refresh();
        }
        self.focus.focus(window, cx);
        self.transition.reset(0.);
        self.transition.target = 1.;
        cx.notify();
    }
    pub(super) fn frame(
        &mut self,
        viewport: Size<Pixels>,
        onboarding: bool,
        reduced: bool,
    ) -> Frame {
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height);
        let right_open=!onboarding && !self.studio.inspector_hidden && (self.shell_layout.right_content==crate::shell_layout::RightContent::Motif || self.contextual_inspector_available());
        let reserve_right=if right_open {crate::shell_layout::RIGHT_MIN}else{0.};
        let can_expand=width-reserve_right-crate::shell_layout::CENTER_MIN>=crate::shell_layout::LEFT_MIN;
        let expand=!onboarding && !self.studio.sidebar_collapsed && self.sidebar_expanded_override.unwrap_or(true) && can_expand;
        let want_sidebar=if onboarding{0.}else if expand {
            self.shell_layout.left.min((width-reserve_right-crate::shell_layout::CENTER_MIN).max(crate::shell_layout::LEFT_MIN))
        }else{RAIL};
        let want_right=if right_open {
            {let (min,max)=self.shell_layout.right_content.range();self.shell_layout.right_width().clamp(min,max).min((width-want_sidebar-crate::shell_layout::CENTER_MIN).max(min))}
        }else{0.};
        let direct=reduced||self.shell_layout.dragging.is_some();
        self.sidebar_motion.follow(want_sidebar,direct);
        self.inspector_motion.follow(want_right,direct);
        self.agent_motion.follow(0.,true);
        let sidebar=self.sidebar_motion.value();
        let right=self.inspector_motion.value();
        let agent=if self.shell_layout.right_content==crate::shell_layout::RightContent::Motif {right}else{0.};
        let inspector=if self.shell_layout.right_content==crate::shell_layout::RightContent::Inspector {right}else{0.};
        let sidebar_expanded=want_sidebar>RAIL || self.sidebar_motion.active()&&sidebar>RAIL;
        let work_w = (width - sidebar - inspector - agent).max(240.);
        let compact = height < 740.;
        let display = if height >= 860. {
            64.
        } else if compact {
            44.
        } else {
            56.
        };
        let page_pad = if compact { 16. } else { PAGE_PAD };
        let inner = work_w - 2. * page_pad;
        // Header (48) and the gap under it; pages size their own TV frame
        // from this budget so nothing below it is pushed off the canvas.
        let available = height - TITLEBAR - FOOTER - 2. * page_pad - 48. - 16. - 160.;
        self.grid.preview_w = inner.min(available.max(160.) * 16. / 9.).max(160.);
        // Below the page header: everything a page may lay out without scrolling.
        let body =
            height - TITLEBAR - FOOTER - 2. * page_pad - 48. - if compact { 12. } else { 16. };
        self.grid.row_h = self.grid.preview_w * 9. / 16.;
        self.grid.page_x = sidebar + page_pad;
        self.grid.panel_w = inspector;
        Frame {
            sidebar,
            inspector,
            display,
            agent,
            compact,
            sidebar_expanded,
            work: inner,
            body,
        }
    }

    /// Height a page can give its body after the tray and offline banner.
    pub(super) fn body_budget(&self, state: &State, frame: Frame) -> f32 {
        let tray = if !state.demo || self.queue(state).is_empty() {
            0.
        } else {
            TRAY
        };
        let banner = if !self.connected(state) && !state.busy {
            56.
        } else {
            0.
        };
        (frame.body - tray - banner).max(120.)
    }

    pub(super) fn app_body(
        &mut self,
        state: &State,
        frame: Frame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let queue = self.queue(state);
        let docked = frame.agent > 0.;
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .child(self.sidebar(state, frame, cx))
            .child(
                // The canvas: one inset, rounded surface for the page and its
                // inspector. Chrome (titlebar, sidebar, status, Motif) frames it.
                div()
                    .id("canvas")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .bg(crate::window_effects::surface(pal().canvas))
                    .border_l(px(hairline()))
                    .border_t(px(hairline()))
                    .border_b(px(hairline()))
                    .border_color(rgb(pal().border))
                    .rounded_tl(px(12.))
                    .rounded_bl(px(12.))
                    .when(docked, |d| {
                        d.border_r(px(hairline()))
                            .rounded_tr(px(12.))
                            .rounded_br(px(12.))
                    })
                    .overflow_hidden()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .child(self.workspace(state, frame, window, cx))
                            .when(state.demo && !queue.is_empty(), |d| {
                                d.child(self.tray(&queue, cx))
                            }),
                    )
                    .when(frame.inspector > 0., |d| {
                        d.child(
                            div()
                                .id("inspector-slot")
                                .relative()
                                .w(px(frame.inspector))
                                .h_full()
                                .flex_shrink_0()
                                .overflow_hidden()
                                .child(self.inspector(state, window, cx))
                                .child(self.shell_splitter(crate::shell_layout::Edge::Right,cx)),
                        )
                    }),
            )
            .into_any_element()
    }

    fn nav_item(&self, page: Page, selected: bool, collapsed: bool) -> gpui_base::Button {
        // Group anchors keep their historical selector and focus handle.
        let selector = page.rail_label();
        let label = page.label();
        let anchor = crate::studio::RAIL.iter().position(|item| *item == page);
        c::control(
            SharedString::from(format!("nav-{selector}")),
            "",
            Kind::Ghost,
            true,
        )
        .when_some(anchor, |d, index| d.track_focus(&self.nav_focus[index]))
        .relative()
        .justify_start()
        .border_0()
        .debug_selector(move || format!("nav-{selector}"))
        .h(px(NAV_ROW_H))
        .min_h(px(NAV_ROW_H))
        .flex_shrink_0()
        .w_full()
        .px(px(if collapsed { 0. } else { 12. }))
        .flex()
        .items_center()
        .when(collapsed, |d| d.justify_center())
        .gap(px(10.))
        .rounded(px(RADIUS_CONTROL))
        .cursor_pointer()
        .text_size(px(13.))
        .line_height(px(20.))
        .font_weight(if selected {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(rgb(if selected { pal().text_1 } else { pal().text_2 }))
        .when(selected, |d| d.bg(crate::window_effects::surface(pal().surface_2)))
        .child(ui::icon(page.icon()).text_color(rgb(if selected { ACCENT } else { pal().text_2 })))
        .when(!collapsed, |d| d.child(div().truncate().child(label)))
        .when(collapsed, |d| {
            d.tooltip(move |_, cx| chrome::Tooltip::view(label, None, cx))
        })
        .on_click(trigger(Navigate { page }))
    }

    fn sidebar(&self, state: &State, frame: Frame, cx: &mut Context<Self>) -> impl IntoElement {
        let collapsed = !frame.sidebar_expanded;
        let active = if self.customize {
            Page::Home
        } else {
            self.studio.page
        };
        let mut list = div()
            .id("nav")
            .track_scroll(&self.nav_scroll)
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .when(!collapsed, |d| d.w_full())
            .px(px(10.))
            .pt(px(6.))
            .pb(px(8.))
            .flex()
            .flex_col()
            .gap(px(2.));
        for (group, (section, pages)) in crate::studio::NAV.iter().enumerate() {
            if group > 0 {
                list = if collapsed {
                    list.child(
                        div()
                            .flex_shrink_0()
                            .py(px(8.))
                            .px(px(8.))
                            .child(ui::divider()),
                    )
                } else {
                    list.child(
                        div()
                            .flex_shrink_0()
                            .h(px(32.))
                            .px(px(10.))
                            .pt(px(12.))
                            .pb(px(4.))
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(pal().text_3))
                            .child(section.label()),
                    )
                };
            }
            for page in pages.iter() {
                let selected = *page == active && !self.settings;
                list = list.child(self.nav_item(*page, selected, collapsed));
            }
        }
        div()
            .id("sidebar")
            .w(px(frame.sidebar))
            .h_full()
            .relative()
            .flex_shrink_0()
            // A sliding panel clips rows laid out at their expanded width.
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(crate::window_effects::surface(pal().surface_0))
            // While sliding, the panel keeps its resting width and only the
            // clip moves, so rows never reflow or truncate mid-animation.
            .child(div().w(px(if collapsed { frame.sidebar } else { self.shell_layout.left.max(frame.sidebar) })).h_full().flex_shrink_0().flex().flex_col()
            .child(chrome::tv_selector(state, &self.ip_privacy, collapsed, cx))
            .child(list)
            .child(
                div()
                    .flex_shrink_0()
                    .when(!collapsed, |d| d.w_full())
                    .px(px(10.))
                    .py(px(8.))
                    .flex()
                    .when(collapsed, |d| d.flex_col())
                    .gap(px(4.))
                    .items_center()
                    .child(
                        div()
                            .id("nav-settings")
                            .debug_selector(|| "nav-Settings".into())
                            .relative()
                            .flex_1()
                            .when(collapsed, |d| d.w(px(40.)).flex_none())
                            .h(px(28.))
                            .px(px(if collapsed { 0. } else { 12. }))
                            .flex()
                            .items_center()
                            .when(collapsed, |d| d.justify_center())
                            .gap(px(10.))
                            .rounded(px(RADIUS_CONTROL))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .text_color(rgb(if self.settings { pal().text_1 } else { pal().text_2 }))
                            .when(self.settings, |d| d.bg(crate::window_effects::surface(pal().surface_2)))
                            .when(!self.settings, |d| {
                                d.hover(|s| s.bg(crate::window_effects::surface(pal().surface_2)).text_color(rgb(pal().text_1)))
                            })
                            .child(ui::icon(glyph::Settings).text_color(rgb(if self.settings {
                                ACCENT
                            } else {
                                pal().text_2
                            })))
                            .when(!collapsed, |d| d.child("Settings"))
                            .when(collapsed, |d| {
                                d.tooltip(|_, cx| {
                                    chrome::Tooltip::view("Settings", Some("Ctrl+,".into()), cx)
                                })
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                if !this.settings {
                                    window.dispatch_action(Box::new(Settings), cx);
                                }
                            })),
                    )

            ))
            .when(!collapsed, |d| d.child(self.shell_splitter(crate::shell_layout::Edge::Left,cx)))

    }

    pub(super) fn workspace(
        &mut self,
        state: &State,
        frame: Frame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let page = if self.settings {
            None
        } else if self.customize {
            Some(Page::Home)
        } else {
            Some(self.studio.page)
        };
        ui::set_group(Some(match page {
            None => "Remotif",
            Some(_) if self.customize => "Clean up",
            Some(page) => page.section().label(),
        }));
        let content = match page {
            None => self.settings_page(state, frame, window, cx),
            Some(_) if self.customize => self.cleanup_page(state, frame, cx),
            Some(page) => self.page_view(page, state, frame, window, cx),
        };
        ui::set_group(None);
        let offline = !self.connected(state) && !state.busy;
        // One page transition for the whole app: a short settle, no slides.
        let t = self.transition.value.clamp(0., 1.);
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .group("workspace")
            .child(
                div()
                    .id(if self.settings {
                        "settings-scroll"
                    } else {
                        "workspace"
                    })
                    .when(self.settings, |d| d.track_focus(&self.sheet_focus))
                    .size_full()
                    .overflow_hidden()
                    .p(px(if frame.compact { 16. } else { PAGE_PAD }))
                    .flex()
                    .flex_col()
                    .gap(px(if frame.compact { 12. } else { 16. }))
                    .when(offline && page.is_some(), |d| {
                        d.child(self.offline_banner(state))
                    })
                    .child(
                        div()
                            .relative()
                            .top(px((1. - t) * 6.))
                            .opacity(0.4 + 0.6 * t)
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .flex_col()
                            .child(content),
                    ),
            )
    }

    fn offline_banner(&self, state: &State) -> impl IntoElement {
        let searching = matches!(state.phase, Phase::Searching);
        let tone = if searching { ACCENT } else { pal().danger };
        div()
            .debug_selector(|| "offline-banner".into())
            .flex_shrink_0()
            .h(px(44.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(RADIUS))
            .bg(alpha(tone, 0.07))
            .border(px(hairline()))
            .border_color(alpha(tone, 0.28))
            .child(ui::dot(tone))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(ui::title(if searching {
                        "Reconnecting to your TV…"
                    } else {
                        "Your TV is offline"
                    }))
                    .child(
                        ui::meta(
                            "Keep it awake and on the same Wi-Fi. Changes wait until it is back.",
                        )
                        .truncate(),
                    ),
            )
            .child(
                c::action(
                    "offline-retry",
                    "Look for my TV",
                    Kind::Secondary,
                    !state.busy,
                    Detect,
                )
                .h(px(28.))
                .min_h(px(28.)),
            )
    }

    fn inspector(
        &mut self,
        state: &State,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let body = if self.customize {
            self.customize_panel(state, cx).into_any_element()
        } else {
            let content = self.page_inspector(self.studio.page, state, window, cx);
            div()
                .id("step-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.inspector_scroll)
                .px(px(16.))
                .py(px(20.))
                .child(content)
                .into_any_element()
        };
        div()
            .id("inspector")
            .debug_selector(|| "inspector".into())
            .w_full()
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .relative()
            .group("inspector")
            .bg(crate::window_effects::surface(pal().canvas))
            .border_l(px(hairline()))
            .border_color(rgb(pal().border))
            .child(self.shell_right_switcher(cx))
            .child(body)
            .when(!self.customize, |d| {
                d.child(c::scrollbar(&self.inspector_scroll, "inspector"))
            })
    }

    fn tray(&self, queue: &[Pending], cx: &mut Context<Self>) -> impl IntoElement {
        let count = queue.len();
        let preview = queue.iter().filter(|item| !item.real).count();
        let summary = self.private_text(
            queue
                .iter()
                .map(|item| item.title.as_str())
                .collect::<Vec<_>>()
                .join(" · "),
        );
        div()
            .debug_selector(|| "pending-tray".into())
            .relative()
            .flex_shrink_0()
            .child(
                div()
                    .h(px(TRAY))
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .bg(crate::window_effects::surface(pal().surface_1))
                    .border_t(px(hairline()))
                    .border_color(rgb(pal().border))
                    .child(
                        div()
                            .id("tray-toggle")
                            .debug_selector(|| "tray-toggle".into())
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .cursor_pointer()
                            .child(
                                div()
                                    .h(px(24.))
                                    .min_w(px(24.))
                                    .px(px(8.))
                                    .rounded(px(RADIUS_CONTROL))
                                    .bg(rgb(ACCENT))
                                    .text_color(rgb(ON_PRIMARY))
                                    .text_size(px(12.))
                                    .line_height(px(24.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .flex()
                                    .justify_center()
                                    .child(count.to_string()),
                            )
                            .child(ui::title("pending"))
                            .child(ui::icon(if self.studio.tray_open {
                                glyph::ChevronDown
                            } else {
                                glyph::ChevronUp
                            }))
                            .on_click(trigger(ToggleTray)),
                    )
                    .child(ui::meta(summary).flex_1().min_w_0().truncate())
                    .when(preview > 0, |d| {
                        d.child(ui::badge(format!("{preview} preview"), ui::Tone::Neutral))
                    })
                    .child(
                        c::action("tray-discard", "Discard all", Kind::Ghost, true, DiscardAll)
                            .debug_selector(|| "tray-discard".into()),
                    )
                    .child(
                        c::action(
                            "tray-apply",
                            format!("Review & apply {count}"),
                            Kind::Primary,
                            true,
                            ReviewQueue,
                        )
                        .debug_selector(|| "tray-apply".into()),
                    ),
            )
            .when(self.studio.tray_open, |d| {
                d.child(
                    ui::card()
                        .debug_selector(|| "tray-list".into())
                        .absolute()
                        .bottom(px(TRAY + 8.))
                        .left(px(16.))
                        .w(px(440.))
                        .p(px(8.))
                        .rounded(px(RADIUS_SHEET))
                        .occlude()
                        .shadow(vec![BoxShadow {
                            inset: false,
                            color: alpha(0, 0.4),
                            offset: point(px(0.), px(4.)),
                            blur_radius: px(12.),
                            spread_radius: px(0.),
                        }])
                        .flex()
                        .flex_col()
                        .children(queue.iter().enumerate().map(|(index, item)| {
                            let key = item.key.to_string();
                            let page = item.page;
                            let customize_cleanup = item.real && item.key == "cleanup";
                            ui::row(
                                ("tray-item", index),
                                Some(item.page.icon()),
                                self.private_text(&item.title),
                                self.change_line(item),
                            )
                            .debug_selector(move || format!("tray-item-{index}"))
                            .when(!item.real, |d| {
                                d.child(ui::badge("Preview", ui::Tone::Neutral))
                            })
                            .child(
                                ui::icon_button(
                                    [
                                        "tray-edit-0",
                                        "tray-edit-1",
                                        "tray-edit-2",
                                        "tray-edit-3",
                                        "tray-edit-4",
                                        "tray-edit-5",
                                        "tray-edit-6",
                                        "tray-edit-7",
                                    ][index % 8],
                                    glyph::Pencil,
                                    "Edit",
                                    None,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.studio.tray_open = false;
                                        if customize_cleanup {
                                            this.go(Page::Home, window, cx);
                                            window.dispatch_action(Box::new(Customize), cx);
                                        } else {
                                            this.go(page, window, cx);
                                        }
                                    },
                                )),
                            )
                            .child(
                                ui::icon_button(
                                    [
                                        "tray-x-0", "tray-x-1", "tray-x-2", "tray-x-3", "tray-x-4",
                                        "tray-x-5", "tray-x-6", "tray-x-7",
                                    ][index % 8],
                                    glyph::X,
                                    "Discard",
                                    None,
                                )
                                .on_click(trigger(Discard { key: key.clone() })),
                            )
                        })),
                )
            })
    }

    /// Confirm sheet → progress → success with Undo, or failure.
    pub(super) fn sheet(&self, state: &State, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.palette {
            return None;
        }
        let body = if self.confirming {
            self.confirm_sheet(state).into_any_element()
        } else {
            let run = self
                .studio
                .run
                .as_ref()
                .filter(|_| !self.studio.sheet_hidden)?;
            self.run_sheet(run, state, cx).into_any_element()
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .bg(alpha(0x000000, 0.55))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(560.))
                        .max_h(relative(0.86))
                        .bg(crate::window_effects::surface(pal().surface_1))
                        .border(px(hairline()))
                        .border_color(rgb(pal().border_strong))
                        .rounded(px(RADIUS_SHEET))
                        .shadow(vec![BoxShadow {
                            inset: false,
                            color: alpha(0, 0.4),
                            offset: point(px(0.), px(8.)),
                            blur_radius: px(24.),
                            spread_radius: px(0.),
                        }])
                        .overflow_hidden()
                        .child(body),
                )
                .into_any_element(),
        )
    }

    /// "from → to", sanitized like every other dynamic presentation string.
    fn change_line(&self, item: &Pending) -> String {
        self.private_text(format!("{} → {}", item.from, item.to))
    }

    fn confirm_sheet(&self, state: &State) -> impl IntoElement {
        let items = self.queue(state);
        let real = items.iter().any(|item| item.real);
        let demo = state.demo;
        let preview = items.iter().filter(|item| !item.real).count();
        let enabled = !items.is_empty()
            && (!real
                || (self.can_queue_cleanup(state)
                    && (state.demo || state.inventory_ready())
                    && (state.demo || !state.snapshot_available)
                    && self.review_identity.as_deref()
                        == Some(self.runtime.review_identity().as_str())));
        let seconds = items.iter().map(|item| item.seconds).sum::<u32>().max(3);
        let count = items.len();
        div()
            .debug_selector(|| "confirmation-pane".into())
            .flex()
            .flex_col()
            .child(
                div()
                    .p(px(24.))
                    .pb(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(ui::eyebrow(&format!("Apply to {}", self.tv_name(state))))
                    .child(ui::heading(format!(
                        "Apply {count} {}",
                        if count == 1 { "change" } else { "changes" }
                    ))),
            )
            .child(ui::divider())
            .child(
                div()
                    .id("confirm-list")
                    .max_h(px(260.))
                    .overflow_y_scroll()
                    .p(px(8.))
                    .flex()
                    .flex_col()
                    .children(items.iter().enumerate().map(|(index, item)| {
                        ui::row(
                            ("confirm-item", index),
                            Some(item.page.icon()),
                            self.private_text(&item.title),
                            self.change_line(item),
                        )
                        .child(if item.real {
                            ui::badge(if demo { "Demo" } else { "On your TV" }, ui::Tone::Amber)
                        } else {
                            ui::badge("Preview only", ui::Tone::Neutral)
                        })
                    }))
                    .when(items.is_empty(), |d| d.child(ui::body("Nothing is queued.").p(px(16.)))),
            )
            .child(ui::divider())
            .child(
                div()
                    .p(px(24.))
                    .py(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .when(real && !demo, |d| {
                        d.child(info_line(
                            glyph::ShieldCheck,
                            "A backup of your apps and Home screen is saved before anything changes. Undo restores that exact backup.",
                        ))
                    })
                    .when(real && demo, |d| {
                        d.child(info_line(
                            glyph::Info,
                            "Demo cleanup: a simulated run. Nothing is sent to a TV and no backup is saved.",
                        ))
                    })
                    .when(preview > 0, |d| {
                        d.child(info_line(
                            glyph::Info,
                            "Preview items show how this feature will work. They are not sent to your TV, and no backup is made for them.",
                        ))
                    })
                    .child(info_line(
                        glyph::Timer,
                        &format!("About {seconds} seconds. Keep your TV on."),
                    )),
            )
            .child(ui::divider())
            .child(
                div()
                    .p(px(16.))
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(c::action("cancel-apply", "Cancel", Kind::Secondary, true, ReviewChanges))
                    .child(
                        c::action(
                            "confirm-apply",
                            format!(
                                "Apply {count} {}",
                                if count == 1 { "change" } else { "changes" }
                            ),
                            Kind::Primary,
                            enabled,
                            ConfirmApply,
                        )
                        .track_focus(&self.sheet_focus),
                    ),
            )
    }

    pub(super) fn run_outcome(&self, run: &ApplyRun, state: &State) -> RunOutcome {
        if run.real {
            match state.phase {
                Phase::Done => RunOutcome::Succeeded,
                Phase::Error => RunOutcome::Failed,
                _ => RunOutcome::Running,
            }
        } else {
            run.preview_outcome()
        }
    }

    fn run_sheet(&self, run: &ApplyRun, state: &State, _cx: &mut Context<Self>) -> impl IntoElement {
        let outcome = self.run_outcome(run, state);
        let count = run.items.len();
        let progress = if run.real {
            let done = state
                .steps
                .iter()
                .filter(|step| step.status == StepStatus::Done)
                .count();
            if state.steps.is_empty() {
                0.05
            } else {
                done as f32 / state.steps.len() as f32
            }
        } else {
            run.preview_progress()
        };
        let finished = if run.real || outcome != RunOutcome::Failed {
            (progress * count as f32).floor() as usize
        } else {
            // Preview failures stop at the same point the meter shows.
            ((0.6 * count as f32).floor() as usize).min(count.saturating_sub(1))
        };
        let backup = self.run_backup(run);
        let facts = rollback(&state.detail);
        let plural = if count == 1 { "change" } else { "changes" };
        let (lead, color, heading, copy): (&'static [u8], u32, String, String) = match outcome {
            RunOutcome::Running => (
                glyph::LoaderCircle,
                ACCENT,
                format!("Applying {count} {plural}…"),
                if run.real && !run.demo {
                    "Your backup is saved first. Keep your TV on.".into()
                } else if run.real {
                    "Demo run. Nothing is sent to a TV.".into()
                } else {
                    "Preview run. Nothing is sent to your TV.".into()
                },
            ),
            RunOutcome::Succeeded if run.real && !run.demo => (
                glyph::CircleCheck,
                pal().success,
                format!("{count} {plural} applied"),
                if backup.is_some() {
                    "Your TV is updated. Undo restores the backup saved at the start of this run."
                        .into()
                } else {
                    "Your TV is updated, but no backup from this run was found, so Undo is off."
                        .into()
                },
            ),
            RunOutcome::Succeeded if run.real => (
                glyph::CircleCheck,
                pal().success,
                "Demo finished".into(),
                "Simulated cleanup. No TV was changed and no backup was saved.".into(),
            ),
            RunOutcome::Succeeded => (
                glyph::CircleCheck,
                pal().success,
                "Preview finished".into(),
                "This is how a finished change will look. Your TV was not changed.".into(),
            ),
            RunOutcome::Failed if run.real && !run.demo => match facts {
                Rollback::NotStarted => (
                    glyph::Info,
                    pal().text_2,
                    "Nothing was changed".into(),
                    "Remotif stopped before touching your TV.".into(),
                ),
                Rollback::Restored => (
                    glyph::Undo2,
                    ACCENT,
                    "Your TV was put back".into(),
                    "A step failed, so Remotif restored the backup from the start of this run."
                        .into(),
                ),
                Rollback::RestoreFailed => (
                    glyph::TriangleAlert,
                    pal().danger,
                    "Your TV needs a restore".into(),
                    if backup.is_some() {
                        "A step failed and the automatic restore didn’t finish. This run’s backup is saved on this computer.".into()
                    } else {
                        "A step failed and the automatic restore didn’t finish. No backup from this run was found.".into()
                    },
                ),
                Rollback::Unknown => (
                    glyph::TriangleAlert,
                    pal().danger,
                    "The change didn’t finish".into(),
                    if backup.is_some() {
                        "This run’s backup is saved on this computer. Restore it if your TV looks wrong.".into()
                    } else {
                        "No backup from this run was found.".into()
                    },
                ),
            },
            RunOutcome::Failed => (
                glyph::TriangleAlert,
                pal().danger,
                if run.real {
                    "Demo: a step failed".into()
                } else {
                    "Preview: a step failed".into()
                },
                "Remotif would restore the backup it saved first. In this run nothing was changed."
                    .into(),
            ),
        };
        let restorable = outcome == RunOutcome::Failed
            && run.real
            && !run.demo
            && matches!(facts, Rollback::RestoreFailed | Rollback::Unknown);
        div()
            .debug_selector(|| "run-pane".into())
            .flex()
            .flex_col()
            .child(
                div()
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .size(px(40.))
                            .rounded(px(RADIUS))
                            .bg(alpha(color, 0.12))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ui::icon(lead).text_color(rgb(color))),
                    )
                    .child(ui::heading(heading))
                    .child(ui::body(copy))
                    .when(
                        outcome == RunOutcome::Failed && run.real && !run.demo,
                        |d| {
                            d.child(
                                ui::meta(self.private_text(&state.detail))
                                    .debug_selector(|| "run-failure-detail".into()),
                            )
                        },
                    )
                    .child(ui::meter(
                        match outcome {
                            RunOutcome::Running => progress,
                            RunOutcome::Succeeded => 1.,
                            RunOutcome::Failed => finished as f32 / count.max(1) as f32,
                        },
                        color,
                    )),
            )
            .child(ui::divider())
            .child(
                div()
                    .p(px(8.))
                    .flex()
                    .flex_col()
                    .children(run.items.iter().enumerate().map(|(index, item)| {
                        let (mark, ink) = match outcome {
                            RunOutcome::Succeeded => (glyph::Check, pal().success),
                            RunOutcome::Failed if index >= finished => (glyph::X, pal().danger),
                            _ if index < finished => (glyph::Check, pal().success),
                            _ => (glyph::Circle, pal().text_3),
                        };
                        div()
                            .h(px(40.))
                            .px(px(16.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(ui::icon(mark).text_color(rgb(ink)))
                            .child(
                                ui::body(self.private_text(&item.title))
                                    .text_color(rgb(pal().text_1))
                                    .flex_1(),
                            )
                            .when(!item.real, |d| {
                                d.child(ui::badge("Preview", ui::Tone::Neutral))
                            })
                    })),
            )
            .child(ui::divider())
            .child(
                div()
                    .p(px(16.))
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .when(
                        outcome == RunOutcome::Succeeded
                            && (!run.real || run.demo || backup.is_some()),
                        |d| {
                            d.child(
                                c::action(
                                    "run-undo",
                                    "Undo",
                                    Kind::Secondary,
                                    self.studio
                                        .undo
                                        .as_ref()
                                        .is_some_and(|(undo, _)| self.undo_available(state, undo)),
                                    UndoLast,
                                )
                                .debug_selector(|| "run-undo".into()),
                            )
                        },
                    )
                    .when_some(backup.clone().filter(|_| restorable), |d, backup| {
                        d.child(c::action(
                            "run-restore",
                            "Restore this run’s backup",
                            Kind::Primary,
                            !state.busy,
                            RestoreBackup {
                                device: backup.device,
                                session: backup.session,
                            },
                        ))
                    })
                    .child(
                        c::action(
                            "run-close",
                            if outcome == RunOutcome::Running {
                                "Hide"
                            } else {
                                "Done"
                            },
                            if outcome == RunOutcome::Succeeded {
                                Kind::Primary
                            } else {
                                Kind::Secondary
                            },
                            true,
                            CloseRun,
                        )
                        .debug_selector(|| "run-close".into()),
                    ),
            )
    }

    /// Settle a finished run exactly once: preview runs commit their local
    /// values and offer Undo; real runs leave Undo to the saved backup.
    pub(super) fn settle_run(&mut self, state: &State) {
        let Some(run) = self.studio.run.clone() else {
            return;
        };
        if run.settled {
            return;
        }
        match self.run_outcome(&run, state) {
            RunOutcome::Running => {}
            RunOutcome::Succeeded => {
                self.studio.commit(&run.items);
                if run.real {
                    self.studio.cleanup_queued = false;
                    self.backups.latest = self.runtime.saved_backup();
                    self.backups.checked = Some(Instant::now());
                }
                let backup = if run.real {
                    self.run_backup(&run)
                } else {
                    None
                };
                self.studio.undo = Some((
                    Undo {
                        items: run.items.clone(),
                        real: run.real,
                        demo: run.demo,
                        backup,
                    },
                    Instant::now(),
                ));
                self.studio.run.as_mut().unwrap().settled = true;
                // A hidden run finishes in the background; the Undo toast reports it.
                if self.studio.sheet_hidden {
                    self.studio.run = None;
                    self.studio.sheet_hidden = false;
                }
            }
            RunOutcome::Failed => {
                if run.real {
                    self.backups.latest = self.runtime.saved_backup();
                    self.backups.checked = Some(Instant::now());
                    self.studio.cleanup_queued = true;
                }
                self.studio.run.as_mut().unwrap().settled = true;
                // Nothing was applied: the captured preview items go back to the tray.
                self.studio.restore_failed(&run.items);
                // Failures need attention, so a hidden sheet comes back.
                self.studio.sheet_hidden = false;
            }
        }
    }

    pub(super) fn status_bar(
        &self,
        state: &State,
        onboarding: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let connected = self.connected(state);
        // Only a first backup that exists for the selected TV is worth a footer.
        let backup_saved = if onboarding {
            None
        } else {
            self.selected_tv(state).and_then(|tv| {
                self.backups
                    .first
                    .as_ref()
                    .filter(|backup| backup.device == tv.id)
                    .map(|backup| match backup.session.parse::<u64>() {
                        Ok(ms) => format!("Backup saved {}", short_date(ms)),
                        Err(_) => "Backup saved".to_owned(),
                    })
            })
        };
        let (status, color) = if state.demo {
            ("Demo TV · nothing is connected", pal().text_3)
        } else if state.phase == Phase::Error {
            ("Needs attention", pal().danger)
        } else if connected && state.busy {
            ("Working", ACCENT)
        } else if connected {
            ("Connected", pal().success)
        } else if state.busy || state.phase == Phase::Searching {
            ("Looking for your TV", ACCENT)
        } else {
            ("Offline", pal().text_3)
        };
        div()
            .h(px(FOOTER))
            .flex_shrink_0()
            .bg(crate::window_effects::surface(pal().surface_0))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .debug_selector(|| "status-connection".into())
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(ui::dot(color))
                    .child(ui::meta(status)),
            )
            .when_some(backup_saved.clone(), |d, saved| {
                d.child(div().w(px(1.)).h(px(16.)).bg(rgb(pal().border)))
                    .child(
                        div()
                            .debug_selector(|| "footer-backup".into())
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(ui::icon(glyph::ShieldCheck).text_color(rgb(pal().text_3)))
                            .child(ui::meta(saved)),
                    )
            })
            .child(div().flex_1())
            .when_some(
                self.studio
                    .run
                    .as_ref()
                    .filter(|_| self.studio.sheet_hidden)
                    .map(|run| run.items.len()),
                |d, count| {
                    d.child(
                        c::control(
                            "run-hidden",
                            format!("Applying {count}… Show"),
                            Kind::Ghost,
                            true,
                        )
                        .debug_selector(|| "run-hidden".into())
                        .h(px(24.))
                        .min_h(px(24.))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.studio.sheet_hidden = false;
                            cx.notify();
                        })),
                    )
                },
            )
            .when(backup_saved.is_some(), |d| {
                d.child(
                    c::control("restore", "Recovery", Kind::Ghost, true)
                        .debug_selector(|| "footer-restore".into())
                        .h(px(24.))
                        .min_h(px(24.))
                        .border_0()
                        .text_color(rgb(pal().text_3))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .on_click(cx.listener(|_, _, window, cx| {
                            window.dispatch_action(
                                Box::new(Navigate { page: Page::Backups }),
                                cx,
                            );
                        })),
                )
            })
    }

    /// Ctrl+K: jump to any page or run an action. Rendered above everything.
    pub(super) fn palette_overlay(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.palette {
            return None;
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .bg(alpha(0x000000, 0.45))
                .flex()
                .justify_center()
                .pt(px(72.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_, _, window, cx| {
                        window.dispatch_action(Box::new(CloseCommands), cx)
                    }),
                )
                .child(
                    elevated(div())
                        .w(px(520.))
                        .max_h(px(560.))
                        .rounded(px(RADIUS_SHEET))
                        .p(px(18.))
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(self.command_palette(window, cx)),
                )
                .into_any_element(),
        )
    }

    /// Multi-TV switcher under the title bar: names only, never addresses.
    pub(super) fn switcher(&self, state: &State, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.studio.switcher {
            return None;
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.studio.switcher = false;
                        cx.notify();
                    }),
                )
                .child(
                    ui::card()
                        .debug_selector(|| "tv-switcher-menu".into())
                        .absolute()
                        .top(px(TITLEBAR + 48.))
                        .left(px(10.))
                        .w(px(280.))
                        .p(px(8.))
                        .rounded(px(RADIUS))
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .shadow(vec![BoxShadow {
                            inset: false,
                            color: alpha(0, 0.4),
                            offset: point(px(0.), px(4.)),
                            blur_radius: px(12.),
                            spread_radius: px(0.),
                        }])
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().px(px(8.)).py(px(4.)).child(ui::eyebrow("Your TVs")))
                        .children(state.devices.iter().enumerate().map(|(index, tv)| {
                            let selected = state.selected_device == Some(index);
                            switcher_item(
                                ("switch-tv", index),
                                self.private_text(&tv.name),
                                Some(self.private_text(&tv.id)).filter(|id| *id != self.private_text(&tv.name)),
                                if tv.state == "device" { pal().success } else { pal().text_3 },
                                selected,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.studio.switcher = false;
                                    window.dispatch_action(Box::new(ChooseDevice { index }), cx);
                                },
                            ))
                        }))
                        .when(state.devices.is_empty(), |d| {
                            d.child(ui::meta("No TV connected yet.").px(px(8.)).py(px(8.)))
                        })
                        .child(div().py(px(4.)).child(ui::divider()))
                        .child(
                            switcher_item("switch-manage", "Manage TVs".into(), None, 0, false).on_click(
                                trigger(Navigate {
                                    page: Page::Devices,
                                }),
                            ),
                        )
                        .child(
                            switcher_item("switch-add", "Add a TV".into(), None, 0, false)
                                .on_click(trigger(AddTv)),
                        )
                        .child(
                            switcher_item("switch-disconnect", "Disconnect".into(), None, 0, false)
                                .debug_selector(|| "switch-disconnect".into())
                                .on_click(trigger(Disconnect)),
                        ),
                )
                .into_any_element(),
        )
    }

    pub(super) fn toasts(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let notice = self
            .toast
            .as_ref()
            .filter(|(_, t)| t.elapsed() < Duration::from_secs(5))
            .map(|(text, _)| text.clone());
        let undo = self
            .studio
            .undo
            .as_ref()
            .filter(|(undo, t)| {
                (undo.real || t.elapsed() < Duration::from_secs(10)) && self.studio.run.is_none()
            })
            .map(|(undo, _)| undo.clone());
        if notice.is_none() && undo.is_none() {
            return None;
        }
        Some(
            div()
                .absolute()
                .bottom(px(FOOTER + 16.))
                .right(px(24.))
                .w(px(360.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .when_some(undo, |d, undo| {
                    let count = undo.items.len();
                    d.child(
                        ui::card()
                            .debug_selector(|| "undo-toast".into())
                            .px(px(16.))
                            .py(px(12.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(ui::icon(glyph::CircleCheck).text_color(rgb(pal().success)))
                            .child(
                                ui::body(if undo.real && !undo.demo {
                                    format!(
                                        "{count} {} applied",
                                        if count == 1 { "change" } else { "changes" }
                                    )
                                } else if undo.real {
                                    "Demo applied · no TV changed".into()
                                } else {
                                    "Preview applied · TV unchanged".into()
                                })
                                .text_color(rgb(pal().text_1))
                                .flex_1(),
                            )
                            .when(!undo.real || undo.demo || undo.backup.is_some(), |d| {
                                d.child(
                                    c::action(
                                        "toast-undo",
                                        "Undo",
                                        Kind::Ghost,
                                        self.undo_available(&self.runtime.state(), &undo),
                                        UndoLast,
                                    )
                                    .debug_selector(|| "toast-undo".into())
                                    .h(px(28.))
                                    .min_h(px(28.)),
                                )
                            }),
                    )
                })
                .when_some(notice, |d, text| {
                    d.child(
                        ui::card()
                            .px(px(16.))
                            .py(px(12.))
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .child(self.private_label("ip-toggle-toast", text)),
                    )
                })
                .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.notify()))
                .into_any_element(),
        )
    }

    pub(super) fn quick_action(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match id {
            "ads" => {
                self.go(Page::Privacy, window, cx);
                return;
            }
            "movie" => {
                self.go(Page::Presets, window, cx);
                return;
            }
            "shot" => {
                self.runtime.capture_still();
                self.notice("Taking a screenshot on your TV.".into(), cx);
            }
            "fail" => {
                self.preview_fail = true;
                self.notice("The next preview apply will fail partway.".into(), cx);
            }
            _ => self.go(Page::Agents, window, cx),
        }
        cx.notify();
    }

    pub(super) fn start_run(&mut self, items: Vec<Pending>, state: &State) {
        let real = items.iter().any(|item| item.real);
        self.studio.sheet_hidden = false;
        // Captured items leave the tray; later edits queue separately on top.
        self.studio.begin(&items);
        if real {
            self.studio.cleanup_queued = false;
        }
        self.studio.run = Some(ApplyRun {
            items,
            started: Instant::now(),
            fail: std::mem::take(&mut self.preview_fail),
            real,
            demo: state.demo,
            device: self.selected_tv(state).map(|tv| tv.id.clone()),
            prior: self.runtime.saved_backup(),
            settled: false,
        });
    }
}

fn info_line(lead: &'static [u8], text: &str) -> Div {
    div()
        .flex()
        .items_start()
        .gap(px(12.))
        .child(ui::icon(lead).mt(px(2.)))
        .child(ui::body(text.to_owned()).flex_1().min_w_0())
}

fn switcher_item(
    id: impl Into<ElementId>,
    name: String,
    detail: Option<String>,
    color: u32,
    selected: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .min_h(px(32.))
        .py(px(4.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(RADIUS_CONTROL))
        .cursor_pointer()
        .hover(|s| s.bg(crate::window_effects::surface(pal().surface_2)))
        .when(color != 0, |d| d.child(ui::dot(color)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(ui::body(name).text_color(rgb(pal().text_1)).truncate())
                .when_some(detail, |d, detail| d.child(ui::meta(detail).truncate())),
        )
        .when(selected, |d| {
            d.child(ui::icon(glyph::Check).text_color(rgb(pal().focus)))
        })
}

/// "24 Oct 2026" (UTC) from a millisecond backup session id.
fn short_date(ms: u64) -> String {
    let days = (ms / 86_400_000) as i64;
    // Civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    const NAMES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{day} {} {year}", NAMES[(month - 1) as usize])
}
