//! The desktop Designer: a visual editor for launcher designs (docs/designs.md).
//! Gallery of built-in and saved designs, a 16:9 canvas with direct manipulation,
//! an inspector for fonts, colors, backgrounds, sources and motion, and an Apply
//! bar that writes the design to the selected TV. TV reads and writes run on
//! worker threads; the Apply/Return buttons are the person's native confirmation.
use super::*;
use crate::{
    components::{self as c, ButtonKind as Kind},
    designer_canvas as dc,
    designer_model::{self as m, Editor, Handle, Rect},
};
use bezel::{icons::glyph, ui::input::FieldEvent};
use serde_json::Value;
use std::{cell::Cell, collections::HashMap, path::PathBuf, rc::Rc, sync::mpsc};

/// Read-only painted geometry for the guarded live-window harness.
fn observed_control(button: gpui_base::Button, id: impl Into<SharedString>) -> gpui_base::Button {
    let id = id.into();
    #[cfg(debug_assertions)]
    if crate::e2e::enabled() {
        return button.relative().child(crate::kit_e2e::bounds_probe(id));
    }
    let _ = id;
    button
}

#[derive(Clone, PartialEq, Debug)]
pub enum Origin {
    BuiltIn(String),
    Saved(PathBuf),
    /// Imported or not yet saved: Save writes a new file in "Your designs".
    Unsaved,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Widget,
    Type,
    Colors,
    Scene,
    Motion,
    Layers,
    Design,
}
impl Tab {
    pub const ALL: [Tab; 7] = [
        Tab::Widget,
        Tab::Layers,
        Tab::Type,
        Tab::Colors,
        Tab::Scene,
        Tab::Motion,
        Tab::Design,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Tab::Widget => "Widget",
            Tab::Type => "Type",
            Tab::Colors => "Colors",
            Tab::Scene => "Background",
            Tab::Motion => "Motion",
            Tab::Layers => "Layers",
            Tab::Design => "Design",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DragMode {
    Move,
    Resize(Handle),
}
#[derive(Clone, Debug)]
pub struct Drag {
    pub id: String,
    pub mode: DragMode,
    pub start: Point<Pixels>,
    pub rect: Rect,
    pub moved: bool,
}

/// One TV operation the Apply bar runs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TvOp {
    Apply,
    Undo,
    Classic,
}
impl TvOp {
    fn busy_text(self) -> &'static str {
        match self {
            TvOp::Apply => "Applying the design to your TV…",
            TvOp::Undo => "Restoring the previous Home…",
            TvOp::Classic => "Returning to the classic Home…",
        }
    }
}

#[derive(Default)]
pub struct TvState {
    /// The TV the status belongs to.
    pub device: Option<String>,
    pub loading: bool,
    pub status: Option<Result<design_home::Status, String>>,
    pub busy: Option<TvOp>,
    pub result: Option<Result<String, String>>,
    /// Canonical document hash the page last read; empty string means classic Home.
    /// None means the TV has not been read, so Apply is refused.
    pub seen_sha256: Option<String>,
}

pub struct Designer {
    pub editing: bool,
    pub editor: Option<Editor>,
    pub origin: Origin,
    pub saved: Vec<m::Saved>,
    pub load_errors: Vec<String>,
    dir: Option<PathBuf>,
    pub tab: Tab,
    pub grid: bool,
    pub guides: bool,
    pub adding: bool,
    /// Which overflow menu (`"tools"`, `"apply"`) is open.
    pub menu: Option<&'static str>,
    pub picker: Option<String>,
    /// Small UI selections that are not part of the document.
    pub picked: HashMap<String, String>,
    pub message: Option<(String, bool)>,
    pub drag: Option<Drag>,
    pub live_guides: Vec<m::Guide>,
    pub stage: Rc<Cell<Bounds<Pixels>>>,
    pub canvas_focus: Option<FocusHandle>,
    pub fields: HashMap<String, Entity<TextField>>,
    pub sliders: HashMap<String, Entity<gpui_base::slider::SliderState>>,
    pub slider_subs: Vec<gpui::Subscription>,
    pub previews: dc::PreviewCache,
    pub sky: Option<f32>,
    pub motion_scope: m::MotionScope,
    sample: (m::Sample, Option<Instant>),
    pub tv: TvState,
    /// The selected TV's launchable apps, for dock/app-list selection.
    pub apps: crate::designer_apps::DeviceApps,
    pub app_scroll: ScrollHandle,
    /// Opt-in isolated Android render proof; never used for Apply or design writes.
    pub render_probe: crate::designer_render_probe::State,
    pub probe_generation: u64,
}

impl Designer {
    pub fn new(dir: Option<PathBuf>) -> Self {
        let mut d = Self {
            editing: false,
            editor: None,
            origin: Origin::Unsaved,
            saved: Vec::new(),
            load_errors: Vec::new(),
            dir,
            tab: Tab::Widget,
            grid: false,
            guides: true,
            adding: false,
            menu: None,
            picker: None,
            picked: HashMap::new(),
            message: None,
            drag: None,
            live_guides: Vec::new(),
            stage: Rc::new(Cell::new(Bounds::default())),
            canvas_focus: None,
            fields: HashMap::new(),
            sliders: HashMap::new(),
            slider_subs: Vec::new(),
            previews: dc::PreviewCache::default(),
            sky: None,
            motion_scope: m::MotionScope::Theme,
            sample: (m::Sample::parse("2026-10-20", 10, 20), None),
            tv: TvState::default(),
            apps: crate::designer_apps::DeviceApps::default(),
            app_scroll: ScrollHandle::new(),
            render_probe: crate::designer_render_probe::State::default(),
            probe_generation: 0,
        };
        d.reload();
        d
    }
    pub fn reload(&mut self) {
        if let Some(dir) = &self.dir {
            let (saved, errors) = m::list_saved(dir);
            self.saved = saved;
            self.load_errors = errors;
        }
    }
    /// Local wall time for clocks and the sky, refreshed once a minute.
    pub fn sample(&mut self) -> m::Sample {
        self.refresh_sample();
        self.sample.0
    }
    /// The polling loop and rendering share this deadline. Two independent
    /// minute timers can redraw just before the sample expires and miss a tick.
    pub fn refresh_sample(&mut self) -> bool {
        if self
            .sample
            .1
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(60))
        {
            let (day, h, mi) = crate::tv_controls::local_day_hour_minute();
            self.sample = (m::Sample::parse(&day, h, mi), Some(Instant::now()));
            return true;
        }
        false
    }
    pub fn sky_hour(&mut self) -> f32 {
        let t = self.sample();
        self.sky.unwrap_or(t.hour as f32 + t.minute as f32 / 60.)
    }
    pub fn open_built_in(&mut self, id: &str) -> bool {
        let Some((_, json)) = design_home::BUILT_IN.iter().find(|(i, _)| *i == id) else {
            return false;
        };
        match Editor::from_json(json) {
            Ok(editor) => {
                self.start(editor, Origin::BuiltIn(id.into()));
                true
            }
            Err(e) => {
                self.message = Some((e, true));
                false
            }
        }
    }
    fn start(&mut self, editor: Editor, origin: Origin) {
        self.editor = Some(editor);
        self.origin = origin;
        self.editing = true;
        // Nothing is selected on open: show the design itself, not an empty widget pane.
        self.tab = Tab::Design;
        self.menu = None;
        self.adding = false;
        self.picker = None;
        self.drag = None;
        self.message = None;
        self.fields.clear();
        self.app_scroll.set_offset(point(px(0.), px(0.)));
    }
    /// True only when the document differs from the version it was opened or
    /// last saved as. An untouched template is not "edited". WP3's
    /// `designs_context_label` should use this (or `status_label`).
    pub fn dirty(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.dirty())
    }
    /// Honest persistence state for headers: "Template · not saved",
    /// "Edited · not saved", or the saved file's name.
    pub fn status_label(&self) -> String {
        match (&self.origin, self.dirty()) {
            (_, true) => "Edited · not saved".into(),
            (Origin::Saved(path), false) => format!(
                "Your design · {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            ),
            (_, false) => "Template · not saved".into(),
        }
    }
    pub fn origin_label(&self) -> String {
        self.status_label()
    }
    /// Save in place for your own designs; built-ins and imports become a new file.
    pub fn save(&mut self, copy: bool) -> Result<String, String> {
        let Some(editor) = self.editor.as_mut() else {
            return Err("Open a design first.".into());
        };
        let in_place = matches!(self.origin, Origin::Saved(_)) && !copy;
        if !in_place {
            let builtin = matches!(self.origin, Origin::BuiltIn(_));
            if builtin || copy {
                let name = editor.name();
                let name = if name.ends_with(" copy") {
                    name
                } else {
                    format!("{name} copy")
                };
                editor.rename(&name);
            }
        }
        let Some(dir) = self.dir.clone() else {
            editor.mark_saved();
            self.origin = Origin::Saved(PathBuf::from(format!("{}.json", editor.meta("id"))));
            return Ok("Saved for this session only (preview mode).".into());
        };
        let path = match (&self.origin, in_place) {
            (Origin::Saved(path), true) => path.clone(),
            _ => m::new_path(&dir, &editor.meta("id")),
        };
        m::write_atomic(&path, &editor.pretty_json())?;
        editor.mark_saved();
        self.origin = Origin::Saved(path.clone());
        self.reload();
        Ok(format!(
            "Saved to Your designs as {}.",
            path.file_name().unwrap_or_default().to_string_lossy()
        ))
    }
}

