//! Persistent logical-pixel shell widths. Drag state and panel content are UI only.
use super::*;
use serde::{Deserialize, Serialize};

pub const LEFT_MIN: f32 = 180.;
pub const LEFT_MAX: f32 = 360.;
/// Smallest right panel (the inspector's minimum); see [`RightContent::range`].
pub const RIGHT_MIN: f32 = 280.;
pub const INSPECTOR_DEFAULT: f32 = 320.;
pub const MOTIF_DEFAULT: f32 = 360.;
pub const CENTER_MIN: f32 = 420.;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum RightContent {
    #[default]
    Inspector,
    Motif,
}
impl RightContent {
    /// Default width, restored by a double-click or Home on the splitter.
    pub fn default_width(self) -> f32 {
        match self {
            RightContent::Inspector => INSPECTOR_DEFAULT,
            RightContent::Motif => MOTIF_DEFAULT,
        }
    }
    /// The inspector stays 280-440; the Motif dock 320-480.
    pub fn range(self) -> (f32, f32) {
        match self {
            RightContent::Inspector => (RIGHT_MIN, 440.),
            RightContent::Motif => (320., 480.),
        }
    }
}
#[derive(Clone, Copy, Serialize, Deserialize)]
struct Widths {
    version: u8,
    left: f32,
    /// The Motif dock's remembered width (the one shared right width before).
    right: f32,
    #[serde(default)]
    inspector: Option<f32>,
}
pub struct Layout {
    pub left: f32,
    /// Motif dock width.
    pub right: f32,
    /// Contextual inspector width, remembered separately from Motif.
    pub inspector: f32,
    pub right_content: RightContent,
    pub dragging: Option<Edge>,
    drag_start: Option<(f32, f32)>,
    pub left_focus: FocusHandle,
    pub right_focus: FocusHandle,
}
impl Layout {
    pub fn load(cx: &mut Context<TvApp>) -> Self {
        let saved = std::fs::read(crate::native::data().join("shell-layout.json"))
            .ok()
            .filter(|b| b.len() <= 4096)
            .and_then(|b| serde_json::from_slice::<Widths>(&b).ok())
            .filter(|s| s.version == 1 && s.left.is_finite() && s.right.is_finite());
        Self {
            left: saved
                .map(|s| s.left)
                .unwrap_or(crate::shell::SIDEBAR)
                .clamp(LEFT_MIN, LEFT_MAX),
            right: {
                let (min, max) = RightContent::Motif.range();
                saved.map(|s| s.right).unwrap_or(MOTIF_DEFAULT).clamp(min, max)
            },
            inspector: {
                let (min, max) = RightContent::Inspector.range();
                saved
                    .and_then(|s| s.inspector)
                    .filter(|w| w.is_finite())
                    .unwrap_or(INSPECTOR_DEFAULT)
                    .clamp(min, max)
            },
            right_content: RightContent::Inspector,
            dragging: None,
            drag_start: None,
            left_focus: cx.focus_handle().tab_stop(true),
            right_focus: cx.focus_handle().tab_stop(true),
        }
    }
    /// The remembered width for what the right panel is showing.
    pub fn right_width(&self) -> f32 {
        match self.right_content {
            RightContent::Inspector => self.inspector,
            RightContent::Motif => self.right,
        }
    }
    pub fn save(&self) -> Result<(), String> {
        let path = crate::native::data().join("shell-layout.json");
        let bytes = serde_json::to_vec(&Widths {
            version: 1,
            left: self.left,
            right: self.right,
            inspector: Some(self.inspector),
        })
        .map_err(|e| e.to_string())?;
        std::fs::create_dir_all(crate::native::data()).map_err(|e| e.to_string())?;
        let temporary = path.with_extension("json.tmp");
        std::fs::write(&temporary, bytes)
            .and_then(|_| std::fs::rename(&temporary, &path))
            .map_err(|e| e.to_string())
    }
}
impl TvApp {
    pub(crate) fn contextual_inspector_available(&self) -> bool {
        // Read-only pages have nothing to inspect or queue.
        let read_only = !self.customize
            && matches!(
                self.studio.page,
                studio::Page::Agents
                    | studio::Page::Presets
                    | studio::Page::Cleanup
                    | studio::Page::Privacy
                    | studio::Page::Health
                    | studio::Page::Capture
                    | studio::Page::Remote
                    | studio::Page::Mirror
            );
        // Overview is a dashboard: its right panel only returns while a run is
        // in progress, has failed or has just finished, so that status and its
        // confirmation (with the Undo assurance) are never hidden.
        let overview = !self.customize
            && self.studio.page == studio::Page::Home
            && !matches!(
                self.runtime.state().phase,
                Phase::Applying | Phase::Restoring | Phase::Error | Phase::Done
            );
        !self.settings
            && !read_only
            && !overview
            // Designs hide the panel in the library and on Settings.
            && !(self.studio.page == studio::Page::Designer
                && (self.designs.library
                    || self.designs.selected.is_none()
                    || self.designs.tab == crate::design_workspace::WorkspaceTab::Settings))
    }
    /// Opens the right panel on the contextual inspector (selecting on a canvas).
    pub(crate) fn reveal_inspector(&mut self) {
        self.studio.inspector_hidden = false;
        self.shell_layout.right_content = RightContent::Inspector;
        self.inspector_motion.request();
    }
    fn resize_shell_edge(&mut self, edge: Edge, width: f32, viewport: f32) {
        let left_width = self.sidebar_motion.value().max(crate::shell::RAIL);
        let right_open = !self.studio.inspector_hidden
            && (self.shell_layout.right_content == RightContent::Motif
                || self.contextual_inspector_available());
        match edge {
            Edge::Left => {
                let reserve = if right_open {
                    self.inspector_motion
                        .value()
                        .min((viewport - LEFT_MIN - CENTER_MIN).max(RIGHT_MIN))
                } else {
                    0.
                };
                self.shell_layout.left = width.clamp(
                    LEFT_MIN,
                    LEFT_MAX.min((viewport - reserve - CENTER_MIN).max(LEFT_MIN)),
                );
                self.sidebar_expanded_override = Some(true);
                self.studio.sidebar_collapsed = false;
            }
            Edge::Right => {
                let reserve = left_width;
                let content = self.shell_layout.right_content;
                let (min, max) = content.range();
                let width = width.clamp(min, max.min((viewport - reserve - CENTER_MIN).max(min)));
                match content {
                    RightContent::Inspector => self.shell_layout.inspector = width,
                    RightContent::Motif => self.shell_layout.right = width,
                }
            }
        }
    }
    fn finish_shell_resize(&mut self, cx: &mut Context<Self>) {
        if self.shell_layout.dragging.take().is_some() {
            self.shell_layout.drag_start = None;
            if let Err(e) = self.shell_layout.save() {
                self.notice(format!("Panel width could not be saved: {e}"), cx);
            }
            cx.notify();
        }
    }
    pub(crate) fn shell_resize_events(&self, cx: &Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let drag = entity.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        drag.update(cx, |this, cx| {
                            if let Some(edge) = this.shell_layout.dragging {
                                if !event.pressed_button.is_some_and(|b| b == MouseButton::Left) {
                                    this.finish_shell_resize(cx);
                                    return;
                                }
                                let viewport = f32::from(window.viewport_size().width);
                                let (origin, initial) = this.shell_layout.drag_start.unwrap_or((
                                    f32::from(event.position.x),
                                    match edge {
                                        Edge::Left => this.shell_layout.left,
                                        Edge::Right => this.shell_layout.right_width(),
                                    },
                                ));
                                let delta = f32::from(event.position.x) - origin;
                                let width =
                                    initial + if edge == Edge::Left { delta } else { -delta };
                                this.resize_shell_edge(edge, width, viewport);
                                cx.notify();
                            }
                        });
                    }
                });
                let release = entity.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        release.update(cx, |this, cx| this.finish_shell_resize(cx));
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
    /// Inspector / Motif tabs. Shown only where both exist; Motif alone (Overview,
    /// read-only pages) needs no switch.
    pub(crate) fn shell_right_switcher(&self, cx: &mut Context<Self>) -> AnyElement {
        // In Motif the tabs live inside Motif's own 48 px header (motif_header).
        if !self.contextual_inspector_available()
            || self.shell_layout.right_content == RightContent::Motif
        {
            return div().into_any_element();
        }
        div()
            .flex_shrink_0()
            .h(px(40.))
            .px(px(12.))
            .flex()
            .items_center()
            .children(self.shell_right_tabs(cx))
            .into_any_element()
    }
    /// The Inspector / Motif tab pair, or None where only one panel exists.
    pub(crate) fn shell_right_tabs(&self, cx: &Context<Self>) -> Option<Div> {
        if !self.contextual_inspector_available() {
            return None;
        }
        let motif = self.shell_layout.right_content == RightContent::Motif;
        Some(components::tab_bar([
            components::tab("right-panel-inspector", "Inspector", !motif)
                .debug_selector(|| "right-panel-inspector".into())
                .on_click(
                cx.listener(|this, _, window, cx| {
                    this.agent_docked = false;
                    this.agent.open = false;
                    this.studio.inspector_hidden = false;
                    this.shell_layout.right_content = RightContent::Inspector;
                    this.inspector_motion.request();
                    this.focus.focus(window, cx);
                    cx.notify();
                }),
            ),
            components::tab("right-panel-motif", "Motif", motif)
                .debug_selector(|| "right-panel-motif".into())
                .on_click(
                cx.listener(|this, _, window, cx| this.set_agent_docked(true, window, cx)),
            ),
        ]))
    }
    pub(crate) fn shell_splitter(&self, edge: Edge, cx: &mut Context<Self>) -> impl IntoElement {
        let (id, focus, width, label) = match edge {
            Edge::Left => (
                "shell-left-splitter",
                self.shell_layout.left_focus.clone(),
                self.sidebar_motion.value(),
                "Resize navigation/library panel",
            ),
            Edge::Right => (
                "shell-right-splitter",
                self.shell_layout.right_focus.clone(),
                self.inspector_motion.value(),
                "Resize inspector/Motif panel",
            ),
        };
        let focus_down = focus.clone();
        div()
            .id(id)
            .debug_selector(move || id.into())
            .track_focus(&focus)
            .role(Role::Splitter)
            .aria_label(format!(
                "{label}, {} pixels. Drag or use Left and Right arrows. Double-click or Home resets width.",
                width.round()
            ))
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(8.))
            .flex_shrink_0()
            .occlude()
            .cursor_col_resize()
            .when(edge == Edge::Left, |d| d.right_0())
            .when(edge == Edge::Right, |d| d.left_0())
            .group(id)
            .flex()
            .items_center()
            .justify_center()
            .focus_visible(focus_ring)
            .tooltip(move |_, cx| {
                chrome::Tooltip::view(
                    format!("{label} · drag, double-click or Home resets"),
                    None,
                    cx,
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    focus_down.focus(window, cx);
                    if event.click_count >= 2 {
                        // Double-click restores the default width.
                        let viewport = f32::from(window.viewport_size().width);
                        let default = match edge {
                            Edge::Left => crate::shell::SIDEBAR,
                            Edge::Right => this.shell_layout.right_content.default_width(),
                        };
                        this.resize_shell_edge(edge, default, viewport);
                        if let Err(e) = this.shell_layout.save() {
                            this.notice(format!("Panel width could not be saved: {e}"), cx);
                        }
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    this.shell_layout.dragging = Some(edge);
                    this.shell_layout.drag_start = Some((
                        f32::from(event.position.x),
                        match edge {
                            Edge::Left => this.shell_layout.left,
                            Edge::Right => this.shell_layout.right_width(),
                        },
                    ));
                    input_mode(false);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let step = if event.keystroke.modifiers.shift {
                    32.
                } else {
                    8.
                };
                let current = match edge {
                    Edge::Left => this.sidebar_motion.value(),
                    Edge::Right => this.inspector_motion.value(),
                };
                let width = match event.keystroke.key.as_str() {
                    "left" => current + if edge == Edge::Left { -step } else { step },
                    "right" => current + if edge == Edge::Left { step } else { -step },
                    "home" => {
                        if edge == Edge::Left {
                            crate::shell::SIDEBAR
                        } else {
                            this.shell_layout.right_content.default_width()
                        }
                    }
                    "escape" => {
                        this.finish_shell_resize(cx);
                        cx.stop_propagation();
                        return;
                    }
                    _ => return,
                };
                this.resize_shell_edge(edge, width, f32::from(window.viewport_size().width));
                if let Err(e) = this.shell_layout.save() {
                    this.notice(format!("Panel width could not be saved: {e}"), cx);
                }
                cx.stop_propagation();
                cx.notify();
            }))
    }
}
