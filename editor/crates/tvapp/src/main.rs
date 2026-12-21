#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod actions;
mod second_monitor_ui;
mod template_renders;
mod agent_bridge;
// Shared stdio/native adapter; both sides use a different subset.
#[allow(dead_code)]
mod agent_inbox;
mod agent_page;
mod captures;
mod chrome;
#[cfg(any(test, feature = "headless"))]
#[path = "../../tvadb/tests/support/fake_transport.rs"]
mod cleanup_fake;
#[cfg(any(test, feature = "headless"))]
mod cleanup_journey;
mod cleanup_runtime;
mod cleanup_ui;
mod command_menu;
mod community_presets;
mod community_ui;
mod components;
mod composer;
mod connected;
mod customize;
mod debloat;
mod debloat_fake;
mod debloat_runtime;
#[cfg(any(test, feature = "headless"))]
mod design_fake;
mod design_home;
mod design_review_ui;
mod designer_render_probe;
mod visual_permissions;
mod visual_permissions_ui;
mod designer;
mod design_workspace;
mod demo_recording;
mod designs_current;
mod device_controls;
mod render_tools;
mod app_open;
mod designer_apps;
mod designer_canvas;
mod designer_text;
#[cfg(feature = "headless")]
mod designer_capture;
mod designer_inspector;
mod designer_model;
#[cfg(feature = "headless")]
mod dev_capture;
mod e2e;
mod first_backup;
mod ip_privacy;
mod kit_controls;
mod color_picker;
#[cfg(debug_assertions)]
mod kit_e2e;
mod live_apply;
mod live_home;
mod live_home_ui;
mod live_preview;
mod mirror_decoder;
mod mirror_input;
mod mirror_native;
mod mirror_ui;
mod mirroring;
mod motif_cards;
mod motif_run;
mod native;
mod onboarding;
mod pages;
mod phone_bridge;
mod remote_popover;
mod runtime;
mod presets_library;
mod setup;
mod shell;
mod shell_theme;
mod system_appearance;
mod system_font;
mod shell_layout;
mod spring;
mod studio;
mod theme;
mod thread_store;
mod tv_controls;
mod ui;
#[cfg(test)]
mod desktop_view_test;
#[cfg(test)]
mod expired_review_test;
#[cfg(any(test, feature = "headless"))]
mod ui_check;
#[cfg(any(test, feature = "headless"))]
mod ui_matrix;
mod widget_data;
mod window_effects;
mod ai_usage;
mod calendar_google;
mod hardware_stats;
mod widget_options;
mod saved_designs;
use crate::command_menu::CommandPalette;
use actions::*;
use bezel::{
    motion,
    ui::{input::TextField, palette::PaletteEvent, titlebar::DragState},
};
use gpui::{prelude::*, *};
use runtime::{Phase, Runtime, State, StepStatus};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use theme::*;
use tvadb::brand::DISPLAY_NAME;
const BRANDS: [&str; 6] = ["SONY", "Google TV", "Chromecast", "TCL", "Hisense", "onn."];
const COMMANDS: [&str; 17] = [
    "Detect apps and review cleanup",
    "Find my TV",
    "Customize my cleanup",
    "Undo all changes",
    "Copy caption",
    "Save video · 9:16",
    "Demo: Searching",
    "Demo: TV found",
    "Demo: Applying",
    "Demo: Done",
    "Demo: Restore",
    "Exit demo",
    "Apply selected changes",
    "Choose Light cleanup",
    "Choose Clean cleanup",
    "Choose Max cleanup",
    "Design system",
];
const SETTINGS_SECTIONS: [&str; 5] = ["Appearance", "Connection", "Phone", "Backups", "About"];
const SCENARIOS: [&str; 12] = [
    "nothing-found",
    "still-looking",
    "need-help",
    "allow",
    "refused",
    "timeout",
    "tv-asleep",
    "missing-tools",
    "missing-home-files",
    "already-clean",
    "restore-start",
    "restore-done",
];
fn command_action(index: usize) -> Box<dyn Action> {
    match index {
        0 => Box::new(MainAction),
        1 => Box::new(Detect),
        2 => Box::new(Customize),
        3 => Box::new(Restore),
        4 => Box::new(CopyCaption),
        5 => Box::new(SaveVideo),
        6 => Box::new(DemoSearching),
        7 => Box::new(DemoFound),
        8 => Box::new(DemoApplying),
        9 => Box::new(DemoDone),
        10 => Box::new(DemoRestoring),
        11 => Box::new(DemoOff),
        12 => Box::new(Apply),
        13..=15 => Box::new(ChoosePreset { index: index - 13 }),
        16 => Box::new(DesignSystem),
        i if i >= 17 && i < 17 + SCENARIOS.len() => Box::new(PreviewState {
            name: SCENARIOS[i - 17].into(),
        }),
        i if (NAV_CODE..NAV_CODE + studio::PAGE_COUNT).contains(&i) => Box::new(Navigate {
            page: studio::Page::all().nth(i - NAV_CODE).unwrap(),
        }),
        i if (SHELL_CODE..SHELL_CODE + SHELL_COMMANDS.len()).contains(&i) => {
            match SHELL_COMMANDS[i - SHELL_CODE].1 {
                "settings" => Box::new(Settings),
                "inspector" => Box::new(ToggleInspector),
                "sidebar" => Box::new(ToggleSidebar),
                "review" => Box::new(ReviewQueue),
                "add-tv" => Box::new(AddTv),
                "bridge-start" => Box::new(PhoneBridgeStart),
                "bridge-stop" => Box::new(PhoneBridgeStop),
                "bridge-copy" => Box::new(PhoneBridgeCopy),
                id => Box::new(QuickAction { id: id.into() }),
            }
        }
        _ => Box::new(CloseCommands),
    }
}
const NAV_CODE: usize = 100;
const SHELL_CODE: usize = 200;
/// Shell commands. Preview actions say so in their label.
const SHELL_COMMANDS: [(&str, &str); 13] = [
    ("Open settings", "settings"),
    ("Review pending changes", "review"),
    ("Show or hide the inspector", "inspector"),
    ("Collapse or expand the sidebar", "sidebar"),
    ("Review ads and tracking cleanup", "ads"),
    ("Open Home styles", "movie"),
    ("Take screenshot", "shot"),
    ("Add a TV", "add-tv"),
    ("Simulate a failed apply (preview)", "fail"),
    ("Prompt your agent", "composer"),
    ("Start the phone bridge", "bridge-start"),
    ("Stop the phone bridge", "bridge-stop"),
    ("Copy the phone pair link", "bridge-copy"),
];
/// A palette row: pages under "Go to", everything else under "Actions".
/// Actions that change a TV or a plan show only once typed, and the ones that
/// lead into a review say so.
fn command_entry(code: usize) -> command_menu::Entry {
    let page = (NAV_CODE..NAV_CODE + studio::PAGE_COUNT).contains(&code);
    let review = matches!(code, 0 | 3 | 12);
    let shell = code.checked_sub(SHELL_CODE).and_then(|i| SHELL_COMMANDS.get(i)).map(|c| c.1);
    let typed_only = review
        || matches!(code, 13..=15)
        || matches!(shell, Some("bridge-start" | "bridge-stop" | "fail"));
    command_menu::Entry {
        label: command_label(code),
        group: if page { "Go to" } else { "Actions" },
        typed_only,
        review,
    }
}
fn command_label(code: usize) -> SharedString {
    if code < COMMANDS.len() {
        COMMANDS[code].into()
    } else if code < 17 + SCENARIOS.len() {
        format!("Preview: {}", SCENARIOS[code - 17]).into()
    } else if code >= SHELL_CODE {
        SHELL_COMMANDS[code - SHELL_CODE].0.into()
    } else {
        format!(
            "Go to {}",
            studio::Page::all().nth(code - NAV_CODE).unwrap().label()
        )
        .into()
    }
}
struct TvApp {
    runtime: Runtime,
    cleanup: cleanup_ui::CleanupUi,
    ip_privacy: ip_privacy::IpPrivacy,
    studio: studio::Studio,
    shell_layout: shell_layout::Layout,
    knowledge_profile: String,
    knowledge_scroll: ScrollHandle,
    onboarded: bool,
    onboarding_forced: bool,
    preview_fail: bool,
    workspace_scroll: ScrollHandle,
    /// Settings content. Opening the address form scrolls this to the form.
    settings_scroll: ScrollHandle,
    nav_scroll: ScrollHandle,
    nav_focus: Vec<FocusHandle>,
    backups: shell::BackupFacts,
    agent: agent_page::Page,
    agent_docked: bool,
    agent_motion: theme::PanelTween,
    connected_data: connected::Connected,
    agent_scroll: ScrollHandle,
    review_scroll: ScrollHandle,
    composer_follow: bezel::ui::scroll::FollowState,
    agent_bridge: agent_bridge::Bridge,
    address_images: [ip_privacy::BlurredAddress; 3],
    focus: FocusHandle,
    brand: usize,
    customize: bool,
    debloat_open: bool,
    debloat_scroll: ScrollHandle,
    debloat_focus: Vec<FocusHandle>,
    last_debloat_focus: Option<usize>,
    manual: bool,
    manual_pairing: bool,
    settings_section: usize,
    calendar_message: Option<String>,
    palette: bool,
    address: Entity<TextField>,
    composer_input: Entity<TextField>,
    font_filter: Entity<TextField>,
    /// Settings › Interface font: the installed-family list is open.
    font_picker_open: bool,
    pair_address: Entity<TextField>,
    pair_code: Entity<TextField>,
    toast: Option<(String, Instant)>,
    /// Throttles retries of a failed connection probe; never used for operation errors.
    last_connection_retry: Option<Instant>,
    /// Last automatic Remotif Home presence probe after an operation.
    last_home_probe: Option<Instant>,
    /// TV surfaces are showing still screenshots because live video is not streaming.
    still_preview: bool,
    command: Entity<CommandPalette>,
    slider: f32,
    dragging: bool,
    slider_bounds: Bounds<Pixels>,
    mirror_touch: Option<MirrorTouch>,
    mirror_repeat: mirror_input::RepeatGuard,
    drag: DragState,
    previous_phase: Phase,
    phase_started: Instant,
    grid: Grid,
    last_scan: Instant,
    transition: spring::Spring,
    comparison: spring::Spring,
    last_drag: Instant,
    item_page: usize,
    selected_category: Option<usize>,
    app_categories: bool,
    settings_return_focus: Option<FocusHandle>,
    manual_return_settings: bool,
    manual_return_focus: Option<FocusHandle>,
    commands_return_focus: Option<FocusHandle>,
    acknowledged: bool,
    preview: live_preview::LivePreview,
    mirror: mirroring::Mirror,
    mirror_panel: bool,
    mirror_frame: bool,
    retired_live_image: Option<Arc<RenderImage>>,
    preview_id: u64,
    live_image: Option<Arc<RenderImage>>,
    previous_image: Option<Arc<RenderImage>>,
    before_memory: Option<Arc<RenderImage>>,
    after_memory: Option<Arc<RenderImage>>,
    preview_fade: spring::Spring,
    sidebar_motion: theme::PanelTween,
    sidebar_expanded_override: Option<bool>,
    inspector_motion: theme::PanelTween,
    protected: bool,
    home_highlight: Option<Instant>,
    preview_target: Option<String>,
    design_system: bool,
    dev_mode: bool,
    advanced: bool,
    settings: bool,
    visual_edit_control: visual_permissions::Control,
    setup_started: bool,
    setup_step: usize,
    command_indices: Vec<usize>,
    confirming: bool,
    review_identity: Option<String>,
    presets: presets_library::Presets,
    designer: designer::Designer,
    designs: design_workspace::Workspace,
    community: community_ui::CommunityState,
    device_controls: device_controls::ControlsView,
    app_launchers: device_controls::ControlsView,
    app_open: app_open::View,
    motif_cards: motif_cards::MotifCards,
    hovered_choice: Option<String>,
    row_focus: Vec<FocusHandle>,
    custom_scroll: ScrollHandle,
    inspector_scroll: ScrollHandle,
    last_choice_focus: Option<usize>,
    settings_focus: FocusHandle,
    manual_focus: FocusHandle,
    connect_focus: FocusHandle,
    sheet_focus: FocusHandle,
    remote_popover: remote_popover::Popover,
    remote_anchor: remote_popover::Anchor,
    remote_focus: FocusHandle,
    phone_bridge: phone_bridge::PhoneBridge,
}

struct MirrorTouch {
    device: String,
    frame: mirror_input::Size,
    start: mirror_input::Point<u32>,
    end: mirror_input::Point<u32>,
    start_view: mirror_input::Point<f32>,
    moved: bool,
    began: Instant,
}
impl TvApp {
    fn live_mirror_target(&self) -> Option<(String, mirror_input::Size)> {
        if self.studio.page != studio::Page::Mirror
            || self.runtime.access != runtime::DeviceAccess::Full
            || self.mirror.status() != mirroring::Status::Streaming
        {
            return None;
        }
        let app = self.runtime.state();
        if app.demo || app.busy || !app.idle_connected() {
            return None;
        }
        let selected = app
            .selected_device
            .and_then(|index| app.devices.get(index))
            .filter(|tv| tv.state == "device")?
            .id
            .clone();
        let mirror = self.mirror.shared.lock().unwrap();
        let frame = mirror.latest.as_ref();
        if !mirror_input::stream_target_valid(
            mirror.is_fresh(),
            mirror.target.as_deref(),
            &selected,
            frame.is_some_and(|frame| frame.id == self.preview_id),
        ) {
            return None;
        }
        let frame = frame?;
        Some((
            selected,
            mirror_input::Size {
                width: frame.width,
                height: frame.height,
            },
        ))
    }

    /// Panels, sheets and dialogs that own the keyboard while they are open.
    /// Escape must close them before it can mean Back on the TV.
    fn modal_owns_keyboard(&self) -> bool {
        self.settings
            || self.manual
            || self.palette
            || self.confirming
            || self.customize
            || self.design_system
            || self.debloat_open
            || self.cleanup.open
            || self.studio.switcher
            || self.studio.tray_open
            || self.studio.apk_review.is_some()
            || (self.studio.run.is_some() && !self.studio.sheet_hidden)
            || self.agent.open
            || self.agent_docked
            || self.remote_popover.open
            || self.agent_bridge.has_pending_review()
            || self.agent_bridge.design_review()
            || self.agent_bridge.has_expired_review()
    }

    /// Any app text field at all: search, address, pairing, composer, font filter.
    fn text_field_focused(&self, window: &Window, cx: &App) -> bool {
        [
            &self.address,
            &self.composer_input,
            &self.font_filter,
            &self.pair_address,
            &self.pair_code,
        ]
        .into_iter()
        .any(|field| field.read(cx).focus_handle(cx).is_focused(window))
    }

    /// What the Live TV stage can honestly say about keyboard control.
    fn mirror_keyboard_scope(&self, window: &Window, cx: &App) -> mirror_input::KeyboardScope {
        let state = self.runtime.state();
        mirror_input::KeyboardScope {
            live: self.onboarded
                && !self.onboarding_forced
                && self.mirror_panel
                && self.studio.page == studio::Page::Mirror,
            visible: window.is_visible(),
            full_access: self.runtime.access == runtime::DeviceAccess::Full,
            demo: state.demo,
            connected: self.connected(&state),
            streaming: self.live_mirror_target().is_some(),
            panel: self.modal_owns_keyboard(),
            field: self.text_field_focused(window, cx),
            select: self.focus.is_focused(window)
                || self.sheet_focus.is_focused(window)
                || window.focused(cx).is_none(),
        }
    }
    fn mirror_keyboard_state(&self, window: &Window, cx: &App) -> mirror_input::Keyboard {
        self.mirror_keyboard_scope(window, cx).state()
    }
    /// One d-pad press from the keyboard on the same allowlisted transport as
    /// the remote pad. The scope is rechecked so a stale key down cannot write.
    fn mirror_keyboard_press(&mut self, action: &MirrorPadKey, window: &Window, cx: &mut Context<Self>) {
        let Some(key) = mirror_input::PadKey::from_label(&action.key) else {
            return;
        };
        if !self.mirror_keyboard_state(window, cx).active() {
            return;
        }
        if !self.mirror_repeat.accept(key, Instant::now()) {
            return;
        }
        self.studio.remote_last = Some((key.label(), Instant::now()));
        self.runtime.send_key(key.label());
        cx.notify();
    }

    /// The Live stage's own keyboard status. The engine's last note is shown
    /// while it describes a recent press, so a refusal is never hidden.
    fn mirror_keyboard_hint(&self, window: &Window, cx: &App) -> Option<AnyElement> {
        let scope = self.mirror_keyboard_scope(window, cx);
        crate::mirror_ui::keyboard_hint(scope)
    }

    fn mirror_point(
        &self,
        position: Point<Pixels>,
        frame: mirror_input::Size,
    ) -> Option<mirror_input::Point<u32>> {
        mirror_input::map_contained_point(
            (
                f32::from(self.slider_bounds.origin.x),
                f32::from(self.slider_bounds.origin.y),
                f32::from(self.slider_bounds.size.width),
                f32::from(self.slider_bounds.size.height),
            ),
            frame,
            mirror_input::Point {
                x: f32::from(position.x),
                y: f32::from(position.y),
            },
        )
    }