pub fn designs_dir() -> PathBuf {
    native::data().join("designs")
}

// ---------------------------------------------------------------- TV adapter

/// Integration point for TV writes. Runs `op` on a worker thread while holding
/// the live-controls mutation guard and sends the plain-language outcome.
/// After the backend merge this can be repointed to `agent_bridge::*_design_now`.
pub fn run_tv_op(
    runtime: &Runtime,
    op: TvOp,
    json: String,
    expected_sha256: Option<String>,
) -> Result<mpsc::Receiver<Result<String, String>>, String> {
    let (device, guard) = crate::tv_controls::begin_mutation(runtime)?;
    let (tx, rx) = mpsc::channel();
    let runtime = runtime.clone();
    std::thread::spawn(move || {
        let _guard = guard;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match op {
            TvOp::Apply => crate::designs_current::apply_design_v1(
                &runtime,
                &device,
                &json,
                expected_sha256.as_deref(),
            ),
            TvOp::Undo => crate::designs_current::undo_design_v1(&runtime, &device),
            TvOp::Classic => design_home::clear(&runtime, &device),
        }))
        .unwrap_or_else(|_| {
            Err("Something went wrong talking to the TV. Nothing else was changed.".into())
        });
        let _ = tx.send(result.map(|value| outcome(op, &value)));
    });
    Ok(rx)
}

fn outcome(op: TvOp, value: &Value) -> String {
    value["message"]
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| {
            match op {
                TvOp::Apply => "The design is on your TV. Undo is ready.",
                TvOp::Undo => "Your previous Home is back.",
                TvOp::Classic => "Your TV is back on the classic Home. Undo is ready.",
            }
            .into()
        })
}

/// The selected TV's id when it is connected and real (not demo).
pub(crate) fn live_device(app: &TvApp) -> Option<String> {
    let state = app.runtime.state();
    if app.runtime.access != runtime::DeviceAccess::Full || state.demo {
        return None;
    }
    state
        .selected_device
        .and_then(|i| state.devices.get(i))
        .filter(|tv| tv.state == "device")
        .map(|tv| tv.id.clone())
}

pub(crate) fn poll<T: Send + 'static>(
    cx: &mut Context<TvApp>,
    rx: mpsc::Receiver<T>,
    done: impl FnOnce(&mut TvApp, T, &mut Context<TvApp>) + 'static,
) {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            match rx.try_recv() {
                Ok(value) => {
                    let _ = this.update(cx, |app, cx| {
                        done(app, value, cx);
                        cx.notify();
                    });
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(_) => break,
            }
        }
    })
    .detach();
}

impl TvApp {
    /// Read the selected TV's design capability when the TV changes.
    pub(crate) fn designer_sync_status(&mut self, cx: &mut Context<Self>) {
        let device = live_device(self);
        if device == self.designer.tv.device
            && (self.designer.tv.status.is_some() || self.designer.tv.loading || device.is_none())
        {
            return;
        }
        self.designer.tv.device = device.clone();
        self.designer.tv.status = None;
        let Some(device) = device else {
            return;
        };
        self.designer.tv.loading = true;
        let (tx, rx) = mpsc::channel();
        let id = device.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(|| crate::designs_current::status_design_v1(&id))
                .unwrap_or_else(|_| Err("Could not read this TV's design support.".into()));
            let _ = tx.send(result);
        });
        poll(cx, rx, move |app, result, _| {
            if app.designer.tv.device.as_deref() == Some(device.as_str()) {
                app.designer.tv.loading = false;
                app.designer.tv.seen_sha256 = match &result {
                    Ok(status) => Some(
                        status
                            .document
                            .as_ref()
                            .map(crate::designs_current::document_sha256)
                            .unwrap_or_default(),
                    ),
                    Err(_) => None,
                };
                app.designer.tv.status = Some(result);
            }
        });
    }
    pub(crate) fn designer_refresh_status(&mut self, cx: &mut Context<Self>) {
        self.designer.tv.device = None;
        self.designer.tv.status = None;
        self.designer.tv.seen_sha256 = None;
        self.designer.tv.loading = false;
        self.designer_sync_status(cx);
    }

    /// Read the selected TV's launchable apps once per device for the app pickers.
    pub(crate) fn designer_sync_apps(&mut self, cx: &mut Context<Self>) {
        if self.runtime.state().demo {
            if self.designer.apps.device.as_deref() != Some("demo") {
                self.designer.apps = crate::designer_apps::DeviceApps {
                    device: Some("demo".into()),
                    loading: false,
                    loaded: true,
                    error: None,
                    apps: crate::designer_apps::sample(),
                };
            }
            return;
        }
        let device = live_device(self);
        if self.designer.apps.device == device {
            return;
        }
        self.designer.apps = crate::designer_apps::DeviceApps {
            device: device.clone(),
            ..Default::default()
        };
        let Some(device) = device else {
            return;
        };
        self.designer.apps.loading = true;
        let (tx, rx) = mpsc::channel();
        let id = device.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(|| crate::designer_apps::read(&id))
                .unwrap_or_else(|_| Err("Could not read this TV's apps.".into()));
            let _ = tx.send(result);
        });
        poll(cx, rx, move |app, result, _| {
            if app.designer.apps.device.as_deref() == Some(device.as_str()) {
                app.designer.apps.loading = false;
                app.designer.apps.loaded = true;
                match result {
                    Ok(apps) => app.designer.apps.apps = apps,
                    Err(error) => app.designer.apps.error = Some(error),
                }
            }
        });
    }
    pub(crate) fn designer_tv_op(
        &mut self,
        op: TvOp,
        json: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.designer.tv.busy.is_some() {
            return;
        }
        if op == TvOp::Apply {
            let json = json.clone().unwrap_or_default();
            let blocking: Vec<String> = serde_json::from_str::<Value>(&json)
                .map(|doc| m::validate(&doc))
                .unwrap_or_else(|e| {
                    vec![m::Issue {
                        level: m::Level::Error,
                        text: e.to_string(),
                    }]
                })
                .into_iter()
                .filter(|i| i.level == m::Level::Error)
                .map(|i| i.text)
                .collect();
            if let Some(first) = blocking.first() {
                self.designer.tv.result = Some(Err(format!("Fix this before applying: {first}")));
                cx.notify();
                return;
            }
        }
        let expected = if op == TvOp::Apply {
            if self.designer.tv.device.as_deref() != live_device(self).as_deref() {
                self.designer.tv.result = Some(Err(
                    "The selected TV changed since this page read it. Refresh before applying; nothing was changed."
                        .into(),
                ));
                cx.notify();
                return;
            }
            match self.designer.tv.seen_sha256.clone() {
                Some(hash) => Some(hash),
                None => {
                    self.designer.tv.result = Some(Err(
                        "Read the TV design before applying. Nothing was changed.".into(),
                    ));
                    cx.notify();
                    return;
                }
            }
        } else {
            None
        };
        match run_tv_op(&self.runtime, op, json.unwrap_or_default(), expected) {
            Ok(rx) => {
                self.designer.tv.busy = Some(op);
                self.designer.tv.result = None;
                poll(cx, rx, move |app, result, cx| {
                    app.designer.tv.busy = None;
                    app.designer.tv.result = Some(result);
                    app.designer_refresh_status(cx);
                    app.designs.current=None;
                    app.designs_refresh_current(cx);
                });
            }
            Err(error) => self.designer.tv.result = Some(Err(error)),
        }
        cx.notify();
    }

    // ---------------------------------------------------------------- files

    fn designer_import(&mut self, cx: &mut Context<Self>) { self.designs_import(cx); }
    fn designer_export(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.designer.editor.as_ref() else {
            return;
        };
        let json = editor.pretty_json();
        let name = format!(
            "{}.design.json",
            if editor.meta("id").is_empty() {
                "design".into()
            } else {
                editor.meta("id")
            }
        );
        let receiver = cx.prompt_for_new_path(&native::data(), Some(&name));
        cx.spawn(async move |view, cx| {
            let result = receiver.await;
            let _ = view.update(cx, |this, cx| {
                match result {
                    Ok(Ok(Some(path))) => {
                        this.designer.message = Some(match m::write_atomic(&path, &json) {
                            Ok(()) => (
                                format!(
                                    "Exported {}.",
                                    path.file_name().unwrap_or_default().to_string_lossy()
                                ),
                                false,
                            ),
                            Err(e) => (e, true),
                        })
                    }
                    Ok(Ok(None)) => {}
                    _ => {
                        this.designer.message =
                            Some(("Could not open the save dialog. Try again.".into(), true))
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(crate) fn designer_save(&mut self, copy: bool, cx: &mut Context<Self>) {
        self.designer.message = Some(match self.designer.save(copy) {
            Ok(text) => (text, false),
            Err(text) => (text, true),
        });
        cx.notify();
    }

    // ---------------------------------------------------------------- editing helpers

    pub(crate) fn designer_edit(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Editor)) {
        if let Some(editor) = self.designer.editor.as_mut() {
            f(editor);
        }
        cx.notify();
        self.designer_probe_debounced(cx);
    }

    /// Debounce the opt-in Android render after an edit or drag release. The local handles stay
    /// live; a frame only replaces the stage after it is tagged with this exact draft revision.
    fn designer_probe_debounced(&mut self, cx: &mut Context<Self>) {
        if !self.designer.render_probe.enabled
            || self.designer.render_probe.pending
            || self.designer.drag.is_some()
        {
            return;
        }
        self.designer.probe_generation = self.designer.probe_generation.wrapping_add(1);
        let generation = self.designer.probe_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let _ = this.update(cx, |app, cx| {
                if app.designer.probe_generation == generation
                    && !app.designer.render_probe.pending
                    && app.designer.drag.is_none()
                {
                    app.designer_render_probe(cx);
                }
            });
        })
        .detach();
    }

    /// Explicitly request one isolated render through the TV's debug receiver. This is a proof
    /// path: it never saves/applies `remotif_design` and never takes over the TV foreground.
    pub(crate) fn designer_render_probe(&mut self, cx: &mut Context<Self>) {
        if self.designer.render_probe.pending || self.designer.tv.busy.is_some() {
            return;
        }
        let Some(device) = live_device(self) else {
            self.designer.render_probe.error =
                Some("Connect a TV before requesting an isolated render.".into());
            cx.notify();
            return;
        };
        let Some(editor) = self.designer.editor.as_ref() else {
            return;
        };
        let document = editor.doc().clone();
        let surface = editor.surface.clone();
        let revision = crate::designs_current::document_sha256(&document);
        self.designer.render_probe.enabled = true;
        self.designer.render_probe.pending = true;
        self.designer.render_probe.error = None;
        self.designer.render_probe.last_request = crate::agent_inbox::now();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::designer_render_probe::request(
                &device,
                &document,
                &revision,
                &surface,
                1920,
                1080,
            ));
        });
        poll(cx, rx, move |app, result, cx| {
            app.designer.render_probe.pending = false;
            match result {
                Ok(frame) => {
                    let current = app
                        .designer
                        .editor
                        .as_ref()
                        .map(|editor| crate::designs_current::document_sha256(editor.doc()));
                    let stale = current.as_deref() != Some(frame.revision.as_str());
                    app.designer.render_probe.frame = Some(frame);
                    // An edit may have arrived while the frame was rendering. The old frame is
                    // never shown for the new revision; request the newest draft after settling.
                    if stale {
                        app.designer_probe_debounced(cx);
                    }
                }
                Err(error) => app.designer.render_probe.error = Some(error),
            }
            cx.notify();
        });
        cx.notify();
    }
    /// Open the Designer, optionally with a built-in design (`"id"`) or a saved one (`"saved:N"`).
    pub(crate) fn designer_open(
        &mut self,
        design: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = design.strip_prefix("saved:").and_then(|n| n.parse::<usize>().ok()) {
            if let Some(saved) = self.designer.saved.get(index) {
                let doc = saved.doc.clone();
                let name = doc["meta"]["name"].as_str().unwrap_or("Saved design").to_owned();
                self.designs_select(design.into(), name, doc, cx);
            }
        } else if !design.is_empty() {
            if let Some((_,doc)) = dc::built_in_documents().iter().find(|(id,_)| *id == design) {
                let doc = doc.clone();
                let name = doc["meta"]["name"].as_str().unwrap_or("Design").to_owned();
                self.designs_select(design.into(), name, doc, cx);
            }
        } else {
            self.designs.library = true;
        }
        if self.studio.page != studio::Page::Designer {
            self.go(studio::Page::Designer, window, cx);
        }
        cx.notify();
    }

    /// Persistent scratch value for add/rename forms, rendered by Kit Input.
    /// Document-bound inputs use kit_controls::ValueInput directly.
    pub(crate) fn designer_field(
        &mut self,
        key: String,
        value: String,
        placeholder: &'static str,
        _window: &Window,
        cx: &mut Context<Self>,
        apply: impl Fn(&mut TvApp, &str, &mut Context<TvApp>) + 'static,
    ) -> Entity<TextField> {
        if let Some(field) = self.designer.fields.get(&key).cloned() {
            return field;
        }
        let field = cx.new(|cx| {
            let mut f = TextField::new(cx).with_placeholder(placeholder);
            f.set_content(value, cx);
            f
        });
        cx.subscribe(&field, move |this, field, event: &FieldEvent, cx| {
            if let FieldEvent::Changed(_) = event {
                let text = field.read(cx).content().to_string();
                apply(this, &text, cx);
                cx.notify();
            }
        })
        .detach();
        self.designer.fields.insert(key, field.clone());
        field
    }

    // ---------------------------------------------------------------- canvas interaction

    fn designer_units(&self, position: Point<Pixels>) -> (f32, f32) {
        let b = self.designer.stage.get();
        let s = f32::from(b.size.width).max(1.) / m::CANVAS_W as f32;
        (
            f32::from(position.x - b.origin.x) / s,
            f32::from(position.y - b.origin.y) / s,
        )
    }
    /// Which resize handle of the selection sits under a point, if any.
    fn designer_handle_at(&self, position: Point<Pixels>) -> Option<Handle> {
        let editor = self.designer.editor.as_ref()?;
        let w = editor.selected_widget()?;
        if w["locked"].as_bool() == Some(true) {
            return None;
        }
        let r = Rect::of(w);
        let b = self.designer.stage.get();
        let s = f32::from(b.size.width) / m::CANVAS_W as f32;
        Handle::ALL.into_iter().find(|h| {
            let (ax, ay) = h.anchor();
            let hx = f32::from(b.origin.x) + (r.x as f32 + ax * r.w as f32) * s;
            let hy = f32::from(b.origin.y) + (r.y as f32 + ay * r.h as f32) * s;
            (f32::from(position.x) - hx).abs() <= 7. && (f32::from(position.y) - hy).abs() <= 7.
        })
    }
    pub(crate) fn designer_mouse_down(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.designer.adding = false;
        let handle = self.designer_handle_at(position);
        let (x, y) = self.designer_units(position);
        let Some(editor) = self.designer.editor.as_mut() else {
            return;
        };
        let (id, mode) = match handle {
            Some(h) => (editor.selected.clone(), DragMode::Resize(h)),
            None => (editor.hit_test(x, y), DragMode::Move),
        };
        editor.select(id.clone());
        self.designer.drag = id.and_then(|id| {
            let w = editor.widget(&id)?;
            (w["locked"].as_bool() != Some(true)).then(|| Drag {
                rect: Rect::of(w),
                id,
                mode,
                start: position,
                moved: false,
            })
        });
        if self.designer.drag.is_some() {
            editor.begin_gesture();
        }
        let selected = editor.selected.is_some();
        if !selected {
            self.designer.tab = Tab::Design;
        } else if self.designer.tab != Tab::Layers {
            self.designer.tab = Tab::Widget;
        }
        self.designer.menu = None;
        self.reveal_inspector();
        cx.notify();
    }
    pub(crate) fn designer_mouse_move(
        &mut self,
        position: Point<Pixels>,
        shift: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(mut drag) = self.designer.drag.clone() else {
            return;
        };
        let b = self.designer.stage.get();
        let s = f32::from(b.size.width).max(1.) / m::CANVAS_W as f32;
        let mut dx = (f32::from(position.x - drag.start.x) / s).round() as i32;
        let mut dy = (f32::from(position.y - drag.start.y) / s).round() as i32;
        if !drag.moved && dx.abs() < 2 && dy.abs() < 2 {
            return;
        }
        drag.moved = true;
        let guides_on = self.designer.guides;
        let Some(editor) = self.designer.editor.as_mut() else {
            return;
        };
        let snap_on = editor.snap;
        let snap = |v: i32| {
            if snap_on {
                ((v as f32 / m::GRID as f32).round() as i32) * m::GRID
            } else {
                v
            }
        };
        let rect = match drag.mode {
            DragMode::Move => {
                if shift {
                    if dx.abs() >= dy.abs() { dy = 0 } else { dx = 0 }
                }
                let raw = Rect {
                    x: drag.rect.x + dx,
                    y: drag.rect.y + dy,
                    ..drag.rect
                };
                let (ax, ay, guides) = if guides_on {
                    let others: Vec<Rect> = editor
                        .widgets()
                        .iter()
                        .filter(|w| {
                            w["id"].as_str() != Some(drag.id.as_str())
                                && w["visible"].as_bool() != Some(false)
                        })
                        .map(Rect::of)
                        .collect();
                    m::align_snap(raw, &others, (6. / s).round().max(2.) as i32)
                } else {
                    (None, None, Vec::new())
                };
                self.designer.live_guides = guides;
                Rect {
                    x: if shift && dx == 0 {
                        drag.rect.x
                    } else {
                        ax.unwrap_or_else(|| snap(raw.x))
                    },
                    y: if shift && dy == 0 {
                        drag.rect.y
                    } else {
                        ay.unwrap_or_else(|| snap(raw.y))
                    },
                    ..raw
                }
            }
            DragMode::Resize(h) => m::resize_rect(drag.rect, h, dx, dy, shift, snap_on),
        };
        editor.set_rect(&drag.id, rect, None);
        self.designer.drag = Some(drag);
        cx.notify();
    }
    pub(crate) fn designer_mouse_up(&mut self, cx: &mut Context<Self>) {
        if self.designer.drag.take().is_some()
            && let Some(editor) = self.designer.editor.as_mut()
        {
            editor.end_gesture();
        }
        self.designer.live_guides.clear();
        cx.notify();
        self.designer_probe_debounced(cx);
    }
    /// Canvas keyboard: arrows nudge (Shift ×10), Delete, Ctrl/Cmd+D, Z, Shift+Z, Y, S and Esc.
    pub(crate) fn designer_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let k = &event.keystroke;
        let cmd = k.modifiers.secondary(cx);
        let step = if k.modifiers.shift { 10 } else { 1 };
        let Some(editor) = self.designer.editor.as_mut() else {
            return false;
        };
        let handled = match k.key.as_str() {
            "left" => editor.nudge(-step, 0) || true,
            "right" => editor.nudge(step, 0) || true,
            "up" => editor.nudge(0, -step) || true,
            "down" => editor.nudge(0, step) || true,
            "delete" | "backspace" => {
                if let Some(id) = editor.selected.clone() {
                    editor.delete(&id);
                }
                true
            }
            "escape" => {
                if editor.selected.is_none() && !self.designer.adding {
                    return false;
                }
                editor.select(None);
                self.designer.adding = false;
                self.designer.tab = Tab::Design;
                self.reveal_inspector();
                true
            }
            "d" if cmd => {
                if let Some(id) = editor.selected.clone() {
                    editor.duplicate(&id);
                }
                true
            }
            "z" if cmd && k.modifiers.shift => editor.redo() || true,
            "z" if cmd => editor.undo() || true,
            "y" if cmd => editor.redo() || true,
            "s" if cmd => {
                self.designer_save(k.modifiers.shift, cx);
                true
            }
            _ => false,
        };
        if handled {
            cx.notify();
        }
        handled
    }

    // ---------------------------------------------------------------- page

    pub(crate) fn designer_page(
        &mut self,
        frame: shell::Frame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.designer_sync_status(cx);
        self.designer_sync_apps(cx);
        if self.designer.canvas_focus.is_none() {
            self.designer.canvas_focus = Some(cx.focus_handle().tab_stop(true));
        }
        let page = if self.designer.editing && self.designer.editor.is_some() {
            self.designer_editor_view(frame, window, cx)
        } else {
            self.designer_gallery(frame, cx)
        };
        // Stable page root across the gallery and editor views.
        div()
            .debug_selector(|| "designer-page".into())
            .h_full()
            .min_h_0()
            .child(page)
            .into_any_element()
    }

    fn designer_gallery(&mut self, frame: shell::Frame, cx: &mut Context<Self>) -> AnyElement {
        let t = self.designer.sample();
        let sky = self.designer.sky_hour();
        let cols = if frame.work >= 1100. { 3. } else { 2. };
        let card_w = ((frame.work - 16. * (cols - 1.) - 12.) / cols)
            .floor()
            .max(220.);
        let thumb_w = card_w - 2.;
        let can_apply = self.designer_can_apply();
        let card = |id: String, doc: &Value, open: String, cx: &mut Context<Self>| {
            let name = doc["meta"]["name"]
                .as_str()
                .unwrap_or("Untitled design")
                .to_string();
            let inspiration = doc["meta"]["inspiration"]
                .as_str()
                .unwrap_or("")
                .to_string();
            let description = doc["meta"]["description"]
                .as_str()
                .unwrap_or("")
                .to_string();
            let scene = dc::Scene {
                doc,
                surface: "home",
                width: thumb_w,
                t,
                sky_hour: sky,
                labels: false,
            };
            let preview = self
                .designer
                .previews
                .stage(format!("gallery-{id}"), &scene, cx);
            let apply = open.clone();
            let open_edit = open.clone();
            ui::card()
                .debug_selector({
                    let id = id.clone();
                    move || format!("designer-card-{id}")
                })
                .w(px(card_w))
                .flex_shrink_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(div().rounded_t(px(RADIUS)).overflow_hidden().child(preview))
                .child(
                    div()
                        .p(px(14.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(ui::title(name))
                        .when(!inspiration.is_empty(), |d| {
                            d.child(ui::meta(inspiration).line_clamp(1))
                        })
                        .child(ui::body(description).line_clamp(3).h(px(60.)))
                        .child(
                            div()
                                .pt(px(6.))
                                .flex()
                                .gap(px(8.))
                                .child(
                                    observed_control(c::control(
                                        SharedString::from(format!("designer-edit-{id}")),
                                        "Edit",
                                        Kind::Primary,
                                        true,
                                    ), format!("designer-edit-{id}"))
                                    .debug_selector({
                                        let id = id.clone();
                                        move || format!("designer-edit-{id}")
                                    })
                                    .on_click(cx.listener(
                                        move |this, _, window, cx| {
                                            this.designer_open(&open_edit, window, cx)
                                        },
                                    )),
                                )
                                .child(
                                    c::control(
                                        SharedString::from(format!("designer-apply-{id}")),
                                        "Apply to TV",
                                        Kind::Secondary,
                                        can_apply,
                                    )
                                    .debug_selector({
                                        let id = id.clone();
                                        move || format!("designer-apply-{id}")
                                    })
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            if this.designer_can_apply() {
                                                let doc = if let Some(index) =
                                                    apply.strip_prefix("saved:")
                                                {
                                                    index
                                                        .parse::<usize>()
                                                        .ok()
                                                        .and_then(|i| this.designer.saved.get(i))
                                                        .map(|s| &s.doc)
                                                } else {
                                                    dc::built_in_documents()
                                                        .iter()
                                                        .find(|(id, _)| id == &apply)
                                                        .map(|(_, doc)| doc)
                                                };
                                                let Some(json) = doc.and_then(|doc| {
                                                    serde_json::to_string(doc).ok()
                                                }) else {
                                                    return;
                                                };
                                                this.designer_tv_op(TvOp::Apply, Some(json), cx);
                                            }
                                        },
                                    )),
                                ),
                        ),
                )
        };
        let built = dc::built_in_documents();
        let builtin_cards: Vec<_> = built
            .iter()
            .map(|(id, doc)| card(id.clone(), doc, id.clone(), cx))
            .collect();
        let saved_cards: Vec<_> = self
            .designer
            .saved
            .iter()
            .enumerate()
            .map(|(i, saved)| card(format!("saved-{i}"), &saved.doc, format!("saved:{i}"), cx))
            .collect();
        div()
            .debug_selector(|| "designer-gallery".into())
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(16.))
            .child(ui::page_header(
                "Make it yours",
                "Designs & shaders",
                "Edit whole-Home designs, including Neon Glass shaders. These use classic Remotif Home. Preview before applying; exact Undo stays available.",
                frame.display,
                Some(
                    c::control("designer-import", "Import JSON…", Kind::Secondary, true)
                        .debug_selector(|| "designer-import".into())
                        .on_click(cx.listener(|this, _, _, cx| this.designer_import(cx)))
                        .into_any_element(),
                ),
            ))
            .children(self.designer_message_line())
            .child(
                div()
                    .id("designer-gallery-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(ui::label("Remotif designs"))
                    .child(div().flex().flex_wrap().gap(px(16.)).children(builtin_cards))
                    .child(div().pt(px(12.)).child(ui::label("Your designs")))
                    .when(saved_cards.is_empty(), |d| {
                        d.child(ui::card().child(ui::empty_state(
                            glyph::Palette,
                            "No designs of your own yet",
                            "Edit a Remotif design and choose Save. Your copy appears here.",
                            None,
                        )))
                    })
                    .child(div().flex().flex_wrap().gap(px(16.)).children(saved_cards))
                    .children(self.designer.load_errors.iter().map(|e| ui::meta(format!("Skipped {e}")).text_color(rgb(ERROR))))
                    .child(div().h(px(8.))),
            )
            .into_any_element()
    }

    fn designer_message_line(&self) -> Option<AnyElement> {
        self.designer.message.as_ref().map(|(text, error)| {
            div()
                .debug_selector(|| "designer-message".into())
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(ui::dot(if *error { ERROR } else { GREEN }))
                .child(ui::meta(text.clone()))
                .into_any_element()
        })
    }

    pub(crate) fn designer_can_apply(&self) -> bool {
        self.designer.tv.busy.is_none()
            && !self.runtime.state().busy
            && self.designer.tv.seen_sha256.is_some()
            && matches!(&self.designer.tv.status, Some(Ok(status)) if status.supported)
    }

    fn designer_editor_view(
        &mut self,
        frame: shell::Frame,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.runtime.state();
        let budget = self.body_budget(&state, frame);
        let narrow = frame.work < 640.;
        // The toolbar sheds width in stages so Save never clips: the status
        // label first, then "Save as copy" moves into the menu, then labels.
        let show_status = frame.work >= 820.;
        let copy_inline = frame.work >= 720.;
        let labels = frame.work >= 620.;
        let t = self.designer.sample();
        let sky = self.designer.sky_hour();
        let editor = self.designer.editor.as_ref().unwrap();
        let dirty = self.designer.dirty();
        let surface = editor.surface.clone();
        let has_screensaver = editor.has_surface("screensaver");
        let (can_undo, can_redo, snap) = (editor.can_undo(), editor.can_redo(), editor.snap);
        // Reserve bounded chrome before fitting the 16:9 stage. No minimum
        // canvas height may push Preview/Apply beyond the viewport.
        let tools_h=40.;
        let footer_h=52.;
        // Toolbar, stage area and apply bar with two 12 px gaps, plus 8 px air.
        let chrome=tools_h+footer_h+24.+8.;
        // Fit: min(work_w - 48, (work_h - chrome) * 16/9), centred below.
        let stage_h=(budget-chrome).max(1.);
        let stage_w=(frame.work-48.).min(stage_h*16./9.).floor().max(1.);
        let focus = self.designer.canvas_focus.clone().unwrap();
        let entity = cx.entity();
        let save_actions = div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        observed_control(c::control(
                            "designer-save",
                            "Save",
                            if dirty {
                                Kind::Primary
                            } else {
                                Kind::Secondary
                            },
                            true,
                        ), "designer-save")
                        .debug_selector(|| "designer-save".into())
                        .on_click(cx.listener(|this, _, _, cx| this.designer_save(false, cx))),
                    )
                    .when(copy_inline, |d| d.child(
                        c::control("designer-save-copy", "Save as copy", Kind::Secondary, true)
                            .debug_selector(|| "designer-save-copy".into())
                            .on_click(cx.listener(|this, _, _, cx| this.designer_save(true, cx))),
                    ));
        let surface_index = if surface == "home" { 0 } else { 1 };
        let entity2 = entity.clone();
        let surface_tab = |id: &'static str, label: &'static str, target: &'static str| {
            let entity = entity2.clone();
            c::tab(id, label, surface == target).on_click(move |_, _, cx| {
                entity.update(cx, |this, cx| {
                    this.designer_edit(cx, |e| {
                        if target == "screensaver" && !e.has_surface("screensaver") {
                            e.add_screensaver();
                        } else {
                            e.set_surface(target);
                        }
                    });
                })
            })
        };
        let _ = surface_index;
        let toolbar_menu = self.designer_menu(
            "tools",
            "designer-more",
            "More design actions",
            {
            let mut items: Vec<(&'static str, &'static str, bool, Rc<dyn Fn(&mut TvApp, &mut Context<TvApp>)>)> = vec![
                ("designer-revert", "Revert to saved", dirty, Rc::new(|this: &mut TvApp, cx: &mut Context<TvApp>| this.designer_edit(cx, |e| e.revert()))),
                ("designer-import-json", "Import JSON…", true, Rc::new(|this: &mut TvApp, cx: &mut Context<TvApp>| this.designer_import(cx))),
                ("designer-export", "Export JSON…", true, Rc::new(|this: &mut TvApp, cx: &mut Context<TvApp>| this.designer_export(cx))),
                (
                    "designer-guides",
                    if self.designer.guides { "Hide guides" } else { "Show guides" },
                    true,
                    Rc::new(|this: &mut TvApp, cx: &mut Context<TvApp>| {
                        this.designer.guides = !this.designer.guides;
                        cx.notify();
                    }),
                ),
            ];
            if !copy_inline {
                items.insert(0, ("designer-save-copy-menu", "Save as copy", true, Rc::new(|this: &mut TvApp, cx: &mut Context<TvApp>| this.designer_save(true, cx))));
            }
            items
            },
            Anchor::TopRight,
            cx,
        );
        let toolbar = div()
            .id("designer-tools")
            .debug_selector(|| "designer-tools".into())
            .flex_shrink_0()
            .h(px(tools_h))
            .min_h(px(tools_h))
            .overflow_hidden()
            .flex()
            .flex_nowrap()
            .items_center()
            .gap(px(8.))
            .child(c::tab_bar([
                surface_tab("designer-surface-home", "Home", "home"),
                surface_tab("designer-surface-screensaver", "Screensaver", "screensaver"),
            ]))
            .when(!has_screensaver && surface == "home" && !narrow, |d| {
                d.child(ui::meta("No screensaver yet"))
            })
            .child(
                c::control("designer-add", if labels { "Add widget" } else { "" }, Kind::Secondary, true)
                    .debug_selector(|| "designer-add".into())
                    .accessibility_label("Add widget")
                    .child(ui::icon(glyph::Plus))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.designer.adding = !this.designer.adding;
                        cx.notify();
                    })),
            )
            .child(div().w(px(1.)).h(px(20.)).flex_shrink_0().bg(rgb(pal().border)))
            .child(
                observed_control(
                    c::toolbar_button("designer-undo", glyph::Undo2, "Undo (Ctrl+Z)", false)
                        .disabled(!can_undo),
                    "designer-undo",
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.designer_edit(cx, |e| {
                        e.undo();
                    })
                })),
            )
            .child(
                observed_control(
                    c::toolbar_button("designer-redo", glyph::Redo, "Redo (Ctrl+Shift+Z)", false)
                        .disabled(!can_redo),
                    "designer-redo",
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.designer_edit(cx, |e| {
                        e.redo();
                    })
                })),
            )
            .child(div().w(px(1.)).h(px(20.)).flex_shrink_0().bg(rgb(pal().border)))
            .child(
                c::toolbar_button("designer-grid", glyph::LayoutGrid, "Show the 8-unit grid", self.designer.grid)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.designer.grid = !this.designer.grid;
                        cx.notify();
                    })),
            )
            .child(
                c::toolbar_button("designer-snap", glyph::Hash, "Snap positions and sizes to the grid", snap)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.designer_edit(cx, |e| e.snap = !e.snap)
                    })),
            )
            .child(div().flex_1().min_w_0())
            .when(show_status, |d| d.child(
                ui::meta(self.designer.origin_label())
                    .min_w_0().overflow_hidden().text_ellipsis().whitespace_nowrap(),
            ))
            .child(save_actions.flex_shrink_0())
            .child(toolbar_menu);
        let editor = self.designer.editor.as_ref().unwrap();
        let scene = dc::Scene {
            doc: editor.doc(),
            surface: &surface,
            width: stage_w,
            t,
            sky_hour: sky,
            labels: true,
        };
        let stage_view = self.designer.previews.stage("editor".into(), &scene, cx);
        let revision = crate::designs_current::document_sha256(editor.doc());
        let probe_frame = self.designer.render_probe.frame_for(&revision).cloned();
        let stage_picture = if let Some(frame) = probe_frame {
            img(frame.image)
                .size_full()
                .object_fit(ObjectFit::Fill)
                .into_any_element()
        } else {
            stage_view.into_any_element()
        };
        let overlay = self.designer_overlay(stage_w);
        let stage_cell = self.designer.stage.clone();
        let dragging = self.designer.drag.is_some();
        let painter = canvas(
            move |bounds, _, _| stage_cell.set(bounds),
            move |_, _, window, _| {
                if !dragging {
                    return;
                }
                let e = entity.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        e.update(cx, |this, cx| {
                            this.designer_mouse_move(event.position, event.modifiers.shift, cx)
                        });
                    }
                });
                let e = entity.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        e.update(cx, |this, cx| this.designer_mouse_up(cx));
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let focus_for_click = focus.clone();
        let stage = div()
            .id("designer-stage")
            .debug_selector(|| "designer-stage".into())
            .track_focus(&focus)
            .key_context("DesignerCanvas")
            .relative()
            .w(px(stage_w))
            .h(px(stage_w * 9. / 16.))
            .flex_shrink_0()
            .rounded(px(4.))
            .border(px(hairline()))
            .border_color(rgb(pal().border_strong))
            .overflow_hidden()
            .focus_visible(focus_ring)
            .cursor(if dragging {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::Arrow
            })
            .child(stage_picture)
            .child(overlay)
            .child(painter)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    focus_for_click.focus(window, cx);
                    theme::input_mode(false);
                    this.designer_mouse_down(event.position, cx);
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if this.designer_key(event, cx) {
                    cx.stop_propagation();
                }
            }))
            .when(self.designer.adding, |d| {
                d.child(self.designer_add_picker(stage_w, cx))
            });
        let _ = window;
        div()
            .debug_selector(|| "designer-editor".into())
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .gap(px(12.))
            .child(toolbar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(stage),
            )
            .child(self.designer_apply_bar(cx))
            .into_any_element()
    }

    /// Grid, safe margins, alignment guides, selection outline, handles and readout.
    fn designer_overlay(&self, stage_w: f32) -> Div {
        let s = stage_w / m::CANVAS_W as f32;
        let u = |v: i32| px(v as f32 * s);
        let editor = self.designer.editor.as_ref().unwrap();
        let mut o = div().absolute().inset_0();
        if self.designer.grid {
            let step = m::GRID * if s < 0.5 { 4 } else { 2 };
            let line = alpha(WHITE, 0.07);
            o = o.child(
                canvas(
                    |_, _, _| (),
                    move |b, _, window, _| {
                        let mut x = 0;
                        while x <= m::CANVAS_W {
                            let major = x % (m::GRID * 12) == 0;
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(b.origin.x + px(x as f32 * s), b.origin.y),
                                    size(px(1.), b.size.height),
                                ),
                                if major { alpha(WHITE, 0.13) } else { line },
                            ));
                            x += step;
                        }
                        let mut y = 0;
                        while y <= m::CANVAS_H {
                            let major = y % (m::GRID * 12) == 0;
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(b.origin.x, b.origin.y + px(y as f32 * s)),
                                    size(b.size.width, px(1.)),
                                ),
                                if major { alpha(WHITE, 0.13) } else { line },
                            ));
                            y += step;
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
        }
        if self.designer.guides {
            o = o.child(
                div()
                    .absolute()
                    .left(u(m::SAFE))
                    .top(u(m::SAFE))
                    .right(u(m::SAFE))
                    .bottom(u(m::SAFE))
                    .border(px(1.))
                    .border_dashed()
                    .border_color(alpha(0x7FD3FF, 0.35)),
            );
        }
        for g in &self.designer.live_guides {
            o = o.child(match g {
                m::Guide::V(x) => div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(u(*x))
                    .w(px(1.))
                    .bg(rgb(0xFF4FA3)),
                m::Guide::H(y) => div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(u(*y))
                    .h(px(1.))
                    .bg(rgb(0xFF4FA3)),
            });
        }
        if let Some(w) = editor.selected_widget() {
            let r = Rect::of(w);
            let locked = w["locked"].as_bool() == Some(true);
            let ink = if locked { rgb(pal().text_2) } else { rgb(ACCENT) };
            o = o.child(
                div()
                    .absolute()
                    .left(u(r.x))
                    .top(u(r.y))
                    .w(u(r.w))
                    .h(u(r.h))
                    .border(px(1.5))
                    .border_color(ink),
            );
            if !locked {
                for h in Handle::ALL {
                    let (ax, ay) = h.anchor();
                    let cx = r.x as f32 + ax * r.w as f32;
                    let cy = r.y as f32 + ay * r.h as f32;
                    o = o.child(
                        div()
                            .debug_selector(move || format!("designer-handle-{}", h.name()))
                            .absolute()
                            .left(px(cx * s - 4.))
                            .top(px(cy * s - 4.))
                            .size(px(8.))
                            .rounded(px(2.))
                            .bg(rgb(WHITE))
                            .border(px(1.5))
                            .border_color(ink),
                    );
                }
            }
            let name = w["type"]
                .as_str()
                .map(|ty| widget_title(ty, w["id"].as_str().unwrap_or("")))
                .unwrap_or_default();
            let label = match self.designer.drag.as_ref().filter(|d| d.moved) {
                Some(_) => format!("{name} · {}, {} · {}×{}", r.x, r.y, r.w, r.h),
                None => format!("{name}{}", if locked { " · locked" } else { "" }),
            };
            let above = r.y as f32 * s > 26.;
            o = o.child(
                div()
                    .debug_selector(|| "designer-readout".into())
                    .absolute()
                    .left(px((r.x as f32 * s).clamp(0., (stage_w - 220.).max(0.))))
                    .top(if above {
                        px(r.y as f32 * s - 24.)
                    } else {
                        px((r.bottom() as f32 * s + 6.).min(stage_w * 9. / 16. - 22.))
                    })
                    .px(px(6.))
                    .h(px(18.))
                    .rounded(px(4.))
                    .bg(ink)
                    .flex()
                    .items_center()
                    .text_size(px(11.))
                    .line_height(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ON_PRIMARY))
                    .whitespace_nowrap()
                    .child(label),
            );
        }
        o
    }

    fn designer_add_picker(&self, stage_w: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let groups = m::picker_groups();
        div()
            .id("designer-add-picker")
            .debug_selector(|| "designer-add-picker".into())
            .absolute()
            .top(px(8.))
            .left(px(8.))
            .w(px((stage_w - 16.).min(560.)))
            .max_h(px(stage_w * 9. / 16. - 16.))
            .overflow_y_scroll()
            .p(px(12.))
            .rounded(px(RADIUS))
            .bg(crate::window_effects::surface(pal().surface_1))
            .border(px(hairline()))
            .border_color(rgb(pal().border_strong))
            .shadow(vec![BoxShadow {
                color: alpha(0x000000, 0.5),
                offset: point(px(0.), px(8.)),
                blur_radius: px(24.),
                spread_radius: px(0.),
                inset: false,
            }])
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(ui::title("Add a widget"))
                    .child(ui::meta("Placed in the first free spot")),
            )
            .children(groups.into_iter().map(|group| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(ui::field_label(group.title))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(6.))
                            .children(group.specs.into_iter().map(|spec| {
                                let ty = spec.type_name.clone();
                                let title = spec.title.clone();
                                c::control(
                                    SharedString::from(format!("designer-add-{ty}")),
                                    title,
                                    Kind::Secondary,
                                    true,
                                )
                                .debug_selector({
                                    let ty = ty.clone();
                                    move || format!("designer-add-{ty}")
                                })
                                .h(px(28.))
                                .min_h(px(28.))
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.designer.adding = false;
                                        this.designer.tab = Tab::Widget;
                                        let ty = ty.clone();
                                        this.designer_edit(cx, move |e| {
                                            e.add_widget(&ty);
                                        });
                                    },
                                ))
                            })),
                    )
            }))
    }

    fn designer_apply_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tv = &self.designer.tv;
        let state = self.runtime.state();
        let device = live_device(self);
        let (line, tone, supported, can_undo, _active) = match (&device, &tv.status) {
            _ if tv.busy.is_some() => (
                tv.busy.unwrap().busy_text().to_string(),
                ACCENT,
                false,
                false,
                false,
            ),
            (None, _) if state.demo => (
                "Preview mode: connect a real TV to apply designs.".to_string(),
                pal().text_3,
                false,
                false,
                false,
            ),
            (None, _) => (
                "Connect a TV to apply this design.".to_string(),
                pal().text_3,
                false,
                false,
                false,
            ),
            (Some(_), None) => (
                "Checking this TV's Remotif Home…".to_string(),
                pal().text_3,
                false,
                false,
                false,
            ),
            (Some(_), Some(Err(e))) => (
                format!("Couldn't read this TV's design support: {e}"),
                ERROR,
                false,
                false,
                false,
            ),
            (Some(_), Some(Ok(st))) => match st.launcher_version {
                None => (
                    "Remotif Home isn't installed on this TV. Install it to use designs."
                        .to_string(),
                    ERROR,
                    false,
                    false,
                    false,
                ),
                Some(v) if !st.supported || v < design_home::MIN_LAUNCHER_VERSION => (
                    format!(
                        "This TV runs Remotif Home {v}. Designs need version {}.",
                        design_home::MIN_LAUNCHER_VERSION
                    ),
                    ERROR,
                    false,
                    st.can_undo,
                    false,
                ),
                Some(v) => {
                    let active = st
                        .active
                        .as_ref()
                        .and_then(|m| m["name"].as_str())
                        .map(String::from);
                    (
                        match &active {
                            Some(name) => format!("Stored Home design: {name}"),
                            None => format!("Remotif Home {v} · no stored Home design"),
                        },
                        GREEN,
                        true,
                        st.can_undo,
                        active.is_some(),
                    )
                }
            },
        };
        let busy = tv.busy.is_some() || state.busy;
        let issues = self
            .designer
            .editor
            .as_ref()
            .map(|e| e.validate())
            .unwrap_or_default();
        let errors = issues.iter().filter(|i| i.level == m::Level::Error).count();
        let selected_name=self.designer.editor.as_ref().map(|e|e.name()).unwrap_or_else(||"this design".into());
        let foreground=self.designs.current.as_ref().filter(|c|c.is_foreground&&Some(c.device.as_str())==device.as_deref());
        let actual_line=if tv.busy.is_some(){line.clone()}else if device.is_none(){line.clone()}else if let Some(current)=foreground{format!("On TV: {}",current.name)}else{"Current TV display not verified".into()};
        let actual_tone=if tv.busy.is_some(){ACCENT}else if foreground.is_some(){GREEN}else{pal().text_3};
        let scope=format!("Apply opens {selected_name} on {} and replaces its stored Home design. Exact Undo restores the saved state. Preview leaves the TV unchanged.",self.tv_name(&state));
        let detail=match &tv.result {
            Some(Ok(text))=>text.clone(),
            Some(Err(text))=>text.clone(),
            None if errors>0=>format!("{errors} problems to fix before applying · see Design"),
            None if !supported=>line.clone(),
            None=>scope.clone(),
        };
        let details=format!("{detail}\n{scope}\n{line}");
        let failed=matches!(&tv.result,Some(Err(_)))||errors>0;
        let status_text=match &tv.result {
            Some(Ok(text))|Some(Err(text))=>text.clone(),
            None if errors>0=>format!("{errors} problems to fix before applying · see Design"),
            None=>actual_line,
        };
        let status_tone=if failed{ERROR}else{actual_tone};
        let _=tone;
        let probe_revision=self.designer.editor.as_ref().map(|e|crate::designs_current::document_sha256(e.doc())).unwrap_or_default();
        let probe_status=self.designer.render_probe.status(&probe_revision);
        let status_text=if self.designer.render_probe.enabled {format!("{status_text} · {probe_status}")}else{status_text};
        let can_apply_now=supported&&!busy&&errors==0&&self.designs.previewed.as_ref()==self.designer.editor.as_ref().map(|e|e.doc());
        let menu=self.designer_menu("apply","designer-apply-more","More apply actions",vec![
            ("designer-undo-apply","Undo last apply",can_undo&&!busy,Rc::new(move|this:&mut TvApp,cx:&mut Context<TvApp>|{if can_undo{this.designer_tv_op(TvOp::Undo,None,cx);}})),
        ],Anchor::BottomRight,cx);
        div()
            .id("designer-apply-bar")
            .debug_selector(|| "designer-apply-bar".into())
            .flex_shrink_0()
            .h(px(52.)).min_h(px(52.))
            .px(px(12.))
            .flex().items_center().gap(px(12.))
            .rounded(px(10.))
            .border(px(hairline())).border_color(rgb(pal().border))
            .bg(crate::window_effects::surface(pal().surface_1))
            .child(div().flex_1().min_w_0().flex().items_center().gap(px(8.))
                .child(ui::dot(status_tone))
                .child(div().id("designer-apply-detail").min_w_0().flex_1().truncate()
                    .text_size(px(13.)).line_height(px(20.)).text_color(rgb(if failed{ERROR}else{pal().text_1}))
                    .debug_selector(||"designer-tv-status".into())
                    .tooltip(move|_,cx|chrome::Tooltip::view(details.clone(),None,cx))
                    .child(status_text)))
            .child(div().flex().flex_shrink_0().items_center().gap(px(8.))
                .child(c::control("designer-render-probe",if self.designer.render_probe.pending{"Rendering…"}else{"TV render"},Kind::Secondary,supported&&!busy&&errors==0)
                    .debug_selector(||"designer-render-probe".into()).min_h(px(28.)).h(px(28.)).flex_shrink_0()
                    .on_click(cx.listener(|this,_,_,cx|this.designer_render_probe(cx))))
                .child(c::control("designs-preview","Preview",Kind::Secondary,supported&&!busy&&errors==0)
                    .debug_selector(||"designs-preview".into()).min_h(px(28.)).h(px(28.)).flex_shrink_0()
                    .on_click(cx.listener(|this,_,_,cx|this.designs_preview(cx))))
                .child(c::control("designer-apply",if tv.busy==Some(TvOp::Apply){"Applying…"}else{"Apply to TV…"},Kind::Primary,can_apply_now)
                    .debug_selector(||"designer-apply".into()).min_h(px(28.)).h(px(28.)).flex_shrink_0()
                    .on_click(cx.listener(|this,_,_,cx|{
                        if this.designer_can_apply()&&this.designs.previewed.as_ref()==this.designer.editor.as_ref().map(|e|e.doc()){
                            let json=this.designer.editor.as_ref().map(|e|e.compact_json());
                            this.designer_tv_op(TvOp::Apply,json,cx);
                        }
                    })))
                .child(menu))
    }

    /// A `…` overflow menu. Items are `(id, label, enabled, handler)`; choosing
    /// one closes the menu and runs the handler.
    #[allow(clippy::type_complexity)]
    fn designer_menu(
        &self,
        key: &'static str,
        id: &'static str,
        label: &'static str,
        items: Vec<(&'static str, &'static str, bool, Rc<dyn Fn(&mut TvApp, &mut Context<TvApp>)>)>,
        anchor: Anchor,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.designer.menu == Some(key);
        let app = cx.entity().downgrade();
        let list = div().flex().flex_col().gap(px(2.)).children(items.into_iter().map(|(item_id, text, enabled, run)| {
            c::control(item_id, text, Kind::Ghost, enabled)
                .debug_selector(move || item_id.into())
                .w_full()
                .justify_start()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.designer.menu = None;
                    if enabled {
                        run(this, cx);
                    }
                    cx.notify();
                }))
        }));
        gpui_component::popover::Popover::new(SharedString::from(format!("{id}-popover")))
            .anchor(anchor)
            .open(open)
            .on_open_change(move |next, _, cx| {
                let _ = app.update(cx, |this, cx| {
                    this.designer.menu = (*next).then_some(key);
                    cx.notify();
                });
            })
            .trigger(
                gpui_component::button::Button::new(id)
                    .accessibility_label(label)
                    .debug_selector(move || id.into())
                    .w(px(28.))
                    .h(px(28.))
                    .p_0()
                    .rounded(px(6.))
                    .bg(crate::window_effects::surface(pal().surface_2))
                    .border_color(rgb(pal().surface_2))
                    .child(ui::icon(glyph::Ellipsis).text_color(rgb(pal().text_2))),
            )
            .w(px(200.))
            .child(list)
            .into_any_element()
    }

    pub(crate) fn designer_actions(
        &self,
        d: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        d.on_action(cx.listener(|this, action: &DesignerOpen, window, cx| {
            this.designer_open(&action.design, window, cx)
        }))
        .on_action(cx.listener(|this, action: &CopyWidgetLocation, _, cx| {
            let id = action.id.clone();
            let location = action.location.clone();
            this.designer_edit(cx, move |editor| {
                let key = format!("widget-location:{id}");
                editor.set_prop(&id, "location", Some(location), Some(&key));
            });
        }))
        .on_action(cx.listener(|this, action: &ClearWidgetLocation, _, cx| {
            let id = action.id.clone();
            this.designer_edit(cx, move |editor| {
                let key = format!("widget-location:{id}");
                editor.set_prop(&id, "location", None, Some(&key));
            });
        }))
    }
}