    fn finish_mirror_touch(&mut self) {
        let Some(touch) = self.mirror_touch.take() else {
            return;
        };
        if self
            .live_mirror_target()
            .as_ref()
            .map(|(device, frame)| (device, frame))
            != Some((&touch.device, &touch.frame))
        {
            return;
        }
        if self.mirror.shared.lock().unwrap().stream_started_at
            .is_none_or(|started| started > touch.began) {
            return;
        }
        let end = if touch.moved { touch.end } else { touch.start };
        self.runtime.send_mirror_touch(
            touch.device,
            self.mirror.shared.clone(),
            touch.frame,
            touch.start,
            end,
            touch.began.elapsed().as_millis().clamp(100, 1500) as u32,
        );
    }

    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_access(window, cx, runtime::review_access())
    }
    fn with_access(
        window: &mut Window,
        cx: &mut Context<Self>,
        access: runtime::DeviceAccess,
    ) -> Self {
        let runtime = if access == runtime::DeviceAccess::Full {
            Runtime::new()
        } else {
            Runtime::with_access(access)
        };
        if access == runtime::DeviceAccess::Full
            && (cfg!(test)
                || std::env::args().any(|a| {
                    a == "--dev"
                        || a == "--capture"
                        || a == "--headless"
                        || a == "--capture-flow"
                        || a == "--capture-designer"
                        || a == "--capture-pages"
                        || a == "--capture-community"
                        || a == "--e2e-matrix"
                }))
        {
            runtime.set_demo(true);
        }
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let dev_mode = access == runtime::DeviceAccess::Full
            && (cfg!(test)
                || std::env::args().any(|a| {
                    a == "--dev"
                        || a == "--capture"
                        || a == "--headless"
                        || a == "--capture-flow"
                        || a == "--capture-designer"
                        || a == "--capture-pages"
                        || a == "--capture-community"
                        || a == "--e2e-matrix"
                }));
        let mut command_indices: Vec<usize> = if dev_mode {
            (0..17 + SCENARIOS.len()).collect()
        } else {
            (NAV_CODE..NAV_CODE + studio::PAGE_COUNT).collect()
        };
        if dev_mode {
            command_indices.extend(NAV_CODE..NAV_CODE + studio::PAGE_COUNT);
            command_indices.extend(SHELL_CODE..SHELL_CODE + SHELL_COMMANDS.len());
        } else {
            command_indices.extend([
                SHELL_CODE,
                SHELL_CODE + 2,
                SHELL_CODE + 3,
                SHELL_CODE + 6,
                SHELL_CODE + 7,
                SHELL_CODE + 10,
                SHELL_CODE + 11,
                SHELL_CODE + 12,
            ]);
        }
        command_indices.retain(|code| {
            if (NAV_CODE..NAV_CODE+studio::PAGE_COUNT).contains(code) {
                !matches!(studio::Page::all().nth(*code-NAV_CODE),Some(studio::Page::HomeScreen|studio::Page::Presets|studio::Page::Remote))
            } else {true}
        });
        if !dev_mode {
            // Detect apps and review cleanup lives only in the palette; its review gate stays.
            command_indices.push(0);
        }
        // Pages first ("Go to"), then actions, keeping the relative order.
        command_indices.sort_by_key(|code| !(NAV_CODE..NAV_CODE + studio::PAGE_COUNT).contains(code));
        let command = cx.new(|cx| {
            CommandPalette::new(command_indices.iter().map(|&i| command_entry(i)).collect(), cx)
        });
        let font_filter = cx.new(|cx| TextField::new(cx).with_placeholder("Search installed fonts"));
        cx.observe(&font_filter, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&command, window, |this, _, event, window, cx| {
            this.close_commands(window, cx);
            match event {
                PaletteEvent::Selected(index) => {
                    this.cleanup.open = false;
                    this.focus.focus(window, cx);
                    window.dispatch_action(command_action(this.command_indices[*index]), cx)
                }
                PaletteEvent::Dismissed => {}
            }
            cx.notify();
        })
        .detach();
        cx.bind_keys([
            KeyBinding::new("enter", ComposerRun, Some("MotifComposer")),
            KeyBinding::new(
                "shift-enter",
                bezel::ui::input::InsertNewline,
                Some("MotifComposer"),
            ),
        ]);
        designer_canvas::register_fonts(cx);
        let nav_scroll = ScrollHandle::new();
        let nav_focus: Vec<_> = studio::RAIL
            .iter()
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        let view = Self {
            runtime,
            cleanup: cleanup_ui::CleanupUi::new(cx),
            ip_privacy: ip_privacy::IpPrivacy::default(),
            studio: studio::Studio::default(),
            shell_layout: shell_layout::Layout::load(cx),
            knowledge_profile: String::new(),
            knowledge_scroll: ScrollHandle::new(),
            onboarded: false,
            onboarding_forced: false,
            preview_fail: false,
            workspace_scroll: ScrollHandle::new(),
            settings_scroll: ScrollHandle::new(),
            nav_scroll,
            nav_focus,
            backups: shell::BackupFacts::default(),
            agent: agent_page::Page::new(),
            agent_docked: false,
            agent_motion: theme::PanelTween::new(0.),
            connected_data: connected::Connected::default(),
            agent_scroll: ScrollHandle::new(),
            review_scroll: ScrollHandle::new(),
            composer_follow: bezel::ui::scroll::FollowState::new(),
            agent_bridge: if access == runtime::DeviceAccess::Full && !dev_mode {
                agent_bridge::Bridge::reopen()
            } else {
                agent_bridge::Bridge::default()
            },
            address_images: Default::default(),
            focus,
            brand: 0,
            customize: false,
            debloat_open: false,
            debloat_scroll: ScrollHandle::new(),
            debloat_focus: Vec::new(),
            last_debloat_focus: None,
            manual: false,
            manual_pairing: false,
            settings_section: 0,
            calendar_message: None,
            palette: false,
            address: cx.new(|cx| TextField::new(cx).with_placeholder("TV address · IP:port")),
            font_filter,
            font_picker_open: false,
            composer_input: cx.new(|cx| {
                TextField::new(cx)
                    .with_placeholder("Ask Motif")
                    .with_key_context("MotifComposer")
                    .with_shape(bezel::ui::input::Shape::Rows(2))
            }),
            pair_address: cx
                .new(|cx| TextField::new(cx).with_placeholder("Pairing address · IP:port")),
            pair_code: cx.new(|cx| TextField::new(cx).with_placeholder("6-digit code")),
            toast: None,
            last_connection_retry: None,
            last_home_probe: None,
            still_preview: false,
            command,
            slider: 0.5,
            dragging: false,
            slider_bounds: Bounds::default(),
            mirror_touch: None,
            mirror_repeat: mirror_input::RepeatGuard::default(),
            drag: DragState::default(),
            previous_phase: Phase::Setup,
            phase_started: Instant::now(),
            grid: grid(1280., 720.),
            last_scan: Instant::now(),
            transition: spring::Spring::new(1.),
            comparison: spring::Spring::new(0.5),
            last_drag: Instant::now(),
            item_page: 0,
            selected_category: None,
            app_categories: false,
            settings_return_focus: None,
            manual_return_settings: false,
            manual_return_focus: None,
            commands_return_focus: None,
            acknowledged: false,
            preview: live_preview::LivePreview::new(),
            mirror: mirroring::Mirror::new(access == runtime::DeviceAccess::Full && !dev_mode),
            mirror_panel: false,
            mirror_frame: false,
            retired_live_image: None,
            preview_id: 0,
            live_image: None,
            previous_image: None,
            before_memory: None,
            after_memory: None,
            preview_fade: spring::Spring::new(1.),
            sidebar_motion: theme::PanelTween::new(shell::SIDEBAR),
            sidebar_expanded_override: None,
            inspector_motion: theme::PanelTween::new(shell::INSPECTOR),
            protected: false,
            home_highlight: None,
            preview_target: None,
            design_system: false,
            dev_mode,
            advanced: false,
            settings: false,
            visual_edit_control: Default::default(),
            setup_started: false,
            setup_step: 0,
            command_indices,
            confirming: false,
            review_identity: None,
            presets: presets_library::Presets::new(),
            designs: design_workspace::Workspace::default(),
            community: community_ui::CommunityState::new(cx),
            device_controls: device_controls::ControlsView::default(),
            app_launchers: device_controls::ControlsView::default(),
            app_open: app_open::View::default(),
            designer: designer::Designer::new(
                (access == runtime::DeviceAccess::Full && !dev_mode).then(designer::designs_dir),
            ),
            motif_cards: motif_cards::MotifCards::default(),
            hovered_choice: None,
            row_focus: Vec::new(),
            custom_scroll: ScrollHandle::new(),
            inspector_scroll: ScrollHandle::new(),
            last_choice_focus: None,
            settings_focus: cx.focus_handle().tab_stop(true),
            remote_focus: cx.focus_handle().tab_stop(true),
            manual_focus: cx.focus_handle().tab_stop(true),
            connect_focus: cx.focus_handle().tab_stop(true),
            sheet_focus: cx.focus_handle().tab_stop(true),
            remote_popover: remote_popover::Popover::default(),
            remote_anchor: Default::default(),
            phone_bridge: phone_bridge::PhoneBridge::default(),
        };
        // Synchronous barrier before returning the quit future: GPUI otherwise only
        // allows 200ms. Mirror's Drop covers last-window removal and view disposal.
        cx.on_app_quit(|view, _| {
            second_monitor_ui::shutdown();
            view.phone_bridge.stop();
            let report = view.mirror.shutdown();
            if !report.workers_complete || report.recovery.is_some() {
                eprintln!("Mirroring normal quit: {report:?}");
            }
            std::future::ready(())
        })
        .detach();
        let close_view = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            let _ = close_view.update(cx, |view, _| {
                second_monitor_ui::shutdown();
                view.phone_bridge.stop();
                view.mirror.shutdown()
            });
            true
        });
        let mirror_window = window.window_handle();
        cx.spawn(async move |this, cx| {
            let mut design_poll_state = String::new();
            loop {
                let period = this
                    .update(cx, |this, _| {
                        if this.mirror.suspends_screenshots() {
                            16
                        } else {
                            100
                        }
                    })
                    .unwrap_or(100);
                cx.background_executor()
                    .timer(Duration::from_millis(period))
                    .await;
                let _ = mirror_window.update(cx, |_, window, cx| {
                    // Release the previous frame after its replacement was
                    // painted. Dropping RenderImage alone does not evict its
                    // GPU atlas tile. Keep the window and its atlas bounded.
                    let _ = this.update(cx, |this, _| {
                        if let Some(image) = this.retired_live_image.take() {
                            let _ = window.drop_image(image);
                        }
                    });
                    // GPUI visibility includes temporary occlusion. Stopping
                    // here and auto-starting in poll_preview caused a restart
                    // loop whenever another window covered this one.
                });
                if this
                    .update(cx, |this, cx| {
                        if QUIT_SIGNAL.load(std::sync::atomic::Ordering::SeqCst) {
                            // SIGTERM/SIGINT: the same Quit path as the menu, so mirroring cleans up.
                            cx.quit();
                        }
                        this.poll_preview();
                        this.phone_bridge.poll();
                        this.runtime.tick_clock();
                        if !cfg!(test) {
                            this.connected_data.poll(&this.runtime);
                        }
                        let had_review = this.agent_bridge.has_pending_review();
                        let home_revision = this.agent_bridge.home_revision;
                        let design_revision = this.agent_bridge.design_revision;
                        this.agent_bridge.poll(&this.runtime);
                        {
                            let state=this.runtime.state();
                            let selected=state.selected_device.and_then(|i|state.devices.get(i)).map(|d|d.id.as_str());
                            this.visual_edit_control.follow(selected);
                        }
                        if this.visual_edit_control.poll() {cx.notify();}
                        if std::mem::take(&mut this.agent_bridge.saved_changed) {
                            this.designer.reload();
                        }
                        if this.agent_bridge.app_open_pending.is_some() {this.app_open.pending=None;this.app_open.message=None;}
                        if home_revision != this.agent_bridge.home_revision
                            || design_revision != this.agent_bridge.design_revision
                        {
                            this.connected_data.refresh_home();
                        }
                        if design_revision != this.agent_bridge.design_revision {
                            this.designer.tv.result = None;
                            this.designer_refresh_status(cx);
                        }
                        let has_review = this.agent_bridge.has_pending_review();
                        if has_review && !had_review {
                            cx.spawn(async move |this,cx| {
                                let _=mirror_window.update(cx,|_,window,cx| {
                                    let _=this.update(cx,|this,cx|this.present_pending_review(window,cx));
                                });
                            }).detach();
                        }
                        if had_review && !has_review {
                            this.connected_data.refresh_home();
                        }
                        if had_review != has_review {
                            this.composer_follow.follow();
                        }
                        this.agent.poll_discovery();
                        if let Some(result) = this.runtime.take_apk_preview() {
                            this.studio.apk_review_loading = false;
                            match result {
                                Ok(review) => this.studio.apk_review = Some(review),
                                Err(error) => this.notice(error, cx),
                            }
                        }
                        if this.agent.open
                            && this.agent_bridge.owner.is_some()
                            && !this.runtime.state().demo
                            && this.runtime.access == runtime::DeviceAccess::Full
                            && this
                                .agent
                                .last_status
                                .is_none_or(|at| at.elapsed() >= Duration::from_secs(1))
                        {
                            this.agent.connected =
                                agent_bridge::connected(&native::data().join("agents"));
                            this.agent.last_status = Some(Instant::now());
                        }
                        let s = this.runtime.state();
                        // Keep looking while no TV is connected yet: a TV that
                        // joins later, or one the person connected with their
                        // own adb, must appear without pressing anything.
                        let tv_pending = s
                            .selected_device
                            .and_then(|i| s.devices.get(i))
                            .is_none_or(|tv| {
                                matches!(tv.state.as_str(), "unauthorized" | "discovered")
                            });
                        if (s.phase == Phase::Searching || tv_pending)
                            && !s.demo
                            && this.last_scan.elapsed() > Duration::from_secs(3)
                        {
                            this.runtime.scan();
                            this.last_scan = Instant::now();
                        }
                        // Workers still poll at 100 ms. Idle design pages need a
                        // redraw only when their shared device state changes or
                        // their sample clock advances. Local edits and worker
                        // completions already notify their own view updates.
                        let idle_design = matches!(
                            this.studio.page,
                            studio::Page::Designer | studio::Page::Presets
                        )
                            && s.idle_connected()
                            && !this.agent.open
                            && !this.settings
                            && !this.customize
                            && !this.palette
                            && !this.confirming
                            && !this.manual
                            && !has_review
                            && !had_review;
                        if idle_design {
                            // Compare the complete runtime state, including
                            // inventory results that can arrive between polls.
                            let current = format!("{s:?}|{}", this.runtime.note.lock().unwrap());
                            let clock_changed = this.designer.refresh_sample();
                            if current != design_poll_state || clock_changed {
                                design_poll_state = current;
                                cx.notify();
                            }
                        } else {
                            design_poll_state.clear();
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        if access != runtime::DeviceAccess::Offline
            && !cfg!(test)
            && !std::env::args().any(|a| {
                a == "--headless" || a == "--capture" || a == "--capture-flow" || a == "--dev"
            })
        {
            view.runtime.scan();
        }
        if e2e::enabled() && !cfg!(test) {
            e2e::start(window, cx);
        }
        view
    }
    fn dismiss_mirror(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.mirror_panel {
            self.set_settings(false);
            self.mirror.stop();
            self.mirror_panel = false;
            if self.studio.page == studio::Page::Mirror {
                self.studio.page = studio::Page::Home;
            }
            self.focus.focus(window, cx);
        }
    }
    pub(crate) fn poll_preview(&mut self) {
        let mut state = self.runtime.state();
        // After a restore or an install the TV's package list may have changed
        // without a new connection. A launcher can also appear or disappear
        // outside Remotif, so re-read presence while the connection is idle.
        if !state.demo
            && state.idle_connected()
            && self
                .last_home_probe
                .is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(10))
        {
            self.last_home_probe = Some(std::time::Instant::now());
            self.runtime.probe_home();
            state = self.runtime.state();
        }
        // Only a connection-health error is retried, and only for the same
        // selected device. The probe itself must succeed before Found returns;
        // install/apply/security failures never get here and are never erased.
        if state.connection_retry().is_some()
            && self
                .last_connection_retry
                .is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(10))
        {
            self.last_connection_retry = Some(std::time::Instant::now());
            self.runtime.inspect_selected();
            state = self.runtime.state();
        }
        let target = if state.demo {
            None
        } else {
            state
                .selected_device
                .and_then(|i| state.devices.get(i))
                .filter(|tv| tv.state == "device")
                .map(|tv| tv.id.clone())
        };
        if target != self.preview_target {
            if self.preview_target.is_some() {
                self.agent.selected_tv_changed();
                self.agent_bridge.cancel();
            }
            self.retired_live_image = self.live_image.take();
            self.mirror_frame = false;
            self.previous_image = None;
            self.before_memory = None;
            self.after_memory = None;
            self.preview_id = 0;
            self.protected = false;
            self.preview_target = target.clone();
        }
        let onboarding_tv_surface = state.phase == Phase::Found
            && (!self.onboarded || self.onboarding_forced);
        let actual_tv_surface = onboarding_tv_surface
            || self.customize
            || matches!(self.studio.page,
                studio::Page::Home | studio::Page::Cleanup | studio::Page::HomeScreen | studio::Page::Mirror);
        let mirror_visible = actual_tv_surface && !self.settings && target.is_some();
        if let Some(target) = target.as_deref() {
            self.mirror.sweep_leftovers(target);
        }
        self.mirror.follow(target.as_deref(), mirror_visible);
        if !state.busy {self.mirror.retry_cleanup();}
        // Live video is optional: without its helpers, or after a failed
        // session, the still capture worker keeps TV surfaces showing the TV
        // instead of a dead frame. Screenshots never claim to be video.
        let still_preview = mirror_visible
            && self.runtime.access == runtime::DeviceAccess::Full
            && matches!(
                self.mirror.status(),
                mirroring::Status::Idle
                    | mirroring::Status::Fallback
                    | mirroring::Status::CleanupNeeded
            );
        self.still_preview = still_preview;
        self.preview.set_target(
            if still_preview { target.clone() } else { None },
            state.busy,
        );
        if mirror_visible && !state.busy && matches!(state.phase, Phase::Found | Phase::Done) {
            if let Some(target) = target.as_deref() { self.mirror.ensure_running(target); }
        }
        let (streamed, from_mirror) = {
            let mirror = self.mirror.shared.lock().unwrap();
            let live = (state.demo || mirror.target == target).then(|| mirror.latest.clone()).flatten();
            match live {
                Some(frame) => (Some(frame), true),
                None if !state.demo => (self.preview.latest(), false),
                None => (None, false),
            }
        };
        // Missing output during reconnect does not clear the retained image.
        let Some(frame) = streamed.filter(|f| {
            f.id != self.preview_id || from_mirror != self.mirror_frame
        }) else {
            return;
        };
        self.mirror_frame = from_mirror;
        self.preview_id = frame.id;
        self.protected = frame.status == live_preview::PreviewStatus::MostlyBlack;
        let _latency = frame.latency;
        let mut bgra = frame.rgba.to_vec();
        for pixel in bgra.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let pixels = image::RgbaImage::from_raw(frame.width, frame.height, bgra)
            .expect("decoded preview dimensions");
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]));
        self.retired_live_image = self.live_image.replace(image.clone());
        self.previous_image = None;
        if from_mirror || self.protected {
            self.previous_image = None;
        }
        if state.phase == Phase::Done {
            self.after_memory = Some(image);
        }
        self.preview_fade.reset(if self.previous_image.is_some() {
            0.
        } else {
            1.
        });
        self.preview_fade.target = 1.;
    }
    fn release_comparison(&mut self, cx: &mut Context<Self>) {
        self.dragging = false;
        self.comparison.value = self.slider;
        self.comparison.velocity = self.comparison.velocity.clamp(-4., 4.);
        let projected = (self.slider + self.comparison.velocity * 0.12).clamp(0., 1.);
        self.comparison.target = [0., 0.5, 1.]
            .into_iter()
            .min_by(|a, b| (a - projected).abs().total_cmp(&(b - projected).abs()))
            .unwrap();
        motion::Painter::of(cx).lease(120., motion::FADE_IN.total(), cx);
        cx.notify();
    }
    fn primary(&mut self) {
        let state = self.runtime.state();
        if state.busy {
            return;
        }
        if state.devices.is_empty() || state.phase == Phase::Error {
            self.runtime.scan();
        } else if let Some(tv) = state.selected_device.and_then(|i| state.devices.get(i)) {
            if tv.state == "device" && (state.demo || state.inventory_ready()) {
                self.confirming = true;
                self.studio.cleanup_queued = true;
                self.review_identity = Some(self.runtime.review_identity());
            } else if tv.state == "pairing" {
                self.manual = true;
                self.set_settings(true);
            } else {
                self.runtime.inspect_selected();
            }
        }
    }
    fn notice(&mut self, text: String, cx: &mut Context<Self>) {
        self.toast = Some((text, Instant::now()));
        cx.notify();
    }
    /// Explicit bridge start for the selected TV. Never called on launch.
    fn start_phone_bridge(&mut self, cx: &mut Context<Self>) {
        let state = self.runtime.state();
        if state.demo {
            self.notice(
                "The phone bridge follows a real TV. Connect your TV, then try again.".into(),
                cx,
            );
            return;
        }
        let Some(tv) = state.selected_device.and_then(|i| state.devices.get(i)).cloned() else {
            self.notice(
                "Connect your TV in Remotif before starting the phone bridge.".into(),
                cx,
            );
            return;
        };
        if tv.state != "device" {
            self.notice(
                "The TV is not ready. Open it on the TV and allow debugging first.".into(),
                cx,
            );
            return;
        }
        match self.phone_bridge.start(&tv.id) {
            Ok(()) => {
                self.set_settings(true);
                self.palette = false;
                self.notice(format!("Phone bridge running for {}.", tv.name), cx);
            }
            Err(error) => self.notice(error, cx),
        }
    }
    fn stop_phone_bridge(&mut self, cx: &mut Context<Self>) {
        let was_running = self.phone_bridge.running();
        self.phone_bridge.stop();
        self.notice(
            if was_running {
                "Phone bridge stopped. The pair link and token no longer work."
            } else {
                "The phone bridge is already stopped."
            }
            .into(),
            cx,
        );
    }
    fn copy_phone_link(&mut self, cx: &mut Context<Self>) {
        let Some(link) = self.phone_bridge.link().map(str::to_string) else {
            self.notice("Start the phone bridge first, then copy its pair link.".into(), cx);
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(link));
        self.notice("Phone pair link copied.".into(), cx);
    }
    fn chrome(&self, state: &State, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        chrome::render(
            state,
            self.runtime.access,
            &self.drag,
            window,
            cx,
            &self.settings_focus,
            (&self.ip_privacy, self.onboarded && !self.onboarding_forced),
            self.studio.sidebar_collapsed || self.sidebar_motion.value()<=shell::RAIL,
            self.agent_docked,
            self.agent_bridge.has_pending_review(),
            (self.remote_popover.open, &self.remote_anchor, &self.remote_focus),
            (self.studio.navigation.can_back(), self.studio.navigation.can_forward()),
        )
    }
    fn history_step(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette || self.studio.switcher || self.remote_popover.open || self.confirming || self.studio.apk_review.is_some() || self.agent_bridge.has_pending_review() || (self.studio.run.is_some() && !self.studio.sheet_hidden) { return; }
        let route = if back { self.studio.navigation.back() } else { self.studio.navigation.forward() };
        if let Some(route) = route {
            self.studio.navigating_history = true;
            match route {
                studio::Route::Page(page) => self.go(page, window, cx),
                studio::Route::Settings => if !self.settings { window.dispatch_action(Box::new(Settings), cx); },
            }
            self.studio.navigating_history = false;
            cx.notify();
        }
    }
    /// A pending request is a visible native decision, never a hidden composer detail.
    fn present_pending_review(&mut self,window:&mut Window,cx:&mut Context<Self>) {
        self.set_settings(false);
        self.set_agent_docked(true,window,cx);
        self.composer_follow.follow();
        window.activate_window();
        cx.notify();
    }
    fn set_settings(&mut self, open: bool) {
        self.settings = open;
        if !open {
            self.ip_privacy.revealed = false;
        }
    }
    fn private_text(&self, text: impl AsRef<str>) -> String {
        self.ip_privacy.text(text.as_ref())
    }
    fn private_muted(&self, id: &'static str, text: impl AsRef<str>) -> Div {
        self.private_label(id, text)
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(rgb(pal().text_2))
    }
    fn private_label(&self, id: &'static str, text: impl AsRef<str>) -> Div {
        let text = text.as_ref();
        let painted = self.private_text(text);
        div().flex().items_center().gap(px(4.)).min_w_0().child(
            div()
                .min_w_0()
                .debug_selector({
                    let painted = painted.clone();
                    move || format!("privacy-text:{painted}")
                })
                .child(Text::new(format!("{id}-text").into(), painted.into())),
        )
    }
    fn connection_address(&self, address: &str, cache: usize, window: &Window) -> AnyElement {
        if self.ip_privacy.revealed {
            div()
                .debug_selector({
                    let address = address.to_owned();
                    move || format!("privacy-text:{address}")
                })
                .child(address.to_owned())
                .into_any_element()
        } else {
            let (image, width) = self.address_images[cache].image(address, window.scale_factor());
            div()
                .id(("blurred-address", cache))
                .debug_selector(|| "connection-address-blurred".into())
                .aria_label("TV address hidden")
                .child(
                    img(image)
                        .w(px(width))
                        .h(px(28.))
                        .object_fit(ObjectFit::Contain),
                )
                .into_any_element()
        }
    }
    fn tv(&self, state: &State, cx: &mut Context<Self>) -> impl IntoElement {
        let searching = matches!(state.phase, Phase::Setup | Phase::Searching);
        let onboarding_tv_surface = state.phase == Phase::Found
            && (!self.onboarded || self.onboarding_forced);
        let actual_tv_surface = onboarding_tv_surface || self.customize || matches!(self.studio.page,
            studio::Page::Home | studio::Page::Cleanup | studio::Page::HomeScreen | studio::Page::Mirror);
        let done = state.phase == Phase::Done && state.snapshot_available && !actual_tv_surface;
        let _clock_tracking = CLOCK_TRACKING;
        let entity = cx.entity().downgrade();
        let before_image = state
            .before
            .clone()
            .map(ImageSource::from)
            .or_else(|| self.before_memory.clone().map(ImageSource::from));
        let image = if searching {
            None
        } else if done {
            state
                .after
                .clone()
                .map(ImageSource::from)
                .or_else(|| self.after_memory.clone().map(ImageSource::from))
        } else if state.phase == Phase::Done && !actual_tv_surface {
            before_image.clone()
        } else if actual_tv_surface && !state.demo {
            self.live_image.clone().map(ImageSource::from)
                .or_else(|| state.preview.clone().or(state.before.clone()).map(ImageSource::from))
                .or_else(|| self.before_memory.clone().map(ImageSource::from))
        } else {
            self.previous_image
                .clone()
                .filter(|_| !state.demo || self.mirror_frame)
                .filter(|_| self.preview_fade.value < 0.999)
                .or(self
                    .live_image
                    .clone()
                    .filter(|_| !state.demo || self.mirror_frame))
                .map(ImageSource::from)
                .or_else(|| {
                    state
                        .preview
                        .clone()
                        .or(state.before.clone())
                        .map(ImageSource::from)
                })
        };
        let waiting_for_picture = image.is_none() && actual_tv_surface && !state.demo && !searching;
        let width = f32::from(self.slider_bounds.size.width).max(1.);
        div()
            .relative()
            .flex_shrink_0()
            .w(px(self.grid.preview_w))
            .h(px(self.grid.row_h))
            .child(
                div()
                    .relative()
                    .size_full()
                    .rounded(px(RADIUS_MEDIA))
                    .border(px(hairline()))
                    .border_color(rgb(pal().border))
                    .child(
                        div()
                            .id("tv-screen")
                            .relative()
                            .size_full()
                            .rounded(px(RADIUS_MEDIA))
                            .overflow_hidden()
                            .bg(rgb(pal().preview))
                            .when(waiting_for_picture, |d| d.child(
                                div().absolute().size_full().flex().items_center().justify_center()
                                    .child(ui::meta(if self.still_preview {
                                        "Screenshot preview · reading your TV…"
                                    } else {
                                        self.mirror.picture_status()
                                    }))
                            ))
                            .when_some(image, |d, path| {
                                d.child(
                                    img(path)
                                        .absolute()
                                        .size_full()
                                        .object_fit(ObjectFit::Contain),
                                )
                            })
                            .when(
                                (!state.demo || self.mirror_frame)
                                    && !done
                                    && self.live_image.is_some(),
                                |d| {
                                    d.child(
                                        img(self.live_image.clone().unwrap())
                                            .absolute()
                                            .size_full()
                                            .object_fit(ObjectFit::Contain)
                                            .opacity(self.preview_fade.value.clamp(0., 1.)),
                                    )
                                },
                            )
                            .when(self.protected, |d| {
                                d.child(
                                    preview_chip()
                                        .absolute()
                                        .bottom(px(SPACE[3]))
                                        .left(px(SPACE[3]))
                                        .right(px(SPACE[3]))
                                        .px(px(SPACE[3]))
                                        .py(px(STACK_TIGHT))
                                        .text_size(px(12.))
                                        .line_height(px(16.))
                                        .child("Screen mostly black · content may be protected"),
                                )
                            })
                            .when(
                                state.demo
                                    && !self.mirror_frame
                                    && !searching
                                    && state.before.is_none(),
                                |d| {
                                    d.child(pages::customize_home::google_tv_home(
                                        &self.studio,
                                        self.grid.preview_w,
                                        self.grid.row_h,
                                        "Demo · not your TV",
                                    ))
                                },
                            )
                            .when(self.customize && state.demo, |d| {
                                d.child(self.cleanup_preview(state))
                            })
                            .when(searching, |d| {
                                d.child(
                                    div()
                                        .size_full()
                                        .flex()
                                        .flex_col()
                                        .items_center()
                                        .justify_center()
                                        .gap(px(12.))
                                        .child(
                                            chrome::line_icon(chrome::MONITOR_ICON)
                                                .size(px(24.))
                                                .text_color(rgb(pal().text_3)),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(13.))
                                                .line_height(px(20.))
                                                .text_color(rgb(pal().text_2))
                                                .child(
                                                    if self.runtime.access
                                                        == runtime::DeviceAccess::Offline
                                                    {
                                                        "Connect a TV to see its Home screen"
                                                    } else {
                                                        "Looking for your TV"
                                                    },
                                                ),
                                        ),
                                )
                            })
                            .when(done, |d| {
                                d.when(state.demo && state.before.is_none(), |d| {
                                    d.child(
                                        div()
                                            .absolute()
                                            .left_0()
                                            .top_0()
                                            .h_full()
                                            .w(relative(self.slider.clamp(0., 1.)))
                                            .overflow_hidden()
                                            .bg(crate::window_effects::surface(pal().surface_3))
                                            .p(px(SPACE[5]))
                                            .flex()
                                            .flex_col()
                                            .gap(px(SPACE[3]))
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .line_height(px(16.))
                                                    .text_color(rgb(pal().text_3))
                                                    .child("ILLUSTRATIVE BEFORE"),
                                            )
                                            .child(
                                                div()
                                                    .h(px(115.))
                                                    .rounded(px(STACK_TIGHT))
                                                    .bg(crate::window_effects::surface(pal().surface_3))
                                                    .p(px(SPACE[4]))
                                                    .text_size(px(20.))
                                                    .line_height(px(28.))
                                                    .child("Featured content"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.))
                                                    .line_height(px(16.))
                                                    .text_color(rgb(pal().text_2))
                                                    .child("Recommendations · Promotions"),
                                            ),
                                    )
                                })
                                .when_some(before_image, |d, path| {
                                    d.child(
                                        div()
                                            .absolute()
                                            .left_0()
                                            .top_0()
                                            .h_full()
                                            .w(relative(self.slider.clamp(0., 1.)))
                                            .overflow_hidden()
                                            .child(
                                                img(path)
                                                    .w(px(width))
                                                    .h_full()
                                                    .object_fit(ObjectFit::Contain),
                                            ),
                                    )
                                })
                                .child(
                                    preview_chip()
                                        .absolute()
                                        .left(px(SPACE[3]))
                                        .top(px(SPACE[3]))
                                        .px(px(SPACE[3]))
                                        .py(px(INSET))
                                        .text_size(px(11.))
                                        .line_height(px(16.))
                                        .child("Before"),
                                )
                                .child(
                                    preview_chip()
                                        .absolute()
                                        .right(px(SPACE[3]))
                                        .top(px(SPACE[3]))
                                        .px(px(SPACE[3]))
                                        .py(px(INSET))
                                        .text_size(px(11.))
                                        .line_height(px(16.))
                                        .child("After"),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .left(relative(self.slider))
                                        .top_0()
                                        .h_full()
                                        .w(px(2.))
                                        .bg(rgb(pal().text_1))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            div()
                                                .w(px(32.))
                                                .h(px(32.))
                                                .flex_shrink_0()
                                                .rounded(px(8.))
                                                .bg(rgb(pal().text_1))
                                                .text_color(rgb(pal().surface_0))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(
                                                    chrome::line_icon(components::COMPARE)
                                                        .text_color(rgb(ON_PRIMARY)),
                                                ),
                                        ),
                                )
                            })
                            .child(
                                canvas(
                                    |bounds, _, _| bounds,
                                    move |_, bounds, _, cx| {
                                        let _ = entity
                                            .update(cx, |this, _| this.slider_bounds = bounds);
                                    },
                                )
                                .absolute()
                                .size_full(),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                                    if this.studio.page == studio::Page::Mirror {
                                        // Clicking the picture hands the keyboard
                                        // to the Live stage for Enter/arrows.
                                        this.focus.focus(window, cx);
                                        this.mirror_touch = this
                                            .live_mirror_target()
                                            .and_then(|(device, frame)| {
                                                this.mirror_point(event.position, frame).map(|point| MirrorTouch {
                                                    device,
                                                    frame,
                                                    start: point,
                                                    end: point,
                                                    start_view: mirror_input::Point {
                                                        x: f32::from(event.position.x),
                                                        y: f32::from(event.position.y),
                                                    },
                                                    moved: false,
                                                    began: Instant::now(),
                                                })
                                            });
                                        cx.notify();
                                    } else if this.runtime.state().phase == Phase::Done {
                                        this.dragging = true;
                                        this.last_drag = Instant::now();
                                        this.comparison.velocity = 0.;
                                        this.slider = rubber_band(
                                            (event.position.x - this.slider_bounds.origin.x)
                                                / this.slider_bounds.size.width,
                                        );
                                        cx.notify();
                                    }
                                }),
                            )
                            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                                if this.mirror_touch.is_some() {
                                    let live = this.live_mirror_target();
                                    let frame = this.mirror_touch.as_ref().map(|touch| touch.frame);
                                    let mapped = frame.and_then(|frame| this.mirror_point(event.position, frame));
                                    if let Some(touch) = this.mirror_touch.as_mut() {
                                        if live.as_ref().map(|(device, frame)| (device, frame))
                                            != Some((&touch.device, &touch.frame))
                                        {
                                            this.mirror_touch = None;
                                            return;
                                        }
                                        let x = f32::from(event.position.x);
                                        let y = f32::from(event.position.y);
                                        let dx = x - touch.start_view.x;
                                        let dy = y - touch.start_view.y;
                                        touch.moved |= dx * dx + dy * dy >= 16.0;
                                        if let Some(point) = mapped {
                                            touch.end = point;
                                        }
                                    }
                                } else if this.dragging {
                                    let next = rubber_band(
                                        (event.position.x - this.slider_bounds.origin.x)
                                            / this.slider_bounds.size.width,
                                    );
                                    this.comparison.velocity = (next - this.slider)
                                        / this.last_drag.elapsed().as_secs_f32().max(0.008);
                                    this.last_drag = Instant::now();
                                    this.slider = next;
                                    cx.notify();
                                }
                            }))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    if this.mirror_touch.is_some() {
                                        this.finish_mirror_touch();
                                        cx.notify();
                                    } else if this.dragging {
                                        this.release_comparison(cx);
                                    }
                                }),
                            )
                            .on_mouse_up_out(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    if this.mirror_touch.is_some() {
                                        this.finish_mirror_touch();
                                        cx.notify();
                                    } else if this.dragging {
                                        this.release_comparison(cx);
                                    }
                                }),
                            ),
                    ),
            )
    }
    fn primary_button(&self, label: &str, busy: bool) -> gpui_base::Button {
        components::control(
            "primary",
            label.to_owned(),
            if label == "Detect & Apply" {
                components::ButtonKind::Primary
            } else {
                components::ButtonKind::Secondary
            },
            !busy,
        )
        .w_full()
    }
    fn blocked_in_preview(&mut self, cx: &mut Context<Self>) -> bool {
        if self.runtime.access == runtime::DeviceAccess::Offline && !self.runtime.state().demo {
            self.notice("TV connections and changes are off in this preview. Open Remotif normally to connect.".into(),cx);
            true
        } else {
            false
        }
    }
    fn set_shell_theme(&mut self, index: usize, cx: &mut Context<Self>) {
        if !shell_theme::set_active(index) {
            return;
        }
        shell_theme::save();
        shell_theme::apply(cx);
    }
    fn reset_shell_theme(&mut self, cx: &mut Context<Self>) {
        shell_theme::reset();
        shell_theme::apply(cx);
    }
    fn set_interface_font(&mut self, family: &str, cx: &mut Context<Self>) {
        if system_font::set_choice(system_font::FontChoice::from_id(family)) {
            shell_theme::save();
            shell_theme::apply(cx);
        }
    }
    /// Interface font: System (the desktop's), bundled Outfit, or an installed
    /// family from a searchable list. App chrome only.
    fn interface_font_card(&self, cx: &App) -> impl IntoElement {
        use system_font::FontChoice;
        let choice = system_font::choice();
        let system = system_font::system();
        let picking = self.font_picker_open || matches!(choice, FontChoice::Family(_));
        let selected = match &choice {
            _ if picking => 2,
            FontChoice::System => 0,
            FontChoice::Bundled => 1,
            FontChoice::Family(_) => 2,
        };
        let query = self.font_filter.read(cx).content().to_lowercase();
        let matches: Vec<&str> = system_font::installed()
            .into_iter()
            .filter(|name| query.is_empty() || name.to_lowercase().contains(query.trim()))
            .take(60)
            .collect();
        let current = match &choice {
            FontChoice::Family(family) if !system_font::honoured() => {
                format!("{family} isn't installed; showing {}", system.family)
            }
            FontChoice::Family(family) => format!("Using {family}"),
            FontChoice::Bundled => "Using Outfit (bundled)".into(),
            FontChoice::System => format!("Using {} ({})", system.family, system.source),
        };
        let current = if picking && !matches!(choice, FontChoice::Family(_)) {
            let now = if matches!(choice, FontChoice::Bundled) { "Outfit".to_string() } else { system.family.to_string() };
            format!("Choose a family below · currently {now}")
        } else {
            current
        };
        let chosen = match &choice {
            FontChoice::Family(family) => Some(family.to_lowercase()),
            _ => None,
        };
        div()
            .debug_selector(|| "interface-font".into())
            .flex()
            .flex_col()
            .gap(px(8.))
            .w_full()
            .min_w_0()
            .child(ui::field_label("Interface font"))
            .child(crate::ui::segmented(
                "interface-font-mode",
                &["System", "Outfit", "Installed…"],
                selected,
                |index, window, cx| {
                    if index == 2 {
                        window.dispatch_action(Box::new(OpenFontPicker), cx);
                        return;
                    }
                    let family = if index == 0 { String::new() } else { "Outfit".into() };
                    window.dispatch_action(Box::new(system_font::SetInterfaceFont { family }), cx)
                },
            ))
            .child(
                div()
                    .debug_selector(|| "interface-font-status".into())
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(pal().text_2))
                    .child(current),
            )
            .when(picking, |d| d.child(div().max_w(px(420.)).child(crate::kit_controls::text_field(
                &self.font_filter,
                "Search installed fonts",
            ))))
            .when(picking, |d| d.child(
                div()
                    .id("interface-font-list")
                    .debug_selector(|| "interface-font-list".into())
                    .max_w(px(420.))
                    .h(px(132.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .rounded(px(theme::RADIUS))
                    .border(px(1.))
                    .border_color(rgb(pal().border))
                    .children(matches.iter().enumerate().map(|(i, family)| {
                        let on = chosen.as_deref() == Some(&family.to_lowercase());
                        let name = family.to_string();
                        components::tab(
                            SharedString::from(format!("interface-font-{i}")),
                            SharedString::from(name.clone()),
                            on,
                        )
                        .w_full()
                        .justify_start()
                        .on_click(move |_, window, cx| {
                            window.dispatch_action(
                                Box::new(system_font::SetInterfaceFont { family: name.clone() }),
                                cx,
                            )
                        })
                    }))
                    .when(matches.is_empty(), |d| d.child(muted("No installed font matches."))),
            ))
    }
    /// Settings › Appearance: System / Light / Dark on top, the custom dark
    /// palettes below, and one honest line about what is being followed.
    fn appearance_card(&self, cx: &App) -> impl IntoElement {
        let choice = shell_theme::choice();
        let mode = shell_theme::MODES.iter().position(|m| *m == choice).unwrap_or(usize::MAX);
        div()
            .debug_selector(|| "appearance-card".into())
            .flex()
            .flex_col()
            .gap(px(12.))
            .w_full()
            .min_w_0()
            .child(ui::section("Appearance"))
            .child(muted(
                "App chrome only · TV artwork, previews and designs keep their own colors.",
            ))
            .child(crate::ui::segmented(
                "theme-mode",
                &["System", "Light", "Dark"],
                mode,
                |index, window, cx| {
                    window.dispatch_action(
                        Box::new(SetShellTheme { index: shell_theme::MODES[index].index() }),
                        cx,
                    )
                },
            ))
            .child(
                div()
                    .debug_selector(|| "theme-status".into())
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(pal().text_2))
                    .child(shell_theme::status()),
            )
            .when(window_effects::capabilities().transparency || window_effects::capabilities().blur, |d| {
                let effects = window_effects::capabilities();
                let settings = window_effects::settings();
                let reduced = window_effects::reduced_transparency();
                let selected = window_effects::TRANSPARENCY_STEPS.iter()
                    .position(|step| *step == settings.transparency).unwrap_or(0);
                d.child(div().h(px(1.)).my(px(8.)).bg(rgb(pal().border)))
                    .child(ui::field_label("Window"))
                    .child(ui::meta(format!("Backend: {}", effects.backend)))
                    .when(effects.transparency && !reduced, |d| d
                        .child(ui::meta("Per-pixel background alpha only; text stays opaque. Opaque is the default."))
                        .child(crate::ui::segmented("window-transparency", &window_effects::STEP_LABELS, selected,
                            |index, window, cx| window.dispatch_action(Box::new(SetWindowTransparency { index }), cx))))
                    .when(reduced, |d| d.child(ui::meta(
                        "Your desktop's reduced-transparency preference is on, so window effects stay opaque.")))
                    .when(effects.blur && !reduced, |d| d.child(ui::row_wrap(
                        "window-blur", None, "Blur behind window",
                        "Compositor blur; text stays opaque.")
                        .child(div().debug_selector(|| "appearance-blur-control".into()).flex().child({
                            use gpui_component::Sizable as _;
                            components::switch(SharedString::from("window-blur-switch").into(), settings.blur, true)
                            .large()
                            .tab_stop(true)
                            .accessibility_label("Blur behind window")
                            .on_change(move |_, window, cx| {
                                window.dispatch_action(Box::new(SetWindowBlur { on: !settings.blur }), cx);
                            })}))))
                    .when(!effects.transparency, |d| d.child(ui::meta(format!(
                        "Window transparency is unavailable: {}", effects.reason))))
                    .when(effects.transparency && !effects.blur, |d| d.child(ui::meta(
                        "Compositor blur is unavailable in this build; only background alpha is offered.")))
            })
            .child(
                div().pt(px(8.)).flex().flex_col().gap(px(2.))
                    .child(ui::field_label("Or use a Remotif palette"))
                    .child(ui::meta("Always dark. Choosing one overrides System, Light and Dark.")),
            )
            .child(
                div().grid().grid_cols(2).gap(px(8.)).children(
                    shell_theme::PRESETS.iter().enumerate().map(|(index, preset)| {
                        let custom = shell_theme::Choice::Custom(index);
                        components::theme_option(custom.index(), preset, choice == custom)
                            .into_any_element()
                    }),
                ),
            )
            .when(matches!(choice, shell_theme::Choice::Custom(_)), |d| d.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(ui::meta(format!("Using the {} palette", choice.label())))
                    .child(
                        components::control(
                            "theme-reset",
                            "Follow system",
                            components::ButtonKind::Secondary,
                            true,
                        )
                        .debug_selector(|| "theme-reset".into())
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(ResetShellTheme), cx)
                        }),
                    ),
            ))
            .child(div().h(px(1.)).my(px(8.)).bg(rgb(pal().border)))
            .child(self.interface_font_card(cx))
    }
    /// An amber-iconed line in readable ink: amber text fails contrast on light.
    fn warning_line(text: impl Into<SharedString>) -> impl IntoElement {
        div()
            .flex()
            .items_start()
            .gap(px(8.))
            .child(ui::icon(bezel::icons::glyph::TriangleAlert).text_color(rgb(pal().warning_text)))
            .child(ui::body(text).text_color(rgb(pal().text_1)).flex_1().min_w_0())
    }
    fn settings_section_list(&self, section: usize, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .debug_selector(|| "settings-sections".into())
            .w(px(180.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(SETTINGS_SECTIONS.iter().enumerate().map(|(index, name)| {
                components::tab(
                    SharedString::from(format!("settings-section-{}", name.to_lowercase())),
                    *name,
                    section == index,
                )
                .debug_selector({
                    let id = format!("settings-section-{}", name.to_lowercase());
                    move || id.clone()
                })
                .w_full()
                .justify_start()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_section = index;
                    cx.notify();
                }))
            }))
    }
    /// Read-only Google Calendar: setup-required, disconnected and connected are distinct.
    /// Consent starts only from this native button; MCP cannot begin or approve it.
    fn google_calendar_panel(&self, state: &State, _cx: &mut Context<Self>) -> AnyElement {
        let status = calendar_google::status();
        let configured = status["configured"] == true;
        let connected = status["connected"] == true;
        let connecting = status["state"] == "connecting";
        let label = if connecting {
            "Waiting for consent"
        } else if !configured {
            "Setup required"
        } else if !connected {
            "Not connected"
        } else {
            "Connected · read only"
        };
        let detail = if !configured {
            "No Google OAuth application config is installed. Remotif does not create credentials or open a fake connected state."
        } else if !connected {
            "Connect your own Google account. Consent opens in your browser and grants read-only calendar access; Remotif never sees your password."
        } else {
            "Calendar events stay on this computer until the selected TV shows a reviewed calendar widget. The TV receives only a sanitized snapshot."
        };
        let ready = state
            .selected_device
            .and_then(|index| state.devices.get(index))
            .is_some_and(|tv| tv.state == "device");
        div().w_full().flex().flex_col().gap(px(10.))
            .child(
                ui::inner_group()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div().flex().items_center().justify_between().gap(px(8.))
                            .child(ui::title("Google Calendar"))
                            .child(ui::badge(label, if connected { ui::Tone::Success } else if !configured { ui::Tone::Amber } else { ui::Tone::Neutral })),
                    )
                    .child(ui::body(detail))
                    .child(ui::meta("Read-only Calendar API · multiple calendars · all-day and time-zone aware. No event descriptions, attendees or meeting links are delivered."))
                    .when(!configured, |d| {
                        d.child(ui::disclosure(
                            "google-calendar-setup",
                            "OAuth setup",
                            "What to install on this computer",
                            false,
                            div().flex().flex_col().gap(px(6.))
                                .child(ui::meta(format!("Config file: {}", status["config_file"].as_str().unwrap_or("Remotif data folder"))))
                                .child(ui::meta("Create a Google Cloud OAuth client of type Desktop app, then place its client_id, client_secret, redirect_uri and optional calendars in that JSON file. Redirect URI: http://127.0.0.1:47821/oauth2callback"))
                                .child(ui::meta("Scope: https://www.googleapis.com/auth/calendar.readonly"))
                                .child(ui::meta("No account is accessed until you press Connect. Remotif creates no credentials.")),
                        ))
                    })
                    .when(configured, |d| {
                        d.child(div().flex().flex_wrap().gap(px(8.))
                            .when(!connected, |d| d.child(components::action(
                                "google-calendar-connect",
                                if connecting { "Waiting for consent…" } else { "Connect Google Calendar" },
                                components::ButtonKind::Primary,
                                !connecting,
                                GoogleCalendarConnect,
                            )))
                            .child(components::action(
                                "google-calendar-sync",
                                "Send events to TV",
                                components::ButtonKind::Secondary,
                                connected && ready && !self.runtime.state().busy,
                                GoogleCalendarSync,
                            ))
                            .when(connected, |d| d.child(components::action(
                                "google-calendar-disconnect",
                                "Disconnect",
                                components::ButtonKind::Secondary,
                                true,
                                GoogleCalendarDisconnect,
                            )))
                            .child(components::action(
                                "google-calendar-refresh",
                                "Check status",
                                components::ButtonKind::Ghost,
                                true,
                                GoogleCalendarRefresh,
                            )))
                    })
                    .when(!configured, |d| d.child(div().flex().gap(px(8.))
                        .child(components::action(
                            "google-calendar-refresh-setup",
                            "Check status",
                            components::ButtonKind::Ghost,
                            true,
                            GoogleCalendarRefresh,
                        ))))
                    .when_some(self.calendar_message.clone(), |d, message| d.child(ui::meta(message)))
                    .when_some(status["last_error"].as_str().map(str::to_owned), |d, error| d.child(ui::meta(error).text_color(rgb(ERROR)))),
            )
            .into_any_element()
    }

    fn settings_panel(
        &self,
        state: &State,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tv = state.selected_device.and_then(|i| state.devices.get(i));
        let restore_enabled = state.snapshot_available && !state.busy;
        let tv_ready = tv.is_some_and(|tv| tv.state == "device");
        // An open manual-connect form always belongs to Connection.
        let section = if self.manual { 1 } else { self.settings_section.min(SETTINGS_SECTIONS.len() - 1) };
        let body: AnyElement = match section {
            0 => self.appearance_card(cx).into_any_element(),
            1 => {
                let manual_open = self.manual;
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .w_full()
                    .child(ui::section("Connection"))
                    .child(self.visual_permissions_panel(state))
                    .child(self.google_calendar_panel(state, cx))
                    .child(
                        ui::inner_group()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(ui::title(
                                tv.map(|d| self.private_text(&d.name))
                                    .unwrap_or_else(|| "No TV connected".into()),
                            ))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .text_color(rgb(pal().text_2))
                                            .when(manual_open, |d| d.child("TV address"))
                                            .when(!manual_open, |d| {
                                                d.when_some(tv, |d, tv| {
                                                    d.child(self.connection_address(&tv.id, 0, window))
                                                })
                                                .when(tv.is_none(), |d| {
                                                    if self.address.read(cx).content().is_empty() {
                                                        d.child("No address saved")
                                                    } else {
                                                        d.child(self.connection_address(
                                                            self.address.read(cx).content(),
                                                            1,
                                                            window,
                                                        ))
                                                    }
                                                })
                                            }),
                                    )
                                    .when(
                                        tv.is_some()
                                            || manual_open
                                            || !self.address.read(cx).content().is_empty(),
                                        |d| {
                                            d.child(
                                                components::ip_toggle(
                                                    "ip-toggle-settings",
                                                    &self.ip_privacy,
                                                )
                                                .when(manual_open, |d| {
                                                    d.track_focus(
                                                        &self.address.read(cx).focus_handle(cx),
                                                    )
                                                }),
                                            )
                                        },
                                    ),
                            ),
                    )
                    .when(!manual_open, |d| {
                        d.child(
                            div().flex().child(
                                button(
                                    "settings-connect",
                                    if tv_ready { "Change TV…" } else { "Connect or pair" },
                                )
                                .debug_selector(|| "settings-connect".into())
                                .on_click(trigger(ManualConnection)),
                            ),
                        )
                    })
                    .when(manual_open, |d| d.child(self.manual_panel(window, cx)))
                    .child(ui::disclosure(
                        "settings-advanced",
                        "Advanced",
                        "Technical hints and commands",
                        self.advanced,
                        div()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(px(8.))
                            .child(
                                button(
                                    "advanced-toggle",
                                    if self.advanced { "Hide technical hints" } else { "Show technical hints" },
                                )
                                .debug_selector(|| "advanced-toggle".into())
                                .on_click(trigger(AdvancedMode)),
                            )
                            .child(
                                button("advanced-connect", "Manual connection and pairing")
                                    .debug_selector(|| "advanced-connect".into())
                                    .on_click(trigger(ManualConnection)),
                            )
                            .child(
                                button("advanced-commands", "Commands")
                                    .debug_selector(|| "advanced-commands".into())
                                    .on_click(trigger(Commands)),
                            ),
                    ))
                    .into_any_element()
            }
            2 => {
                let bridge_running = self.phone_bridge.running();
                // The pair link is the one place a LAN address is intentionally shown:
                // the user asked to start the bridge and needs a copyable phone link.
                let bridge_link = self.phone_bridge.link().map(str::to_owned);
                let bridge_error = self.phone_bridge.error().map(str::to_owned);
                let bridge_token = self.phone_bridge.token().to_owned();
                let bridge_port = self.phone_bridge.port();
                let bridge_uptime = self.phone_bridge.uptime().map(|uptime| uptime.as_secs());
                let bridge_mismatch = self
                    .phone_bridge
                    .device()
                    .is_some_and(|id| tv.is_none_or(|tv| tv.id != id));
                div()
                    .debug_selector(|| "bridge-panel".into())
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .w_full()
                    .child(ui::section("Phone bridge"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(ui::badge(
                                if bridge_running { "Running" } else { "Stopped" },
                                if bridge_running { ui::Tone::Success } else { ui::Tone::Neutral },
                            ))
                            .child(muted(if bridge_running {
                                format!("LAN only · port {bridge_port}")
                            } else {
                                "Off until you start it".into()
                            })),
                    )
                    .child(muted(format!(
                        "Selected TV · {}",
                        tv.map(|tv| self.private_text(&tv.name)).unwrap_or_else(|| "None".into())
                    )))
                    .child(muted(if bridge_running {
                        "This TV is reachable from a phone on the same network. The bridge stops when Remotif closes."
                    } else {
                        "Start an explicit local bridge for the selected TV. Remotif never starts it by itself."
                    }))
                    .when(bridge_link.is_some() || bridge_running || bridge_uptime.is_some(), |d| {
                        d.child(
                            ui::inner_group()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .when_some(bridge_link, |d, link| {
                                    d.child(
                                        div()
                                            .id("bridge-pair-link-text")
                                            .debug_selector(|| "bridge-pair-link".into())
                                            .text_size(px(12.))
                                            .line_height(px(18.))
                                            .text_color(rgb(pal().text_1))
                                            .child(link),
                                    )
                                })
                                .when(bridge_running, |d| {
                                    d.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .child(muted("Token"))
                                            .child(
                                                div()
                                                    .debug_selector(|| "bridge-token".into())
                                                    .text_size(px(12.))
                                                    .line_height(px(18.))
                                                    .text_color(rgb(pal().text_1))
                                                    .child(bridge_token),
                                            ),
                                    )
                                })
                                .when_some(bridge_uptime, |d, uptime| {
                                    d.child(muted(format!(
                                        "Up {} · new token on every run",
                                        uptime_label(uptime)
                                    )))
                                }),
                        )
                    })
                    .when(bridge_mismatch, |d| {
                        d.child(Self::warning_line(
                            "Still running for the TV it started with. Stop it, then start again to switch TVs.",
                        ))
                    })
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.))
                            .when(bridge_running, |d| {
                                d.child(
                                    components::action(
                                        "bridge-stop",
                                        "Stop bridge",
                                        components::ButtonKind::Secondary,
                                        true,
                                        PhoneBridgeStop,
                                    )
                                    .debug_selector(|| "bridge-stop".into()),
                                )
                                .child(
                                    components::action(
                                        "bridge-copy",
                                        "Copy pair link",
                                        components::ButtonKind::Secondary,
                                        true,
                                        PhoneBridgeCopy,
                                    )
                                    .debug_selector(|| "bridge-copy".into()),
                                )
                            })
                            .when(!bridge_running, |d| {
                                d.child(
                                    components::action(
                                        "bridge-start",
                                        "Start phone bridge",
                                        components::ButtonKind::Primary,
                                        tv_ready && self.runtime.access == runtime::DeviceAccess::Full,
                                        PhoneBridgeStart,
                                    )
                                    .debug_selector(|| "bridge-start".into()),
                                )
                            }),
                    )
                    .when(!bridge_running && !tv_ready, |d| {
                        d.child(ui::notice(
                            ui::NoticeTone::Info,
                            "Connect your TV first; the bridge follows the TV selected here.",
                            None,
                        ))
                    })
                    .when_some(bridge_error, |d, error| d.child(Self::warning_line(error)))
                    .into_any_element()
            }
            3 => div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .w_full()
                .child(ui::section("Backups"))
                .child(muted(customize::backup_status(state)))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.))
                        .child(
                            components::control(
                                "settings-backups",
                                "Open Backups",
                                components::ButtonKind::Secondary,
                                true,
                            )
                            .debug_selector(|| "settings-backups".into())
                            .on_click(|_, w, cx| {
                                w.dispatch_action(Box::new(Navigate { page: studio::Page::Backups }), cx)
                            }),
                        )
                        .child(
                            components::control(
                                "settings-restore",
                                "Restore original home…",
                                components::ButtonKind::Secondary,
                                restore_enabled,
                            )
                            .debug_selector(|| "settings-restore".into())
                            .when(!restore_enabled, |d| d.opacity(0.4).cursor_default())
                            .on_click(move |_, w, cx| {
                                if restore_enabled {
                                    w.dispatch_action(Box::new(Restore), cx);
                                }
                            }),
                        ),
                )
                .into_any_element(),
            _ => div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .w_full()
                .child(ui::section("About"))
                .child(muted(format!(
                    "Remotif {} · {}",
                    env!("CARGO_PKG_VERSION"),
                    match std::env::consts::OS {
                        "linux" => "Linux",
                        "windows" => "Windows",
                        "macos" => "macOS",
                        other => other,
                    }
                )))
                .into_any_element(),
        };
        div()
            .debug_selector(|| "settings-layout".into())
            .flex()
            .items_start()
            .gap(px(24.))
            .child(self.settings_section_list(section, cx))
            .child(div().flex_1().min_w_0().max_w(px(640.)).child(body))
    }
    fn allow_waiting(&self) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(STACK))
            .child(
                div()
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("A quick OK on your TV."),
            )
            .child(muted("This lets your computer help clean up your TV."))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(STACK_TIGHT))
                    .child(
                        div()
                            .text_size(px(20.))
                            .line_height(px(28.))
                            .child("Allow USB debugging?"),
                    )
                    .child(muted("Always allow from this computer")),
            )
            .child(muted("Choose Allow or OK on your TV."))
            .child(div().text_color(rgb(pal().text_2)).child("Waiting for your TV…"))
            .child(
                self.primary_button("Check again", false)
                    .on_click(trigger(Detect)),
            )
    }
    fn preview_state(&mut self, name: &str) {
        self.mirror.stop();
        self.mirror_panel = false;
        self.set_settings(false);
        self.manual = false;
        self.customize = false;
        self.palette = false;
        self.design_system = false;
        let phase = match name {
            "nothing-found" | "still-looking" | "need-help" => Phase::Searching,
            "allow" => Phase::Found,
            "already-clean" | "restore-done" => Phase::Done,
            "restore-start" => Phase::Restoring,
            _ => Phase::Error,
        };
        self.preview.set_target(None, false);
        self.runtime.demo_stage(phase);
        self.poll_preview();
        self.previous_phase = phase;
        self.phase_started = Instant::now()
            - Duration::from_secs(match name {
                "still-looking" => 16,
                "need-help" => 46,
                _ => 0,
            });
        self.setup_started = name == "need-help";
        self.setup_step = 0;
        let mut state = self.runtime.shared.lock().unwrap();
        state.busy = false;
        state.interrupted_apply = false;
        state.interrupted_restore = false;
        match name {
            "nothing-found" | "still-looking" | "need-help" => {
                state.devices.clear();
                state.selected_device = None;
            }
            "allow" => {
                state.devices[0].state = "unauthorized".into();
            }
            "refused" => {
                state.detail = "Connection refused.".into();
            }
            "timeout" => {
                state.detail = "Connection timed out.".into();
            }
            "tv-asleep" => {
                state.detail = "Your TV stopped answering during the change.".into();
                state.snapshot_available = true;
                state.interrupted_apply = true;
            }
            "missing-tools" => {
                state.detail = "TV connection tools are missing.".into();
            }
            "missing-home-files" => {
                state.detail = "The bundled APK is missing.".into();
            }
            "already-clean" => {
                state.changed_count = 0;
                state.verified_home = true;
                state.status = "Already clean — your Home screen is now yours".into();
            }
            "restore-start" => {
                state.status = "Getting your old TV ready…".into();
                for step in &mut state.steps {
                    step.status = StepStatus::Pending;
                }
            }
            "restore-done" => {
                state.status = "Your TV is back how it was.".into();
                state.snapshot_available = false;
            }
            _ => {}
        }
        self.transition.reset(0.);
        self.transition.target = 1.;
    }
    fn manual_panel(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(STACK))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(ui::section("Connect your TV"))
                    .child(
                        button("manual-back", "Back")
                            .debug_selector(|| "manual-back".into())
                            .border_0()
                            .on_click(trigger(ManualConnection)),
                    ),
            )
            .child(ui::notice(
                ui::NoticeTone::Info,
                setup::guide(self.brand).pairing_note,
                None,
            ))
            .child(self.connection_fields(window, cx))
    }
    fn close_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = false;
        if self.manual && !self.confirming {
            self.set_settings(true);
        }
        // A review owns the dock and removes the composer; restoring focus to
        // that removed field would strand every later shortcut, so the window
        // root keeps the keyboard until the review is resolved.
        let target = if self.review_owns_dock() {
            self.focus.clone()
        } else {
            self.commands_return_focus
                .take()
                .unwrap_or_else(|| self.focus.clone())
        };
        target.focus(window, cx);
        cx.defer_in(window, |this, window, cx| {
            if this.manual && this.settings && !this.confirming {
                this.address.read(cx).focus_handle(cx).focus(window, cx);
            } else if this.confirming || this.cleanup.open || this.mirror_panel {
                this.sheet_focus.focus(window, cx);
            }
        });
    }

    /// Step 1 Address (always unmasked while typing), then step 2 Pairing only
    /// when the TV shows a code. IP masking applies to display elsewhere.
    fn connection_fields(&self, _window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pairing = self.manual_pairing;
        div()
            .flex()
            .flex_col()
            .gap(px(STACK))
            .child(ui::form_field(
                "Address",
                div()
                    .flex()
                    .gap(px(STACK_TIGHT))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .debug_selector(|| "tv-address".into())
                            .child(
                                div()
                                    .debug_selector(|| "editable:ip-toggle-address".into())
                                    .child(crate::kit_controls::text_field(&self.address, "192.168.1.20:5555")),
                            ),
                    )
                    .child(
                        button("connect", "Connect")
                            .px(px(SPACE[3]))
                            .on_click(trigger(ConnectAddress)),
                    ),
            ))
            .when(!pairing, |d| {
                d.child(
                    div().flex().child(
                        button("pairing-code-toggle", "My TV shows a pairing code")
                            .border_0()
                            .text_color(rgb(pal().text_2))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.manual_pairing = true;
                                cx.notify();
                            })),
                    ),
                )
            })
            .when(pairing, |d| {
                d.child(
                    ui::inner_group()
                        .flex()
                        .flex_col()
                        .gap(px(STACK))
                        .child(ui::form_field(
                            "Pairing address",
                            div()
                                .debug_selector(|| "editable:ip-toggle-pair-address".into())
                                .child(crate::kit_controls::text_field(&self.pair_address, "IP address and pairing port")),
                        ))
                        .child(ui::form_field(
                            "Pairing code",
                            div()
                                .flex()
                                .gap(px(STACK_TIGHT))
                                .child(div().flex_1().child(crate::kit_controls::text_field(&self.pair_code, "6-digit code")))
                                .child(button("pair", "Pair").on_click(trigger(PairTv))),
                        )),
                )
            })
    }
    fn choose(&self, state: &State, _cx: &mut Context<Self>) -> impl IntoElement {
        let tv = state.selected_device.and_then(|i| state.devices.get(i));
        let connected = tv.is_some_and(|d| d.state == "device");
        if connected && !state.demo && state.inventory_ready() {
            return div().flex().flex_col().gap(px(12.))
                .child(ui::heading(tv.map(|tv| self.private_text(&tv.name)).unwrap_or_default()))
                .child(ui::badge("Connected", ui::Tone::Success))
                .child(ui::body("Your TV is ready. Make it yours, remove distractions, or ask Motif to build something."))
                .child(components::action("home-open-motif", "Ask Motif", components::ButtonKind::Primary, true, AgentToggle))
                .child(components::action("home-styles", "Browse Home styles", components::ButtonKind::Secondary, true, Navigate {page: studio::Page::Presets}))
                .child(components::action("home-debloat", "Manage optional apps", components::ButtonKind::Secondary, !state.busy, Debloat))
                .child(ui::meta("Changes keep a backup so you can undo them."));
        }
        let pairing = tv.is_some_and(|d| d.state == "pairing");
        let count = selected_count(state);
        let enabled = !state.busy;
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(
                                tv.map(|d| self.private_text(&d.name))
                                    .unwrap_or_else(|| "Your TV".into()),
                            ),
                    )
                    .child(
                        div().flex().child(
                            div()
                                .px(px(8.))
                                .h(px(20.))
                                .rounded(px(6.))
                                .bg(crate::window_effects::surface(pal().surface_2))
                                .text_size(px(11.))
                                .line_height(px(20.))
                                .text_color(rgb(if connected { pal().success } else { pal().text_2 }))
                                .child(if state.busy {
                                    "Reading TV details"
                                } else if connected {
                                    "Connected"
                                } else {
                                    "Ready to connect"
                                }),
                        ),
                    ),
            )
            .when(state.devices.len() > 1, |d| {
                d.child(div().flex().flex_col().gap(px(8.)).children(
                    state.devices.iter().enumerate().map(|(i, t)| {
                        button(("device", i), self.private_text(&t.name))
                            .on_click(trigger(ChooseDevice { index: i }))
                    }),
                ))
            })
            .child(
                components::action(
                    "mirror-open",
                    "Live mirroring",
                    components::ButtonKind::Secondary,
                    connected && !state.busy,
                    MirrorOpen,
                )
                .debug_selector(|| "mirror-open".into()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(small_caps("What will change"))
                    .child(muted(format!(
                        "{count} {} selected for cleanup",
                        if count == 1 { "app" } else { "apps" }
                    )))
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(rgb(pal().text_2))
                            .child(if state.inventory_ready() {
                                "Review changes before applying them. Motif can also prepare supported Home designs for your confirmation."
                            } else {
                                "Review the TV details before making changes."
                            }),
                    ),
            )
            .child(
                self.primary_button(
                    if pairing {
                        "Enter pairing code"
                    } else if connected {
                        "Detect & Apply"
                    } else {
                        "Connect my TV"
                    },
                    !enabled,
                )
                .on_click(move |_, w, cx| {
                    if enabled {
                        w.dispatch_action(Box::new(MainAction), cx);
                    }
                }),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        button("customize", "Customize")
                            .flex_1()
                            .on_click(trigger(Customize)),
                    )
                    .child(
                        components::action(
                            "open-debloat",
                            "Debloat with undo",
                            components::ButtonKind::Secondary,
                            !state.busy,
                            Debloat,
                        )
                        .flex_1()
                        .debug_selector(|| "open-debloat".into()),
                    ),
            )
            .child(
                components::action(
                    "open-styles",
                    "Home styles",
                    components::ButtonKind::Secondary,
                    enabled,
                    OpenStyles,
                )
                .debug_selector(|| "open-styles".into()),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(pal().text_3))
                    .child("Your original home and settings are saved before anything changes."),
            )
    }
    fn design_tokens(&self, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(STACK))
            .child(
                div()
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Design system"),
            )
            .child(muted("Remotif · native Bezel · development only"))
            .child(
                div().flex().gap(px(STACK_TIGHT)).children(
                    [
                        pal().surface_0, pal().surface_1, pal().surface_2, pal().surface_3, ACCENT, ACCENT_END,
                    ]
                    .map(|c| {
                        div()
                            .flex_1()
                            .h(px(SPACE[7]))
                            .rounded_md()
                            .bg(rgb(c))
                            .border(px(hairline()))
                            .border_color(rgb(pal().border))
                    }),
                ),
            )
            .child(display_heading("Outfit", 40.))
            .child(muted("Type · 11 / 12 / 13 / 15 / 20 · tabular numbers"))
            .child(muted("Space · 4 / 8 / 12 / 16 / 24 / 32 / 48 / 64"))
            .child(muted(
                "Radius · inputs 6 · buttons 8 · cards 10 · panels 12",
            ))
            .child(muted("Motion · 140 ms ease-out · no overshoot"))
            .child(
                self.primary_button("Looks good", false)
                    .on_click(trigger(DesignSystem)),
            )
    }
    fn progress(&self, state: &State) -> impl IntoElement {
        div()
            .debug_selector(|| "operation-progress".into())
            .flex()
            .flex_col()
            .gap(px(STACK))
            .child(
                div()
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if state.phase == Phase::Restoring {
                        "Restoring original home…"
                    } else {
                        "Cleaning up your TV…"
                    }),
            )
            .child(self.private_muted(
                "ip-toggle-progress",
                if self.advanced {
                    state.status.clone()
                } else {
                    plain_progress(&state.status)
                },
            ))
            .child(
                div().flex().flex_col().gap(px(STACK_TIGHT)).children(
                    state
                        .steps
                        .iter()
                        .enumerate()
                        .skip(state.steps.len().saturating_sub(6))
                        .map(|(i, step)| {
                            let (label, color) = match step.status {
                                StepStatus::Done => ("Complete", pal().success),
                                StepStatus::Running => ("Running", pal().text_2),
                                StepStatus::Error => ("Error", pal().danger),
                                StepStatus::Pending => ("Waiting", pal().text_3),
                            };
                            div()
                                .flex()
                                .items_center()
                                .gap(px(SPACE[3]))
                                .child(
                                    div()
                                        .w(px(56.))
                                        .text_size(px(11.))
                                        .line_height(px(16.))
                                        .text_color(rgb(color))
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .line_height(px(20.))
                                        .text_color(rgb(if step.status == StepStatus::Pending {
                                            pal().text_3
                                        } else {
                                            pal().text_1
                                        }))
                                        .child(self.private_label(
                                            [
                                                "ip-toggle-step-0",
                                                "ip-toggle-step-1",
                                                "ip-toggle-step-2",
                                                "ip-toggle-step-3",
                                                "ip-toggle-step-4",
                                                "ip-toggle-step-5",
                                            ][i % 6],
                                            if self.advanced {
                                                step.label.clone()
                                            } else {
                                                plain_progress(&step.label)
                                            },
                                        )),
                                )
                                .with_animation(
                                    ("step", i * 4 + step.status as usize),
                                    spring_animation(),
                                    |d, t| {
                                        d.relative()
                                            .left(px(10. * (1. - t)))
                                            .opacity(t.clamp(0., 1.))
                                    },
                                )
                        }),
                ),
            )
            .child(self.primary_button(
                if state.phase == Phase::Restoring {
                    "Putting your TV back…"
                } else {
                    "Your TV is getting a fresh start…"
                },
                true,
            ))
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(pal().text_3))
                    .child("Keep your TV on. We’ll check everything before calling it done."),
            )
    }
    fn done(&self, state: &State, _cx: &mut Context<Self>) -> impl IntoElement {
        let restored = !state.snapshot_available;
        let completion = if restored {
            "Your original setup is restored. You can choose another scene."
        } else {
            "Your changes are saved. You can undo them at any time."
        };
        div()
            .debug_selector(|| "operation-result".into())
            .flex()
            .flex_col()
            .gap(px(STACK))
            .child(
                div()
                    .size(px(SPACE[6] + SPACE[2]))
                    .rounded(px(8.))
                    .bg(crate::window_effects::surface(pal().surface_2))
                    .text_color(rgb(pal().success))
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(chrome::line_icon(chrome::SHIELD_ICON)),
            )
            .child(
                div()
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if restored {
                        "Original home restored"
                    } else {
                        "Changes complete"
                    }),
            )
            .child(self.private_muted(
                "ip-toggle-done",
                if self.advanced || state.demo {
                    state.status.clone()
                } else if restored {
                    "Your old apps and Home screen are back.".into()
                } else {
                    "Your chosen changes are ready.".into()
                },
            ))
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(rgb(pal().success))
                    .font_family(theme::ui_font())
                    .child(if restored {
                        "Original settings restored.".into()
                    } else if state.changed_count == 0 {
                        if state.verified_home {
                            "Already clean — your Home screen is now yours".into()
                        } else {
                            "Already clean — your chosen settings are ready".into()
                        }
                    } else {
                        format!(
                            "{} unwanted apps off · {} seconds · undo any time",
                            state.changed_count, state.elapsed_seconds
                        )
                    }),
            )
            .child(
                muted(completion).debug_selector(move || format!("done-completion:{completion}")),
            )
            .when(!restored, |d| {
                d.child(
                    self.primary_button("Done", false)
                        .on_click(trigger(MainAction)),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(STACK_TIGHT))
                        .child(
                            button("copy-image", "Copy for X")
                                .flex_1()
                                .border_0()
                                .on_click(trigger(CopyForX)),
                        )
                        .child(
                            button("save-video", "Save video · 9:16")
                                .flex_1()
                                .border_0()
                                .when(state.busy, |d| d.opacity(0.5))
                                .on_click(trigger(SaveVideo)),
                        ),
                )
            })
            .when(restored, |d| {
                d.child(
                    self.primary_button("Find my TV again", false)
                        .on_click(trigger(Detect)),
                )
            })
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(rgb(pal().text_3))
                    .child(self.private_label(
                        "ip-toggle-detail",
                        if self.advanced {
                            state.detail.clone()
                        } else if restored {
                            "Restore complete. No active changes remain.".into()
                        } else {
                            "You can undo these changes at any time.".into()
                        },
                    )),
            )
    }
    fn error(&self, state: &State, _cx: &mut Context<Self>) -> impl IntoElement {
        let detail = state.detail.to_lowercase();
        let issue = if detail.contains("refused") {
            setup::ConnectionIssue::Refused
        } else if detail.contains("allow") || detail.contains("unauthorized") {
            setup::ConnectionIssue::Unauthorized
        } else if detail.contains("timed out") {
            setup::ConnectionIssue::Timeout
        } else {
            setup::ConnectionIssue::Other
        };
        let technical_hint = setup::connection_hint(self.brand, issue);
        let missing = detail.contains("missing") || detail.contains("apk");
        let interrupted = state.interrupted_apply || state.interrupted_restore;
        let (title, copy, label, action): (&str, &str, &str, Box<dyn Action>) = if missing {
            (
                "A file is missing.",
                "Reinstall Remotif, then try again.",
                "Try again",
                Box::new(Detect),
            )
        } else if interrupted && state.snapshot_available {
            (
                "Your TV stopped answering.",
                "Wake your TV so we can put it back.",
                "Restore original home",
                Box::new(Restore),
            )
        } else if detail.contains("refused") {
            (
                "Your TV is not ready yet.",
                "Open Developer options on the TV and check that network debugging is on.",
                "Show setup steps",
                Box::new(SetupNext),
            )
        } else if detail.contains("timed out") || detail.contains("too long") {
            (
                "Your TV did not answer.",
                "Check it is awake and on the same Wi-Fi.",
                "Look for my TV",
                Box::new(Detect),
            )
        } else if detail.contains("allow") || detail.contains("unauthorized") {
            return self.allow_waiting().into_any_element();
        } else {
            (
                "Let’s reconnect your TV.",
                "Keep your TV awake, then try again.",
                "Try again",
                Box::new(Detect),
            )
        };
        div()
            .debug_selector(|| "operation-error".into())
            .flex()
            .flex_col()
            .gap(px(STACK))
            .child(
                div()
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(muted(copy))
            .when(self.advanced, |d| d.child(muted(technical_hint)))
            .child(
                self.primary_button(label, false)
                    .on_click(move |_, window, cx| {
                        window.dispatch_action(action.boxed_clone(), cx)
                    }),
            )
            .into_any_element()
    }
    fn command_palette(&self, _window: &Window, _cx: &mut Context<Self>) -> AnyElement {
        div()
            .debug_selector(|| "commands-pane".into())
            .w_full()
            .flex()
            .flex_col()
            .gap(px(STACK))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .line_height(px(24.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(pal().text_1))
                                    .child("Commands"),
                            )
                            .child(muted("Jump to a page or run an action.")),
                    )
                    .child(
                        div()
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(6.))
                            .bg(crate::window_effects::surface(pal().surface_2))
                            .text_size(px(11.))
                            .text_color(rgb(pal().text_2))
                            .child("ESC"),
                    ),
            )
            .child(self.command.clone())
            .child(muted("Enter to run · Esc to go back"))
            .into_any_element()
    }
}
impl Render for TvApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_cleanup_target(cx);
        theme::begin_render(cx, window.scale_factor());
        crate::kit_controls::sync_theme(cx);
        #[cfg(feature = "headless")]
        if let Ok(path) = std::env::var("REMOTIF_INPUT_TRACE") {
            let _ = std::fs::write(
                path,
                format!(
                    "app_keyboard={} framework_keyboard={} settings_focus={} root_focus={} active={} settings_open={}\n",
                    keyboard_mode(),
                    window.last_input_was_keyboard(),
                    self.settings_focus.is_focused(window),
                    self.focus.is_focused(window),
                    window.is_window_active(),
                    self.settings
                ),
            );
        }

        let mut state = self.runtime.state();
        let viewport = chrome::content_viewport(window);
        #[cfg(feature = "headless")]
        let viewport = dev_capture::logical_viewport().unwrap_or(viewport);
        self.grid = grid(f32::from(viewport.width), f32::from(viewport.height));
        // Record a captured run's completed result before inspection can set busy.
        self.settle_run(&state);
        if !state.demo && state.idle_connected() && !state.inventory_ready() {
            self.runtime.inspect_selected();
            state = self.runtime.state();
        }
        // A closed sheet can keep its focus handle after the element unmounts.
        // Keystrokes then miss this window, so return focus to the shell.
        cx.defer_in(window, |this, window, cx| {
            let sheet_open = this.settings
                || this.confirming
                || this.cleanup.open
                || this.mirror_panel
                || this.debloat_open;
            if !sheet_open && this.sheet_focus.is_focused(window) {
                this.focus.focus(window, cx);
            }
        });
        // Live is a page and owns its reconnection state. Only explicit close,
        // Stop, Apply and Restore leave it; a transient connection error must
        // not silently send the person back to Overview.
        self.ip_privacy.select(
            state
                .selected_device
                .and_then(|i| state.devices.get(i))
                .map(|tv| tv.id.as_str()),
        );
        if state.phase != self.previous_phase {
            self.previous_phase = state.phase;
            self.phase_started = Instant::now();
            self.transition.reset(0.);
            self.transition.target = 1.;
            if state.phase == Phase::Done && state.verified_home && !state.demo {
                self.home_highlight = Some(Instant::now());
                self.after_memory = self.live_image.clone();
            }
        }
        let reduced = cx.reduce_motion();
        self.transition.sample_fast(reduced, 1.5);
        self.ensure_choice_focus(&state, cx);
        self.ensure_debloat_focus(&state, window, cx);
        if let Some(index) = self
            .nav_focus
            .iter()
            .position(|focus| focus.is_focused(window))
        {
            self.nav_scroll.scroll_to_item(index);
        }
        if self.customize
            && let Some(index) = self
                .row_focus
                .iter()
                .position(|focus| focus.is_focused(window))
        {
            if self.last_choice_focus != Some(index) {
                self.custom_scroll.scroll_to_item(index);
                self.last_choice_focus = Some(index);
            }
            self.hovered_choice = self
                .selected_category
                .and_then(|i| state.categories.get(i))
                .map(|cat| cat.id.clone())
                .or_else(|| {
                    self.custom_category_indices(&state)
                        .get(index)
                        .and_then(|i| state.categories.get(*i))
                        .map(|cat| cat.id.clone())
                });
        }
        self.preview_fade.sample_fast(reduced, 3.);
        if !self.dragging {
            self.slider = self.comparison.sample(reduced);
        }
        // The remote panel lives on the shell only: a modal closes it rather
        // than letting it float over a sheet.
        if self.remote_popover.open && !self.remote_popover_allowed(&state) {
            self.remote_popover.close();
        }
        self.remote_popover.follow(self.remote_popover.open, reduced);
        if self.transition.active()
            || self.comparison.active()
            || self.preview_fade.active()
            || self.sidebar_motion.active()
            || self.inspector_motion.active()
            || self.agent_motion.active()
            || self.remote_popover.active()
            || matches!(state.phase, Phase::Searching | Phase::Setup)
        {
            motion::Painter::of(cx).lease(120., motion::FADE_IN.total(), cx);
            window.request_animation_frame();
        }
        // A press is in flight: repaint slowly so the engine's note lands here
        // without driving the window at display rate.
        if self.remote_popover.open && self.remote_popover.waiting() {
            motion::Painter::of(cx).lease(10., Duration::from_millis(300), cx);
        }
        let content = focus_traversal(div().key_context("Remotif"))
            .id("studio")
            .map(|d| self.designer_actions(d, cx))
            .size_full()
            .child(self.shell_resize_events(cx))
            .map(|d| {
                #[cfg(feature = "headless")]
                if let Some(v) = dev_capture::logical_viewport() {
                    return d.w(v.width).h(v.height).flex_shrink_0();
                }
                d
            })
            .relative()
            .flex()
            .flex_col()
            .bg(crate::window_effects::surface(pal().surface_0))
            .text_color(rgb(pal().text_1))
            .font_family(theme::ui_font())
            .font_weight(FontWeight(BODY_WEIGHT))
            .text_size(px(13.))
            .line_height(px(20.))
            .map(|mut d| {
                d.text_style().font_features =
                    Some(FontFeatures(Arc::new(vec![("tnum".into(), 1)])));
                d
            })
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|_, _: &KeyDownEvent, _, cx| {
                input_mode(true);
                cx.notify();
            }))
            .capture_any_mouse_down(cx.listener(|_, _: &MouseDownEvent, _, cx| {
                input_mode(false);
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), cx.listener(|this, _, window, cx| { this.history_step(true, window, cx); }))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward), cx.listener(|this, _, window, cx| { this.history_step(false, window, cx); }))
            // Live view is a page now (no sheet), so its actions keep the mounted
            // root focus; an unmounted sheet focus would leave the keyboard dead.
            .on_action(cx.listener(|this, _: &MirrorOpen, window, cx| {
                this.set_settings(false); this.customize = false; this.manual = false; this.confirming = false;
                this.palette = false; this.design_system = false;
                this.go(studio::Page::Mirror, window, cx); this.focus.focus(window, cx); cx.notify();
            }))
            .on_action(cx.listener(|this, _: &MirrorRequest, window, cx| {
                this.set_settings(false); this.focus.focus(window, cx);
                let state = this.runtime.state();
                if this.mirror_panel && !state.demo && !state.busy && state.inventory_ready() && this.runtime.access == runtime::DeviceAccess::Full
                    && let Some(tv) = state.selected_device.and_then(|i| state.devices.get(i)) { this.mirror.request(tv.id.clone()); }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &MirrorConfirm, window, cx| {
                this.set_settings(false); this.focus.focus(window, cx);
                let state = this.runtime.state();
                if this.mirror_panel && !state.demo && !state.busy && state.inventory_ready() && this.runtime.access == runtime::DeviceAccess::Full
                    && let Some(tv) = state.selected_device.and_then(|i| state.devices.get(i)) { this.mirror.confirm(&tv.id); }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &MirrorStop, window, cx| { this.set_settings(false); this.mirror.stop(); this.focus.focus(window, cx); cx.notify(); }))
            .on_action(cx.listener(|this, action: &MirrorPadKey, window, cx| this.mirror_keyboard_press(action, window, cx)))
            .on_action(cx.listener(|this, _: &MirrorClose, window, cx| {
                this.set_settings(false); this.dismiss_mirror(window, cx); this.focus.focus(window, cx); cx.notify();
            }))
            .map(|root| self.presets_actions(root, cx))
            .on_action(cx.listener(|this, _: &AgentOpen, window, cx| {
                this.set_agent_docked(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AgentToggle, window, cx| {
                this.set_agent_docked(!this.agent_docked, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AgentToggleExternal, _, cx| {
                this.agent.external_open = !this.agent.external_open;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &AgentHome, window, cx| {
                if this.agent_docked { this.set_agent_docked(false, window, cx); }
                else { this.go(studio::Page::Home, window, cx); }
            }))
            .on_action(cx.listener(|this, _: &AgentGuided, _, cx| {
                this.agent.freeform = false;
                this.agent.copied = false;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &AgentFreeform, _, cx| {
                this.agent.freeform = true;
                this.agent.copied = false;
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &AgentConfirm, window, cx| {
                if this.agent.open { this.agent_bridge.confirm(&this.runtime, &action.plan_id); }
                this.focus.focus(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &AgentReset, window, cx| {
                this.agent_bridge.cancel();
                this.agent_bridge.message.clear();
                this.focus.focus(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &AgentCancel, window, cx| {
                this.agent_bridge.cancel();
                this.agent_bridge.message = "Cancelled. Ask your agent for a fresh preview.".into();
                this.focus.focus(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &AgentRetryResult, window, cx| {
                this.agent_bridge.retry_publication();
                this.focus.focus(window,cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &AgentCheckRecovery, window, cx| {
                this.agent_bridge.recheck_recovery();
                this.focus.focus(window,cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &AgentUndo, window, cx| {
                if this.agent.open {this.agent_bridge.confirm_undo(&this.runtime, &action.snapshot_id);}
                this.focus.focus(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &AgentCopy, _, cx| {
                // Native clipboard text only; this does not create an agent session.
                cx.write_to_clipboard(ClipboardItem::new_string(agent_page::prompt(this.agent.freeform).into()));
                this.agent.copied = true;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &AgentSetupCopy, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(agent_page::configuration()));
                this.agent.setup_copied = true;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ComposerRefresh, _, cx| {
                this.agent.start_discovery();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ComposerStop, _, cx| {if this.designs_motif_active() { this.designs_stop_draft(cx); } else { this.agent.stop_prompt();this.agent_bridge.cancel(); } cx.notify();}))
            .on_action(cx.listener(|this, _: &ComposerNew, _, cx| {if this.agent.new_thread() {this.agent_bridge.cancel();this.composer_follow.follow();}cx.notify();}))
            .on_action(cx.listener(|this, _: &ComposerToggleThreads, _, cx| {this.agent.thread_picker_open=!this.agent.thread_picker_open;cx.notify();}))
            .on_action(cx.listener(|this, action: &ComposerChooseThread, _, cx| {if this.agent.choose_thread(&action.id) {this.agent_bridge.cancel();this.composer_follow.follow();}cx.notify();}))
            .on_action(cx.listener(|this, _: &ComposerSettleThread, _, cx| {if this.agent.set_thread_settled(true) {this.agent_bridge.cancel();}cx.notify();}))
            .on_action(cx.listener(|this, _: &ComposerReopenThread, _, cx| {if this.agent.set_thread_settled(false) {this.agent_bridge.cancel();}cx.notify();}))
            .on_action(cx.listener(|this, _: &ComposerOpenModels, window, cx| {
                if this.agent.composer_busy || this.agent.discovery_busy {
                    return;
                }
                if this.agent.thread_state()["settled"] == true {
                    this.notice("Reopen this settled thread in Motif before changing its model.".into(), cx);
                    return;
                }
                if this.agent_docked {
                    this.agent.picker_open = true;
                    cx.notify();
                } else {
                    this.set_agent_docked(true, window, cx);
                    // Open after the dock's deferred input focus so it cannot
                    // immediately take focus back from the model picker.
                    cx.defer_in(window, |this, _, cx| {
                        if this.agent_docked && this.agent.thread_state()["settled"] != true {
                            this.agent.picker_open = true;
                            cx.notify();
                        }
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &ComposerToggleModels, _, cx| {this.agent.picker_open=!this.agent.picker_open;cx.notify();}))
            .on_action(cx.listener(|this, action: &ComposerSelectModel, _, cx| {let previous=this.agent.selected_model;match this.agent.select_model(action.index){Err(e)=>this.notice(e,cx),Ok(())=>if previous!=this.agent.selected_model {this.agent_bridge.cancel();}}cx.notify();}))
            .on_action(cx.listener(|this, action: &ComposerFilterModels, _, cx| {this.agent.model_query=action.query.clone();cx.notify();}))
            .on_action(cx.listener(|this, _: &HomeConfirm, _, cx| {if this.agent_bridge.home_pending.is_some() {this.agent_bridge.confirm_home(&this.runtime);}cx.notify();}))
            .on_action(cx.listener(|this, _: &HomeCancel, _, cx| {this.agent_bridge.cancel();cx.notify();}))
            .on_action(cx.listener(|this, _: &VisualPermissionPrepare, _, cx| {this.visual_edit_control.prepare(&this.runtime);cx.notify();}))
            .on_action(cx.listener(|this, _: &VisualPermissionEnable, _, cx| {this.visual_edit_control.allow(&this.runtime);cx.notify();}))
            .on_action(cx.listener(|this, _: &VisualPermissionDisable, _, cx| {this.visual_edit_control.revoke(&this.runtime);cx.notify();}))
            .on_action(cx.listener(|this, _: &VisualPermissionCancel, _, cx| {this.visual_edit_control.cancel();cx.notify();}))
            .on_action(cx.listener(|this, _: &GoogleCalendarConnect, _, cx| {
                match calendar_google::start_connect() {
                    Ok(url) => {
                        cx.open_url(&url);
                        this.calendar_message = Some("Waiting for Google consent in your browser. Return here and check status when it finishes.".into());
                    }
                    Err(error) => this.calendar_message = Some(error),
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &GoogleCalendarDisconnect, _, cx| {
                this.calendar_message = Some(match calendar_google::disconnect() {
                    Ok(()) => "Google Calendar was disconnected on this computer. The TV keeps its last snapshot until it refreshes; no new events are read.".into(),
                    Err(error) => error,
                });
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &GoogleCalendarSync, _, cx| {
                let device = {
                    let state = this.runtime.state();
                    state.selected_device
                        .and_then(|index| state.devices.get(index))
                        .filter(|tv| tv.state == "device")
                        .map(|tv| tv.id.clone())
                };
                let Some(device) = device else {
                    this.calendar_message = Some("Select a connected TV before sending calendar events.".into());
                    cx.notify();
                    return;
                };
                let runtime = this.runtime.clone();
                this.calendar_message = Some("Sending the read-only calendar snapshot to the selected TV…".into());
                std::thread::spawn(move || {
                    let _ = calendar_google::sync(&device, &runtime);
                });
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &GoogleCalendarRefresh, _, cx| {this.calendar_message=None;cx.notify();}))
            .on_action(cx.listener(|this, _: &SoundPreviewConfirm, _, cx| {this.agent_bridge.confirm_sound(&this.runtime);cx.notify();}))
            .on_action(cx.listener(|this, _: &SoundPreviewCancel, _, cx| {this.agent_bridge.cancel_sound();cx.notify();}))
            .on_action(cx.listener(|this, _: &DesignConfirm, _, cx| {if this.agent_bridge.design_pending.is_some() {this.agent_bridge.confirm_design(&this.runtime);}cx.notify();}))
            .on_action(cx.listener(|this, _: &DesignCancel, _, cx| {this.agent_bridge.cancel();cx.notify();}))
            .on_action(cx.listener(|this, _: &RefreshDesignReview, _, cx| {this.agent_bridge.refresh_expired_design(&this.runtime);cx.notify();}))
            .on_action(cx.listener(|this, _: &DismissExpiredDesignReview, _, cx| {this.agent_bridge.expired_design=None;cx.notify();}))
            .on_action(cx.listener(|this, _: &DismissExpiredOptionsReview, _, cx| {this.agent_bridge.dismiss_expired_options();cx.notify();}))
            .on_action(cx.listener(|this, _: &OpenNativeReview, window, cx| {this.present_pending_review(window,cx);cx.notify();}))
            .on_action(cx.listener(|this, _: &OptionsConfirm, _, cx| {if this.agent_bridge.options_pending.is_some() {this.agent_bridge.confirm_options(&this.runtime);}cx.notify();}))
            .on_action(cx.listener(|this, _: &SavedConfirm, _, cx| {if this.agent_bridge.saved_pending.is_some() {this.agent_bridge.confirm_saved(&this.runtime);}cx.notify();}))
            .on_action(cx.listener(|this, _: &AgentReviewCleanupUndo, window, cx| {
                this.set_agent_docked(true,window,cx);
                this.agent_bridge.request_cleanup_undo(&this.runtime);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &HomeReviewUndo, window, cx| {
                this.set_agent_docked(true,window,cx);
                this.agent_bridge.request_home_undo(&this.runtime);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ComposerToggleRun, _, cx| {this.agent.run.toggle();cx.notify();}))
            .on_action(cx.listener(|this, _: &ComposerOpenRun, _, cx| {this.composer_follow.follow(); if !this.agent.run.expanded {this.agent.run.toggle();}cx.notify();}))
            .on_action(cx.listener(|this, _: &ComposerLatest, _, cx| {this.composer_follow.follow();cx.notify();}))
            .on_action(cx.listener(|this, action: &ComposerApproval, _, cx| {this.agent.respond_approval(&action.approval_id, action.allow);cx.notify();}))
            .on_action(cx.listener(|this, _: &ComposerRun, _, cx| {
                let prompt = this.composer_input.read(cx).content().trim().to_string();
                this.composer_follow.follow();
                if this.designs_motif_active() {
                    this.designs_draft_prompt(&prompt, cx);
                    return;
                }
                match this.agent.start_prompt(&prompt) {
                    Err(error) => this.notice(error, cx),
                    Ok(()) => this.composer_input.update(cx, |field,cx|field.set_content("",cx)),
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Detect, window, cx| {
                if this.blocked_in_preview(cx) {
                    return;
                }
                let s = this.runtime.state();
                this.dismiss_mirror(window, cx);
                this.manual = false;
                this.set_settings(false);
                this.debloat_open = false;
                if s.phase == Phase::Done && !s.busy {
                    this.runtime.set_demo(s.demo);
                }
                this.runtime.scan();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Apply, window, cx| {
                let state = this.runtime.state();
                if this.can_queue_cleanup(&state) && (state.demo || state.inventory_ready()) {
                    this.dismiss_mirror(window, cx);
                    this.confirming = true;
                    this.studio.cleanup_queued = true;
                    this.review_identity = Some(this.runtime.review_identity());
                    this.set_settings(false);
                    this.sheet_focus.focus(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ReviewChanges, window, cx| {
                if !this.confirming && (!this.can_queue_cleanup(&this.runtime.state()) || this.studio.run.is_some()) { return; }
                this.dismiss_mirror(window, cx);
                this.confirming = !this.confirming;
                if this.confirming && this.can_queue_cleanup(&this.runtime.state()) {
                    this.studio.cleanup_queued = true;
                    this.review_identity = Some(this.runtime.review_identity());
                    this.set_settings(false);
                    this.sheet_focus.focus(window, cx);
                } else if this.manual {
                    this.set_settings(true);
                    this.address
                        .update(cx, |address, cx| address.focus_handle(cx).focus(window, cx));
                } else {
                    this.focus.focus(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ConfirmApply, window, cx| {
                let state = this.runtime.state();
                let items = this.queue(&state);
                let real = items.iter().any(|item| item.real);
                // The TV path keeps its original guard: bound to the current
                // TV's inspected inventory, never while another task runs.
                let ready = !state.busy && (state.demo || state.inventory_ready());
                if this.confirming && this.studio.run.is_none() && !items.is_empty() && (!real || ready) {
                    if real && this.review_identity.as_deref() != Some(this.runtime.review_identity().as_str()) {
                        this.confirming = false;
                        this.review_identity = None;
                        this.focus.focus(window, cx);
                        this.notice("Your TV or choices changed. Review the current plan again.".into(), cx);
                        return;
                    }
                    this.confirming = false;
                    this.customize = false;
                    this.debloat_open = false;
                    this.manual = false;
                    // Capture the exact prior pointer before Runtime can save a new backup.
                    let prior = this.runtime.saved_backup();
                    if real {
                        let accepted = this.review_identity.take().is_some_and(|identity| this.runtime.apply_reviewed(&identity));
                        if !accepted {
                            this.notice("The TV action was not started. Review the current plan before trying again.".into(), cx);
                            this.focus.focus(window, cx);
                            return;
                        }
                        this.studio.page = studio::Page::Home;
                        this.before_memory = this.live_image.clone();
                    }
                    this.start_run(items, &state);
                    if let Some(run) = this.studio.run.as_mut() { run.prior = prior; }
                    this.focus.focus(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Restore, window, cx| {
                if this.blocked_in_preview(cx) {
                    return;
                }
                let s = this.runtime.state();
                if s.snapshot_available && !s.busy {
                    this.set_settings(false);
                    this.customize = false;
                    this.debloat_open = false;
                    this.confirming = false;
                    this.palette = false;
                    this.manual = false;
                    this.studio.run = None;
                    this.studio.sheet_hidden = false;
                    this.studio.undo = None;
                    this.backups = shell::BackupFacts::default();
                    this.focus.focus(window, cx);
                    this.dismiss_mirror(window, cx);
                    this.mirror.stop();
                    // Progress and the result live on Overview; go there so they are seen.
                    this.go(studio::Page::Home, window, cx);
                    this.studio.inspector_hidden = false;
                    this.shell_layout.right_content = crate::shell_layout::RightContent::Inspector;
                    this.agent_docked = false;
                    this.runtime.restore();
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &MainAction, window, cx| {
                let s = this.runtime.state();
                if s.phase == Phase::Done {
                    this.acknowledged = true;
                    this.notice(if s.snapshot_available {
                        "All done. Your TV is ready — undo anytime."
                    } else {
                        "Your original setup is restored. You can choose another scene."
                    }.into(), cx);
                } else {
                    this.dismiss_mirror(window, cx);
                    this.primary();
                    if this.confirming {
                        this.sheet_focus.focus(window, cx);
                    }
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Customize, window, cx| {
                this.dismiss_mirror(window, cx);
                this.set_settings(false);
                this.customize = !this.customize;
                if this.customize {
                    // The app browser lives in the Inspector tab; show what was asked for.
                    this.shell_layout.right_content = crate::shell_layout::RightContent::Inspector;
                    this.studio.inspector_hidden = false;
                }
                this.studio.page = studio::Page::Home;
                this.focus.focus(window, cx);
                this.confirming = false;
                this.selected_category = None;
                this.app_categories = false;
                this.reset_custom_scroll();
                this.item_page = 0;
                this.transition.reset(0.);
                this.transition.target = 1.;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Debloat, window, cx| {
                let page = if this.debloat_open { studio::Page::Home } else { studio::Page::Cleanup };
                this.go(page, window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DebloatRefresh, _, cx| { this.runtime.debloat_refresh(); cx.notify(); }))
            .on_action(cx.listener(|this, a: &DebloatToggle, _, cx| { this.runtime.debloat_toggle(&a.id); cx.notify(); }))
            .on_action(cx.listener(|this, _: &DebloatApplyNow, _, cx| {
                this.runtime.debloat_preview();
                this.runtime.debloat_confirmation();
                this.runtime.debloat_execute(false);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DebloatPreview, _, cx| { this.runtime.debloat_preview(); cx.notify(); }))
            .on_action(cx.listener(|this, _: &DebloatReview, _, cx| { this.runtime.debloat_confirmation(); cx.notify(); }))
            .on_action(cx.listener(|this, _: &DebloatConfirm, window, cx| { if this.debloat_open { this.runtime.debloat_execute(false); } this.focus.focus(window,cx); cx.notify(); }))
            .on_action(cx.listener(|this, _: &DebloatUndo, window, cx| { if this.debloat_open { this.runtime.debloat_execute(true); } this.focus.focus(window,cx); cx.notify(); }))
            .on_action(cx.listener(|this, _: &DebloatBack, _, cx| { this.runtime.debloat_back(); cx.notify(); }))
            .on_action(cx.listener(|this, _: &BrowseApps, window, cx| {
                this.debloat_open = false;
                this.app_categories = true;
                this.selected_category = None;
                this.reset_custom_scroll();
                this.row_focus[0].focus(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CustomizeBack, window, cx| {
                this.customize_back(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ManualConnection, window, cx| {
                if this.manual {
                    this.manual = false;
                    let return_settings = std::mem::take(&mut this.manual_return_settings);
                    this.set_settings(return_settings);
                    this.manual_return_focus
                        .take()
                        .unwrap_or_else(|| this.sheet_focus.clone())
                        .focus(window, cx);
                } else {
                    this.dismiss_mirror(window, cx);
                    this.manual_return_settings = this.settings;
                    this.manual_return_focus = if this.settings {
                        Some(this.sheet_focus.clone())
                    } else {
                        window.focused(cx)
                    };
                    if !this.settings {
                        this.settings_return_focus = window.focused(cx);
                    }
                    this.set_settings(true);
                    this.manual = true;
                    this.inspector_scroll.set_offset(point(px(0.), px(0.)));
                    // The connection form sits below Visual edits and Calendar.
                    // Bring that form into the pane instead of leaving the address
                    // below the fold.
                    this.settings_scroll.scroll_to_bottom();
                    cx.defer_in(window, |this, window, cx| {
                        this.address.update(cx, |address, cx| address.focus_handle(cx).focus(window, cx));
                    });
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Commands, window, cx| {
                if this.palette {
                    this.close_commands(window, cx);
                } else {
                    this.dismiss_mirror(window, cx);
                    this.commands_return_focus = window.focused(cx);
                    this.palette = true;
                    this.set_settings(false);
                    this.inspector_scroll.set_offset(point(px(0.), px(0.)));
                }
                this.design_system = false;
                this.transition.reset(0.);
                this.transition.target = 1.;
                if this.palette {
                    cx.defer_in(window, |this, window, cx| {
                        this.command
                            .update(cx, |command, cx| command.focus(window, cx))
                    });
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Settings, window, cx| {
                this.dismiss_mirror(window, cx);
                this.cleanup.open = false;
                this.debloat_open = false;
                this.set_settings(!this.settings);
                if !this.studio.navigating_history {
                    let route = if this.settings { studio::Route::Settings } else { studio::Route::Page(this.studio.page) };
                    this.studio.navigation.visit(route);
                }
                if !this.settings {
                    this.manual = false;
                    this.debloat_open = this.studio.page == studio::Page::Cleanup;
                    this.cleanup.open = this.studio.page == studio::Page::Privacy;
                }
                if this.settings {
                    this.settings_return_focus = window.focused(cx);
                    this.sheet_focus.focus(window, cx);
                } else {
                    this.settings_return_focus
                        .take()
                        .unwrap_or_else(|| this.settings_focus.clone())
                        .focus(window, cx);
                }
                this.palette = false;
                this.transition.reset(0.);
                this.transition.target = 1.;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &PhoneBridgeStart, _, cx| {
                this.start_phone_bridge(cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &PhoneBridgeStop, _, cx| {
                this.stop_phone_bridge(cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &PhoneBridgeCopy, _, cx| {
                this.copy_phone_link(cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &SetShellTheme, _, cx| {
                this.set_shell_theme(action.index, cx);
            }))
            .on_action(cx.listener(|this, _: &ResetShellTheme, _, cx| {
                this.reset_shell_theme(cx);
            }))
            .on_action(cx.listener(|this, action: &SetWindowTransparency, window, cx| {
                if let Err(error) = window_effects::set_transparency(action.index) {
                    this.notice(error, cx);
                }
                window_effects::apply(window);
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &SetWindowBlur, window, cx| {
                if let Err(error) = window_effects::set_blur(action.on) {
                    this.notice(error, cx);
                }
                window_effects::apply(window);
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &system_font::SetInterfaceFont, _, cx| {
                // System or Outfit closes the installed list; a family keeps it open.
                if action.family.is_empty() || action.family == "Outfit" {
                    this.font_picker_open = false;
                }
                this.set_interface_font(&action.family, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &OpenFontPicker, _, cx| {
                this.font_picker_open = true;
                cx.notify();
            }))
            .map(|root| cleanup_ui::bind_actions(root, cx))
            .on_action(cx.listener(|this, _: &AdvancedMode, _, cx| {
                this.advanced = !this.advanced;
                this.manual = false;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SetupNext, window, cx| {
                if this.runtime.state().phase == Phase::Error {
                    this.runtime.shared.lock().unwrap().phase = Phase::Searching;
                    this.setup_started = true;
                    this.setup_step = 0;
                } else if !this.setup_started {
                    this.setup_started = true;
                } else if this.setup_step < 3 {
                    this.setup_step += 1;
                } else {
                    window.dispatch_action(Box::new(Detect), cx);
                }
                this.transition.reset(0.);
                this.transition.target = 1.;
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &PreviewState, _, cx| {
                if this.dev_mode {
                    this.preview_state(&action.name);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DesignSystem, window, cx| {
                this.dismiss_mirror(window, cx);
                this.design_system = !this.design_system;
                this.transition.reset(0.);
                this.transition.target = 1.;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CloseCommands, window, cx| {
                this.close_commands(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ConnectAddress, _, cx| {
                if this.blocked_in_preview(cx) {
                    return;
                }
                this.runtime
                    .connect(this.address.read(cx).content().to_string());
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &PairTv, _, cx| {
                if this.blocked_in_preview(cx) {
                    return;
                }
                this.runtime.pair(
                    this.pair_address.read(cx).content().to_string(),
                    this.pair_code.read(cx).content().to_string(),
                );
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CopyForX, _, cx| {
                let text = this.runtime.copy_for_x().unwrap_or_else(|e| e);
                this.notice(text, cx);
            }))
            .on_action(cx.listener(|this, _: &CopyCaption, _, cx| {
                let text = this.runtime.copy_caption().unwrap_or_else(|e| e);
                this.notice(text, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleIp, _, cx| {
                let state = this.runtime.state();
                this.ip_privacy.select(state.selected_device.and_then(|i| state.devices.get(i)).map(|tv| tv.id.as_str()));
                if this.settings && !this.palette {
                    this.ip_privacy.revealed = !this.ip_privacy.revealed;
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SaveVideo, _, cx| {
                let text = this.runtime.save_video().unwrap_or_else(|e| e);
                this.notice(text, cx);
            }))
            .on_action(cx.listener(|this, action: &ToggleCategory, window, cx| {
                if action.id == "dns" && !this.runtime.state().busy {
                    this.cleanup.open = false;
                    window.dispatch_action(Box::new(CleanupOpen), cx);
                    this.sheet_focus.focus(window, cx);
                } else {
                    this.runtime.set_category(&action.id, action.enabled);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &ToggleEntry, _, cx| {
                this.runtime.set_entry(&action.id, action.enabled);
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &ChoosePreset, _, cx| {
                this.runtime.choose_preset(action.index);
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &ChooseDevice, _, cx| {
                this.runtime.select_device(action.index);
                this.poll_preview();
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &ChooseBrand, _, cx| {
                this.brand = action.index.min(BRANDS.len() - 1);
                this.setup_started = true;
                this.setup_step = 0;
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &Compare, _, cx| {
                this.slider = action.fraction.clamp(0., 1.);
                this.comparison.reset(this.slider);
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &ExpandCategory, window, cx| {
                this.ensure_choice_focus(&this.runtime.state(), cx);
                this.selected_category = this
                    .runtime
                    .state()
                    .categories
                    .iter()
                    .position(|c| c.id == action.id);
                this.app_categories = true;
                this.reset_custom_scroll();
                let category = this
                    .selected_category
                    .and_then(|i| this.runtime.state().categories.get(i).cloned());
                if let Some(index) = category
                    .and_then(|c| c.entries.iter().position(|entry| !entry.already_disabled))
                {
                    this.row_focus[index].focus(window, cx);
                } else {
                    this.focus.focus(window, cx);
                }
                this.item_page = 0;
                this.transition.reset(0.);
                this.transition.target = 1.;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DemoSearching, _, cx| {
                if !this.dev_mode {
                    return;
                }
                this.preview.set_target(None, false);
                this.runtime.demo_stage(Phase::Searching);
                this.poll_preview();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DemoFound, _, cx| {
                if !this.dev_mode {
                    return;
                }
                this.preview.set_target(None, false);
                this.runtime.demo_stage(Phase::Found);
                this.poll_preview();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DemoApplying, _, cx| {
                if !this.dev_mode {
                    return;
                }
                this.preview.set_target(None, false);
                this.runtime.demo_stage(Phase::Applying);
                this.poll_preview();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DemoDone, _, cx| {
                if !this.dev_mode {
                    return;
                }
                this.preview.set_target(None, false);
                this.runtime.demo_stage(Phase::Done);
                this.poll_preview();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DemoRestoring, _, cx| {
                if !this.dev_mode {
                    return;
                }
                this.preview.set_target(None, false);
                this.runtime.demo_stage(Phase::Restoring);
                this.poll_preview();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DemoOff, _, cx| {
                if !this.dev_mode {
                    return;
                }
                this.runtime.set_demo(false);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &HistoryBack, window, cx| { this.history_step(true, window, cx); }))
            .on_action(cx.listener(|this, _: &HistoryForward, window, cx| { this.history_step(false, window, cx); }))
            .on_action(cx.listener(|this, action: &Navigate, window, cx| {
                this.go(action.page, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSwitcher, _, cx| {
                this.studio.switcher = !this.studio.switcher;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &RemotePopover, _, cx| {
                let state = this.runtime.state();
                this.toggle_remote(&state, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleInspector, window, cx| {
                let visible=!this.studio.inspector_hidden && (this.shell_layout.right_content==shell_layout::RightContent::Motif || this.contextual_inspector_available());
                if visible {
                    if this.agent_docked {this.set_agent_docked(false,window,cx);}
                    this.studio.inspector_hidden=true;
                } else if this.shell_layout.right_content==shell_layout::RightContent::Motif || !this.contextual_inspector_available() {
                    this.set_agent_docked(true,window,cx);
                } else {this.studio.inspector_hidden=false;}
                this.inspector_motion.request();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _window, cx| {
                let expanded = !this.studio.sidebar_collapsed && this.sidebar_motion.value()>shell::RAIL;
                this.sidebar_expanded_override = Some(!expanded);
                this.studio.sidebar_collapsed = expanded;
                this.sidebar_motion.request();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleTray, _, cx| {
                this.studio.tray_open = !this.studio.tray_open;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ReviewQueue, window, cx| {
                let state = this.runtime.state();
                if !this.queue(&state).is_empty() && this.studio.run.is_none() {
                    this.studio.tray_open = false;
                    this.set_settings(false);
                    this.confirming = true;
                    this.review_identity = Some(this.runtime.review_identity());
                    this.sheet_focus.focus(window, cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &Discard, _, cx| {
                this.studio.discard(&action.key);
                if this.queue(&this.runtime.state()).is_empty() {
                    this.studio.tray_open = false;
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DiscardAll, _, cx| {
                this.studio.discard_all();
                this.studio.tray_open = false;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CloseRun, window, cx| {
                // Hide keeps an unfinished run going; only a finished run is dismissed.
                let unfinished = this.studio.run.as_ref().is_some_and(|run| !run.settled);
                if unfinished {
                    this.studio.sheet_hidden = true;
                } else {
                    this.studio.run = None;
                    this.studio.sheet_hidden = false;
                }
                this.focus.focus(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &UndoLast, window, cx| {
                if let Some((undo, _)) = this.studio.undo.clone() {
                    if undo.real {
                        // Do not consume the exact action or local baseline on refusal.
                        let result = undo.backup.as_ref().ok_or_else(|| {
                            "No backup from this run was found, so Undo isn’t available. Nothing was changed.".to_owned()
                        }).and_then(|backup| this.runtime.restore_session(backup));
                        if let Err(error) = result {
                            this.notice(error, cx);
                            return;
                        }
                        this.set_settings(false);
                        this.customize = false;
                        this.confirming = false;
                        this.palette = false;
                        this.manual = false;
                        this.studio.restore_confirm = None;
                        this.backups = shell::BackupFacts::default();
                        this.focus.focus(window, cx);
                    }
                    this.studio.undo = None;
                    this.studio.run = None;
                    this.studio.sheet_hidden = false;
                    this.studio.revert(&undo.items);
                    if !undo.real {
                        this.notice("Preview undone. Your TV was not changed.".into(), cx);
                    }
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &RestoreBackup, window, cx| {
                if this.blocked_in_preview(cx) {
                    return;
                }
                let backup = runtime::BackupId {
                    device: action.device.clone(),
                    session: action.session.clone(),
                };
                match this.runtime.restore_session(&backup) {
                    Ok(()) => {
                        this.set_settings(false);
                        this.customize = false;
                        this.confirming = false;
                        this.palette = false;
                        this.manual = false;
                        this.studio.run = None;
                        this.studio.sheet_hidden = false;
                        this.studio.undo = None;
                        this.studio.restore_confirm = None;
                        this.focus.focus(window, cx);
                    }
                    Err(error) => this.notice(error, cx),
                }
                this.backups = shell::BackupFacts::default();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Disconnect, window, cx| {
                this.studio.switcher = false;
                this.runtime.disconnect();
                this.go(studio::Page::Home, window, cx);
            }))
            .on_action(cx.listener(|this, _: &AddTv, window, cx| {
                this.studio.switcher = false;
                this.onboarding_forced = true;
                this.set_settings(false);
                this.setup_started = false;
                this.setup_step = 0;
                this.focus.focus(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SaveBackup, _, cx| {
                this.runtime.save_first_backup();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SaveRestorePoint, _, cx| {
                this.runtime.save_restore_point();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &PushHome, _, cx| {
                if this.studio.page == studio::Page::Designer && !this.designs.legacy_review {
                    this.notice("Review the legacy Home settings and their target before applying.".into(), cx); return;
                }
                this.designs.legacy_review = false;
                this.runtime.push_home(false);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &OpenTvHome, _, cx| {
                this.studio.open_home_review = true;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CancelOpenTvHome, _, cx| {
                this.studio.open_home_review = false;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &MirrorDiagnostics, _, cx| {
                this.studio.mirror_diagnostics = !this.studio.mirror_diagnostics;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ConfirmOpenTvHome, _, cx| {
                if !this.studio.open_home_review { return; }
                this.studio.open_home_review = false;
                this.runtime.open_tv_home();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &UndoHome, _, cx| {
                this.runtime.push_home(true);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Snappier, _, cx| {
                this.runtime.snappier_scale("0.5");
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &UndoSnappier, _, cx| {
                this.runtime.snappier(true);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ReadAnimations, _, cx| {
                this.runtime.read_animations();
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &SetAnimationScale, _, cx| {
                this.runtime.snappier_scale(&action.scale);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ReadHealth, _, cx| {
                this.runtime.read_health();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ReadApps, _, cx| {
                this.runtime.read_apps();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &TrimCaches, _, cx| {
                this.runtime.trim_caches();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CaptureClip, _, cx| {
                this.runtime.capture_clip();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &RunRoutine, _, cx| {
                this.runtime.snappier_scale("0.5");
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ArmRoutineClock, _, cx| {
                this.runtime.set_clock("23:59");
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &DisarmRoutineClock, _, cx| {
                this.runtime.set_clock("off");
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &InstallQueuedApk, _, cx| {
                if this.studio.apk_review_loading { return; }
                let path = std::fs::read_to_string(crate::tv_controls::queue_apk_path())
                    .unwrap_or_default();
                this.studio.apk_review = None;
                this.studio.apk_review_loading = true;
                let runtime = this.runtime.clone();
                std::thread::spawn(move || {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| runtime.preview_apk(path.trim())))
                        .unwrap_or_else(|_| Err("Could not review that APK. Nothing was installed.".into()));
                    runtime.store_apk_preview(result);
                });
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CancelApkInstall, _, cx| {
                this.studio.apk_review = None;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ConfirmApkInstall, _, cx| {
                if let Some(review) = this.studio.apk_review.take() {
                    this.runtime.install_reviewed_apk(&review);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &UndoApk, _, cx| {
                this.runtime.undo_apk();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &FinishOnboarding, window, cx| {
                // Landing requires a verified backup of the selected TV.
                let state = this.runtime.state();
                this.refresh_backups(&state);
                if !this.has_backup(&state) {
                    this.notice("Save a backup of this TV before opening Remotif.".into(), cx);
                    return;
                }
                this.onboarding_forced = false;
                this.onboarded = true;
                this.studio.page = studio::Page::Home;
                this.focus.focus(window, cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, action: &QuickAction, window, cx| {
                this.quick_action(&action.id, window, cx);
                if action.id == "composer" {
                    this.composer_input.update(cx, |field, cx| {
                        field.focus_handle(cx).focus(window, cx);
                    });
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if (event.keystroke.modifiers.control || event.keystroke.modifiers.platform)
                    && event.keystroke.key == "j" {
                    window.dispatch_action(Box::new(AgentToggle), cx);
                    cx.stop_propagation();
                    return;
                }
                if event.keystroke.modifiers.control && event.keystroke.key == "b" {
                    window.dispatch_action(Box::new(ToggleSidebar), cx);
                    return;
                }
                if event.keystroke.modifiers.control && event.keystroke.key == "i" {
                    window.dispatch_action(Box::new(ToggleInspector), cx);
                    return;
                }
                if event.keystroke.key == "escape" && this.palette {
                    window.dispatch_action(Box::new(CloseCommands), cx);
                    return;
                }
                if event.keystroke.key == "escape" && this.remote_popover.open {
                    this.remote_popover.close();
                    cx.notify();
                    return;
                }
                if event.keystroke.key == "escape" && (this.studio.switcher || this.studio.tray_open) {
                    this.studio.switcher = false;
                    this.studio.tray_open = false;
                    cx.notify();
                    return;
                }
                if event.keystroke.key == "escape"
                    && this.studio.run.is_some()
                    && !this.studio.sheet_hidden
                    && !this.palette
                    && !this.settings
                {
                    window.dispatch_action(Box::new(CloseRun), cx);
                    return;
                }
                // Live TV owns the d-pad, but only after every panel above has
                // had its own Escape and no text field has the keyboard.
                if let Some(key) = mirror_input::shortcut(
                    this.mirror_keyboard_scope(window, cx),
                    &event.keystroke.key,
                    event.is_held,
                    event.keystroke.modifiers.modified(),
                ) {
                    window.dispatch_action(
                        Box::new(MirrorPadKey { key: key.label().into() }),
                        cx,
                    );
                    cx.stop_propagation();
                    return;
                }
                if event.keystroke.modifiers.control && event.keystroke.key == "," {
                    window.dispatch_action(Box::new(Settings), cx);
                    return;
                }
                if (event.keystroke.modifiers.control || event.keystroke.modifiers.platform)
                    && event.keystroke.key == "k" {
                    window.dispatch_action(Box::new(Commands), cx);
                } else if event.keystroke.key == "escape" {
                    if this.settings && this.manual {
                        window.dispatch_action(Box::new(ManualConnection), cx);
                    } else if this.settings {
                        window.dispatch_action(Box::new(Settings), cx);
                    } else if this.agent.open {
                        window.dispatch_action(Box::new(AgentHome), cx);
                    } else if this.palette {
                        window.dispatch_action(Box::new(CloseCommands), cx);
                    } else if this.cleanup.open {
                        window.dispatch_action(Box::new(CleanupOpen), cx);
                    } else if this.confirming {
                        window.dispatch_action(Box::new(ReviewChanges), cx);
                    } else if this.manual {
                        window.dispatch_action(Box::new(ManualConnection), cx);
                    } else if this.debloat_open {
                        if this.runtime.state().debloat.plan.is_some() { this.runtime.debloat_back(); } else { this.go(studio::Page::Home, window, cx); }
                    } else if this.customize {
                        this.customize_back(window, cx);
                    } else if this.design_system {
                        window.dispatch_action(Box::new(DesignSystem), cx);
                    } else if this.mirror_panel && this.runtime.state().idle_connected() {
                        window.dispatch_action(Box::new(MirrorClose), cx);
                    } else {
                        window.dispatch_action(Box::new(CloseCommands), cx);
                    }
                    cx.notify();
                } else if event.keystroke.key == "enter"
                    && !this.agent.open
                    && !this.palette
                    && !this.manual
                    && !this.settings
                    && !this.cleanup.open
                    && !this.customize
                    && !this.design_system
                    && !this.debloat_open
                    && this.focus.is_focused(window)
                    && matches!(this.runtime.state().phase, Phase::Found | Phase::Done)
                {
                    window.dispatch_action(Box::new(MainAction), cx);
                }
            }))
            .child(self.chrome(&state, window, cx))
            .when(self.agent_bridge.has_pending_review(),|d|d.child(
                div().id("pending-review-banner").debug_selector(||"pending-review-banner".into())
                    .w_full().flex_shrink_0().px(px(16.)).py(px(8.)).flex().items_center().gap(px(12.))
                    .bg(crate::window_effects::surface(pal().surface_1)).border_b(px(hairline())).border_color(rgb(pal().border_strong))
                    .child(ui::body("A request needs your review. Nothing has been applied.").flex_1())
                    .child(components::action("open-pending-review","Open review",components::ButtonKind::Primary,true,OpenNativeReview))))
            .when(self.agent_bridge.has_expired_review(),|d|d.child(
                div().id("expired-review-banner").debug_selector(||"expired-review-banner".into())
                    .w_full().flex_shrink_0().px(px(16.)).py(px(8.)).flex().items_center().gap(px(12.))
                    .bg(crate::window_effects::surface(pal().surface_1)).border_b(px(hairline())).border_color(rgb(ERROR))
                    .child(ui::body("A review expired before confirmation. Nothing was applied; dismiss it or request a fresh preview.").flex_1())
                    .child(components::action("open-expired-review","Open expired review",components::ButtonKind::Primary,true,OpenNativeReview))))
            .map(|d| {
                self.refresh_backups(&state);
                let onboarding = self.in_onboarding(&state);
                self.settle_run(&state);
                let frame = self.frame(viewport, onboarding, reduced);
                let body = if onboarding && !self.settings {
                    self.onboarding(&state, viewport, cx)
                } else if onboarding {
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .child(self.workspace(&state, frame, window, cx))
                        .into_any_element()
                } else {
                    self.app_body(&state, frame, window, cx)
                };
                d.child(div().flex_1().min_h_0().flex()
                    .child(body)
                    .when(frame.agent > 0., |d| d.child(div().relative().w(px(frame.agent)).h_full().max_h(px(f32::from(viewport.height))).flex_shrink_0().flex().flex_col()
                        .child(self.shell_right_switcher(cx))
                        .child(div().flex_1().min_h_0().pl(px(10.)).child(self.agent_dock(&state, (frame.agent - 10.).max(0.), cx)))
                        .child(self.shell_splitter(shell_layout::Edge::Right,cx)))))
                    .child(self.status_bar(&state, onboarding, cx))
                    .when(
                        cfg!(debug_assertions)
                            && std::env::var("REMOTIF_GUIDES").as_deref() == Ok("1"),
                        |d| d.child(guide_overlay(self.grid, viewport)),
                    )
                    .children(self.toasts(cx))
                    .children(self.switcher(&state, cx))
                    .children(self.remote_popover_overlay(&state, viewport, cx))
                    .children(self.mirror_keyboard_hint(window, cx))
                    .children(self.sheet(&state, cx))
                    .children(self.palette_overlay(window, cx))
            });
        bezel::ui::window::frame(content, window, cx)
    }
}
fn guide_overlay(grid: Grid, viewport: Size<Pixels>) -> Div {
    let mut overlay = div().absolute().inset_0().children(
        (0..f32::from(viewport.width) as usize).step_by(4).map(|x| {
            div()
                .absolute()
                .left(px(x as f32))
                .top_0()
                .bottom_0()
                .w(px(1.))
                .bg(alpha(pal().text_2, 0.035))
        }),
    );
    for x in [
        12.,
        grid.page_x,
        grid.page_x + grid.preview_w,
        grid.page_x + grid.preview_w + 24.,
        f32::from(viewport.width) - grid.page_x,
    ] {
        overlay = overlay.child(
            div()
                .absolute()
                .left(px(x))
                .top_0()
                .bottom_0()
                .w(px(1.))
                .bg(alpha(ACCENT, 0.35)),
        );
    }
    overlay.children(
        (0..f32::from(viewport.height) as usize)
            .step_by(4)
            .map(|y| {
                div()
                    .absolute()
                    .top(px(y as f32))
                    .left_0()
                    .right_0()
                    .h(px(1.))
                    .bg(alpha(pal().text_2, 0.035))
            }),
    )
}
fn plain_progress(label: &str) -> String {
    if label.contains("DNS") {
        "Blocking more ads".into()
    } else if label.contains("Stock Home") {
        "Keeping your old Home screen safe".into()
    } else if label.contains("service") {
        "Checking your TV’s Home button".into()
    } else {
        label.into()
    }
}
fn setup_picture(brand: usize, step: usize) -> (&'static str, Vec<&'static str>) {
    match step {
        0 => (
            "Open Settings on your TV. Choose its Wi-Fi network.",
            vec![
                "Settings",
                "Network & Internet",
                "Wi-Fi",
                "Your home network",
            ],
        ),
        1 => (
            "Open About. Select the build number until developer mode appears.",
            vec!["Settings", "System", "About", "Android TV OS build"],
        ),
        2 if brand == 0 => (
            "Your TV needs a connection switch. Its name is unconfirmed.",
            vec![
                "Settings",
                "Developer options",
                "Connection setting",
                "Name depends on your TV",
            ],
        ),
        2 => (
            "If shown, Wireless debugging lets your computer connect.",
            vec![
                "Settings",
                "System",
                "Developer options",
                "Wireless debugging",
            ],
        ),
        _ => (
            "Choose Always allow from this computer. Then choose OK.",
            vec![
                "Allow USB debugging?",
                "This lets this computer connect.",
                "Always allow from this computer",
                "OK",
            ],
        ),
    }
}
fn category_name(id: &str) -> &'static str {
    match id {
        "home" => "Ads on the Home screen",
        "telemetry" => "TV tracking",
        "manufacturer_content" => "TV maker’s promotions",
        "background" => "Apps running in the background",
        "preloaded" => "Apps you did not choose",
        "ask_first" => "Apps you might still use",
        "dns" => "Block more ads",
        _ => "Apps to review",
    }
}
fn rubber_band(fraction: f32) -> f32 {
    if fraction < 0. {
        fraction * 0.18 / (1. - fraction)
    } else if fraction > 1. {
        1. + (fraction - 1.) * 0.18 / fraction
    } else {
        fraction
    }
}
fn uptime_label(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        format!("{} min", seconds / 60)
    } else {
        format!("{} h {} min", seconds / 3600, (seconds % 3600) / 60)
    }
}
fn selected_count(state: &State) -> usize {
    state
        .categories
        .iter()
        .filter(|c| c.enabled)
        .flat_map(|c| &c.entries)
        .filter(|e| e.enabled && e.installed && !e.already_disabled && !e.unknown)
        .count()
}
fn spring_animation() -> Animation {
    Animation::new(Duration::from_millis(STAGE_MS)).with_easing(|t| 1. - (1. - t).powi(3))
}

/// Set by SIGTERM/SIGINT; the UI loop turns it into a normal Quit.
static QUIT_SIGNAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(unix)]
extern "C" fn request_quit(_: libc::c_int) {
    QUIT_SIGNAL.store(true, std::sync::atomic::Ordering::SeqCst);
}

fn main() {
    if runtime::handle_cli() {
        return;
    }
    #[cfg(unix)]
    // SAFETY: the handler only stores an atomic, which is async-signal-safe.
    unsafe {
        libc::signal(libc::SIGTERM, request_quit as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, request_quit as *const () as libc::sighandler_t);
    }
    #[cfg(feature = "headless")]
    if std::env::args().any(|a| a == "--e2e-matrix") {
        ui_matrix::run(&mut TestAppContext::single());
        return;
    }
    #[cfg(feature = "headless")]
    if std::env::args().any(|a| a == "--headless") {
        ui_check::run(&mut TestAppContext::single());
        return;
    }
    let capture = std::env::args().any(|a| {
        matches!(
            a.as_str(),
            "--capture"
                | "--capture-flow"
                | "--capture-shell"
                | "--capture-connected"
                | "--capture-designer"
                | "--capture-pages"
                | "--capture-community"
        )
    });
    #[cfg(not(feature = "headless"))]
    if std::env::args().any(|a| matches!(a.as_str(), "--review-shell" | "--review-connected")) {
        eprintln!("review helpers require the development headless feature");
        std::process::exit(2);
    }
    #[cfg(not(feature = "headless"))]
    if capture {
        eprintln!("--capture requires the development headless feature");
        std::process::exit(2);
    }
    // One full desktop owns TV operations. The OS releases this lock on exit
    // or crash; no stale PID file can block recovery after a restart.
    let _desktop_owner = if capture {
        None
    } else {
        let lock = (|| -> Result<std::fs::File, String> {
            std::fs::create_dir_all(native::data()).map_err(|e| e.to_string())?;
            let owner = std::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(native::data().join("desktop-instance.lock"))
                .map_err(|e| e.to_string())?;
            owner.try_lock().map_err(|_| {
                "Remotif is already open. Close the existing window before starting another."
                    .to_string()
            })?;
            Ok(owner)
        })();
        match lock {
            Ok(owner) => Some(owner),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
    };
    if let Err(error) = remotif_screen::virtual_display::detach() {
        eprintln!("Remove inactive virtual display: {error}");
    }
    gpui_platform::application().with_assets(gpui_kit_assets::Assets).run(move |cx: &mut App| {
        theme::install(cx);
        window_effects::load();
        let viewport = std::env::args()
            .collect::<Vec<_>>()
            .windows(2)
            .find(|p| p[0] == "--viewport")
            .and_then(|p| {
                p[1].split_once('x')
                    .and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?)))
            })
            // Brief default: 1280×800; the 1120×680 minimum is set below.
            .unwrap_or((1280., 800.));
        let bounds = Bounds::centered(None, size(px(viewport.0), px(viewport.1)), cx);
        let handle = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some(format!("{DISPLAY_NAME} — Make your TV yours").into()),
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    window_decorations: cfg!(target_os = "linux").then_some(WindowDecorations::Client),
                    window_min_size: Some(size(px(1120.), px(680.))),
                    window_background: window_effects::startup_background(),
                    app_id: Some(tvadb::brand::SHORT_ID.into()),
                    show: !capture,
                    focus: !capture && !e2e::enabled(),
                    ..Default::default()
                },
                |window, cx| {
                    // Light/dark from the OS (GPUI's portal path on Linux), then
                    // desktop accent/contrast from the portal: events only.
                    bezel::theme::appearance::observe_window(window, cx).detach();
                    system_appearance::watch(cx);
                    // Desktop caption order can change at runtime (portal); redraw the app-owned titlebar.
                    window.observe_button_layout_changed(|window, _| window.refresh()).detach();
                    cx.new(|cx| TvApp::new(window, cx))
                },
            )
            .unwrap();
        #[cfg(feature = "headless")]
        if dev_capture::requested() {
            dev_capture::start(handle, cx);
            return;
        }
        let _ = handle;
        // Test launches stay in the background. A normal open still comes forward.
        if !e2e::enabled() {
            cx.activate(true);
        }
    });
}