/// Friendly selection label: the widget type's title, plus its id when the
/// id isn't just the type ("Clock", "Clock · clock2").
fn widget_title(ty: &str, id: &str) -> String {
    let name = m::spec(ty).map(|s| s.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| ty.to_string());
    if id.is_empty() || id == ty { name } else { format!("{name} · {id}") }
}

/// Open the Designer, with a built-in design id or `saved:N` preselected (empty: gallery).
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = remotif, no_json)]
pub struct DesignerOpen {
    pub design: String,
}

/// Copy the design/TV weather place into one widget's `props.location`.
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = remotif, no_json)]
pub struct CopyWidgetLocation {
    pub id: String,
    pub location: serde_json::Value,
}

/// Remove one widget's `props.location`, returning it to the design/TV place.
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = remotif, no_json)]
pub struct ClearWidgetLocation {
    pub id: String,
}

#[cfg(test)]
mod tests {
    use super::{DesignerOpen, Rect, m};
    use crate::{TvApp, actions::DemoFound, theme};
    use gpui::{
        Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point,
        px, size,
    };

    fn rect(cx: &mut VisualTestContext, view: &Entity<TvApp>, id: &str) -> Option<Rect> {
        cx.update(|_, cx| {
            view.read(cx)
                .designer
                .editor
                .as_ref()
                .and_then(|e| e.widget(id).map(Rect::of))
        })
    }
    fn selected(cx: &mut VisualTestContext, view: &Entity<TvApp>) -> Option<String> {
        cx.update(|_, cx| {
            view.read(cx)
                .designer
                .editor
                .as_ref()
                .and_then(|e| e.selected.clone())
        })
    }
    /// Window position of a canvas point.
    fn at(cx: &mut VisualTestContext, view: &Entity<TvApp>, x: f32, y: f32) -> Point<Pixels> {
        let b = cx.update(|_, cx| view.read(cx).designer.stage.get());
        let s = f32::from(b.size.width) / m::CANVAS_W as f32;
        point(b.origin.x + px(x * s), b.origin.y + px(y * s))
    }

    #[gpui::test]
    fn add_picker_lists_and_inserts_radar_and_hardware(cx: &mut TestAppContext) {
        cx.update(theme::install);
        let window = cx.add_window(TvApp::new);
        let view = window.root(cx).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.simulate_resize(size(px(1600.), px(900.)));
        cx.dispatch_action(DemoFound);
        cx.run_until_parked();
        cx.dispatch_action(DesignerOpen {
            design: "broadsheet".into(),
        });
        cx.run_until_parked();
        cx.update(|window, cx| view.read(cx).focus.clone().focus(window, cx));
        cx.update(|_, cx| {
            view.update(cx, |v, cx| {
                v.designer.adding = true;
                cx.notify();
            })
        });
        cx.run_until_parked();
        // The picker scrolls; a hidden row is still discoverable, so scroll it
        // into view before asserting the control exists.
        fn reveal(cx: &mut VisualTestContext, selector: &'static str) {
            for _ in 0..12 {
                if cx.debug_bounds(selector).is_some() {
                    return;
                }
                let Some(picker) = cx.debug_bounds("designer-add-picker") else {
                    return;
                };
                cx.simulate_event(gpui::ScrollEvent {
                    position: picker.center(),
                    delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-240.))),
                    modifiers: Default::default(),
                    touch_phase: gpui::TouchPhase::Moved,
                    source: Default::default(),
                });
                cx.run_until_parked();
            }
        }
        for selector in [
            "designer-add-radar",
            "designer-add-hardware",
            "designer-add-calendar",
        ] {
            reveal(&mut cx, selector);
            assert!(
                cx.debug_bounds(selector).is_some(),
                "Add Widget must actually render {selector}"
            );
        }
        let radar = cx.debug_bounds("designer-add-radar").unwrap();
        cx.simulate_click(radar.center(), Modifiers::default());
        cx.run_until_parked();
        let inserted = cx.update(|_, cx| {
            view.read(cx)
                .designer
                .editor
                .as_ref()
                .unwrap()
                .widgets()
                .iter()
                .any(|w| w["type"] == "radar")
        });
        assert!(inserted, "choosing radar must insert a radar widget");
    }

    #[gpui::test]
    fn designer_selects_drags_resizes_and_undoes(cx: &mut TestAppContext) {
        cx.update(theme::install);
        let window = cx.add_window(TvApp::new);
        let view = window.root(cx).unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.simulate_resize(size(px(1600.), px(900.)));
        cx.dispatch_action(DemoFound);
        cx.run_until_parked();
        // Designs › a template card opens the editor through the same action.
        cx.dispatch_action(DesignerOpen {
            design: "broadsheet".into(),
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("designer-stage").is_some(), "editor open");
        assert_eq!(
            cx.update(|_, cx| view.read(cx).designer.editor.as_ref().unwrap().meta("id")),
            "broadsheet"
        );
        cx.update(|window, cx| view.read(cx).focus.clone().focus(window, cx));
        cx.dispatch_action(DesignerOpen {
            design: "departures".into(),
        });
        cx.run_until_parked();
        assert_eq!(
            cx.update(|_, cx| view.read(cx).designer.editor.as_ref().unwrap().meta("id")),
            "departures"
        );
        let start = rect(&mut cx, &view, "flip").unwrap();
        assert_eq!(start, Rect::new(1300, 56, 524, 128));

        // Click selects the topmost widget; Esc clears it.
        let p = at(&mut cx, &view, 1400., 100.);
        cx.simulate_click(p, Modifiers::default());
        cx.run_until_parked();
        let stage = cx.debug_bounds("designer-stage");
        assert_eq!(
            selected(&mut cx, &view).as_deref(),
            Some("flip"),
            "click at {p:?} on stage {stage:?}"
        );
        assert!(cx.debug_bounds("designer-readout").is_some());
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(selected(&mut cx, &view), None);

        // Drag moves on the 8-unit grid as one undo step (alignment guides off).
        // Guides live in the toolbar's More menu.
        let more = cx.debug_bounds("designer-more").expect("More design actions");
        cx.simulate_click(more.center(), Modifiers::default());
        cx.run_until_parked();
        let guides = cx.debug_bounds("designer-guides").expect("guides toggle");
        cx.simulate_click(guides.center(), Modifiers::default());
        cx.run_until_parked();
        assert!(!cx.update(|_, cx| view.read(cx).designer.guides));
        let from = at(&mut cx, &view, 1400., 100.);
        let to = at(&mut cx, &view, 1400. - 203., 100. + 61.);
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        let mid = at(&mut cx, &view, 1300., 130.);
        cx.simulate_mouse_move(mid, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        let moved = rect(&mut cx, &view, "flip").unwrap();
        assert_ne!(
            (moved.x, moved.y),
            (start.x, start.y),
            "drag moved the clock"
        );
        assert!(moved.x % 8 == 0 && moved.y % 8 == 0, "snapped: {moved:?}");
        assert_eq!((moved.w, moved.h), (start.w, start.h));
        // Match the canvas's platform shortcut: Command on macOS, Ctrl elsewhere.
        cx.simulate_keystrokes("secondary-z");
        cx.run_until_parked();
        assert_eq!(
            rect(&mut cx, &view, "flip"),
            Some(start),
            "one undo restores the drag"
        );
        cx.simulate_keystrokes("secondary-shift-z");
        cx.run_until_parked();
        assert_eq!(rect(&mut cx, &view, "flip"), Some(moved), "redo");

        // Arrow keys nudge; Shift is ten units.
        cx.simulate_keystrokes("shift-left");
        cx.run_until_parked();
        assert_eq!(rect(&mut cx, &view, "flip").unwrap().x, moved.x - 10);

        // Resize from the bottom-right handle.
        let r = rect(&mut cx, &view, "flip").unwrap();
        let handle = at(&mut cx, &view, r.right() as f32, r.bottom() as f32);
        let pulled = at(
            &mut cx,
            &view,
            r.right() as f32 + 96.,
            r.bottom() as f32 + 40.,
        );
        cx.simulate_mouse_down(handle, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(pulled, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(pulled, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        let grown = rect(&mut cx, &view, "flip").unwrap();
        assert!(grown.w > r.w && grown.h > r.h, "resized: {r:?} → {grown:?}");
        assert_eq!((grown.x, grown.y), (r.x, r.y));

        // Delete and the platform duplicate shortcut, both undoable.
        cx.simulate_keystrokes("secondary-d");
        cx.run_until_parked();
        assert_eq!(selected(&mut cx, &view).as_deref(), Some("flip-copy"));
        cx.simulate_keystrokes("delete");
        cx.run_until_parked();
        assert!(rect(&mut cx, &view, "flip-copy").is_none());
        cx.simulate_keystrokes("secondary-z");
        cx.run_until_parked();
        assert!(rect(&mut cx, &view, "flip-copy").is_some());

        // Layers select; the Apply bar stays inert without a real TV.
        let section = cx
            .debug_bounds("designer-inspector-section")
            .expect("Inspector section");
        cx.simulate_click(section.center(), Modifiers::default());
        cx.run_until_parked();
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        let layer = cx
            .debug_bounds("designer-layer-cities")
            .expect("cities layer");
        cx.simulate_click(layer.center(), Modifiers::default());
        cx.run_until_parked();
        assert_eq!(selected(&mut cx, &view).as_deref(), Some("cities"));
        let apply = cx.debug_bounds("designer-apply").expect("Apply");
        cx.simulate_click(apply.center(), Modifiers::default());
        cx.run_until_parked();
        cx.update(|_, cx| {
            let d = &view.read(cx).designer;
            assert!(
                d.tv.busy.is_none() && d.tv.result.is_none(),
                "no TV write in demo"
            );
            assert!(d.dirty());
        });
    }
}
