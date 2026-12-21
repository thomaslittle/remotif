//! One selection and draft context above the existing lossless document adapters.
//! This is UI state; discovery and TV authority belong to designs_current.
use super::*;
use crate::{
    designer_model::Editor,
    designs_current::CurrentDesign,
};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkspaceTab {
    #[default]
    Design,
    Cards,
    Settings,
}
#[derive(Clone)]
pub struct Selection {
    pub identity: String,
    pub name: String,
    pub baseline: Value,
}
pub struct Workspace {
    pub current: Option<CurrentDesign>,
    pub device: Option<String>,
    pub loading: bool,
    pub error: Option<String>,
    pub selected: Option<Selection>,
    pub library: bool,
    pub tab: WorkspaceTab,
    pub drafts: HashMap<String, Value>,
    pub previewed: Option<Value>,
    pub drafting: bool,
    pub generation: u64,
    pub messages: Vec<String>,
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub legacy_review: bool,
    pub storage_blocked: bool,
    pub motif_design_context: bool,
    pub clear_review: bool,
    /// Unix seconds each kept draft last changed (sidecar file; absent for older drafts).
    pub draft_modified: HashMap<String, u64>,
    pub editor_scroll: ScrollHandle,
}
impl Default for Workspace {
    fn default() -> Self {
        let path = crate::native::data().join("design-workspace-drafts.json");
        let (drafts,error)=match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<HashMap<String,Value>>(&bytes) {
                Ok(drafts)=>(drafts,None), Err(_)=>(HashMap::new(),Some("Saved workspace drafts could not be read. Preserve that file before selecting another design.".into())),
            },
            Err(e) if e.kind()==std::io::ErrorKind::NotFound => (HashMap::new(),None),
            Err(e)=>(HashMap::new(),Some(format!("Could not read workspace drafts: {e}"))),
        };
        let storage_blocked = error.is_some();
        // Metadata only: a missing or unreadable sidecar never blocks the drafts themselves.
        let draft_modified = std::fs::read(crate::native::data().join(DRAFT_META))
            .ok()
            .filter(|b| b.len() <= 1024 * 1024)
            .and_then(|b| serde_json::from_slice::<DraftMeta>(&b).ok())
            .filter(|m| m.version == 1)
            .map(|m| m.modified)
            .unwrap_or_default();
        Self {
            current: None,
            device: None,
            loading: false,
            error,
            selected: None,
            library: true,
            tab: WorkspaceTab::Design,
            drafts,
            previewed: None,
            drafting: false,
            generation: 0,
            messages: Vec::new(),
            cancel: Default::default(),
            legacy_review: false,
            storage_blocked,
            motif_design_context: false,
            clear_review: false,
            draft_modified,
            editor_scroll: ScrollHandle::new(),
        }
    }
}
const DRAFT_META: &str = "design-workspace-drafts-meta.json";
#[derive(serde::Serialize, serde::Deserialize)]
struct DraftMeta {
    version: u8,
    modified: HashMap<String, u64>,
}
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
impl Workspace {
    /// Keeps a draft in memory and stamps `modified` when its document changed.
    /// Callers persist with `persist_drafts`.
    pub fn keep(&mut self, identity: String, document: Value) {
        if self.drafts.get(&identity) != Some(&document) || !self.draft_modified.contains_key(&identity) {
            self.draft_modified.insert(identity.clone(), unix_now());
        }
        self.drafts.insert(identity, document);
    }
    /// Unix seconds when this kept draft last changed; `None` for drafts saved before stamping.
    #[allow(dead_code)] // WP2 library versions menu.
    pub fn modified(&self, identity: &str) -> Option<u64> {
        self.draft_modified.get(identity).copied()
    }
    fn persist_drafts(&self) -> Result<(), String> {
        if self.storage_blocked {
            return Err(
                "Preserve and repair the existing workspace draft file before replacing it.".into(),
            );
        }
        std::fs::create_dir_all(crate::native::data()).map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec_pretty(&self.drafts).map_err(|e| e.to_string())?;
        let path = crate::native::data().join("design-workspace-drafts.json");
        let temporary = path.with_extension("json.tmp");
        std::fs::write(&temporary, bytes)
            .map_err(|e| format!("Could not preserve workspace drafts: {e}"))?;
        // The destination is this workspace's draft cache, never personal designs or receipts.
        std::fs::rename(&temporary, &path)
            .map_err(|e| format!("Could not save workspace drafts: {e}"))?;
        let mut modified = self.draft_modified.clone();
        modified.retain(|k, _| self.drafts.contains_key(k));
        let meta = path.with_file_name(DRAFT_META);
        let temporary = meta.with_extension("json.tmp");
        // Dates are a convenience; failing to write them never loses a draft.
        if let Ok(bytes) = serde_json::to_vec(&DraftMeta { version: 1, modified }) {
            let _ = std::fs::write(&temporary, bytes).and_then(|_| std::fs::rename(&temporary, &meta));
        }
        Ok(())
    }
}
impl TvApp {
    pub(crate) fn designs_diagnostic(&self, cx: &App) -> Value {
        let document = self.designs_document(cx);
        let preview = self.designs.selected.is_some()
            && self.designs.previewed.is_some()
            && self.designs.previewed == document;
        serde_json::json!({"loading":self.designs.loading,"library":self.designs.library,"selected":self.designs.selected.as_ref().map(|s|serde_json::json!({"name":s.name,"kind":"design_v1"})),"dirty":self.designs.selected.as_ref().is_some_and(|s|document.as_ref()!=Some(&s.baseline)),"preview_ready":preview,"read_only":true})
    }

    /// The Designs workspace (not the library) is on screen with a selected design.
    /// Draft-mode surfaces such as Motif's design context follow this.
    pub(crate) fn designs_workspace_visible(&self) -> bool {
        self.studio.page == crate::studio::Page::Designer
            && !self.settings
            && !self.designs.library
            && self.designs.selected.is_some()
    }
    pub(crate) fn designs_motif_active(&self) -> bool {
        self.designs.motif_design_context && self.designs_workspace_visible()
    }
    pub(crate) fn designs_import(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open a design document".into()),
        });
        cx.spawn(async move |view,cx| {
            let result=receiver.await;
            let _=view.update(cx,|app,cx| {
                if let Ok(Ok(Some(paths)))=result {
                    if let Some(path)=paths.first() {
                        let result=std::fs::read(path).map_err(|e|e.to_string()).and_then(|bytes| {
                            serde_json::from_slice::<Value>(&bytes).map_err(|e|e.to_string())
                        });
                        match result {
                            Ok(doc)=>{
                                if doc["schemaVersion"]==1 {
                                    let name=doc["meta"]["name"].as_str().unwrap_or("Imported design").to_owned();
                                    app.designs_select(format!("imported:{}",path.display()),name,doc,cx);
                                } else {app.notice("This document has no supported design adapter. Its file was left unchanged.".into(),cx);}
                            }
                            Err(e)=>app.notice(e,cx),
                        }
                    }
                }
            });
        }).detach();
    }

    pub(crate) fn designs_draft_prompt(&mut self, prompt: &str, cx: &mut Context<Self>) {
        if prompt.trim().is_empty() || self.designs.drafting {
            return;
        }
        if self.designs.selected.is_none() {
            return;
        }
        let Some(document) = self.designs_document(cx) else {
            self.notice(
                "Fix the selected document before asking Motif to refine it.".into(),
                cx,
            );
            return;
        };
        let (model, client) = match self.agent.design_drafter() {
            Ok(v) => v,
            Err(e) => {
                self.notice(e, cx);
                return;
            }
        };
        self.designs
            .messages
            .push(format!("You: {}", prompt.trim()));
        self.composer_input
            .update(cx, |f, cx| f.set_content("", cx));
        self.designs.drafting = true;
        self.designs.cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel = self.designs.cancel.clone();
        let generation = self.designs.generation;
        let prompt = prompt.to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = client
                .lock()
                .map_err(|_| "Motif's client is unavailable.".to_owned())
                .and_then(|mut c| {
                    c.draft_design_v1(&model, &prompt, &document, cancel.as_ref(), |_| {})
                })
                .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()));
            let _ = tx.send(result);
        });
        crate::designer::poll(cx, rx, move |app, result, cx| {
            app.designs.drafting = false;
            if app.designs.generation != generation {
                return;
            }
            match result {
                Ok(doc) => {
                    if let Some(editor) = app.designer.editor.as_mut() {
                        editor.edit(None, |d| *d = doc);
                    }
                    app.designs.previewed = None;
                    app.designs.messages.push(
                        "Motif: Draft updated. Preview it before applying anything to your TV."
                            .into(),
                    );
                }
                Err(e) => {
                    let readable = e.len() <= 600
                        && !e.contains("\"schemaVersion\"")
                        && !e.contains("You are Motif")
                        && !e.contains("<selected design>");
                    app.designs.messages.push(format!("Motif: {}", if readable {
                        e
                    } else {
                        "The draft could not be read as a complete design. Nothing changed.".into()
                    }));
                }
            }
            cx.notify();
        });
    }
    pub(crate) fn designs_stop_draft(&mut self, cx: &mut Context<Self>) {
        self.designs
            .cancel
            .store(true, std::sync::atomic::Ordering::Release);
        cx.notify();
    }
    pub(crate) fn designs_document(&self, _cx: &App) -> Option<Value> {
        self.designs.selected.as_ref()?;
        self.designer.editor.as_ref().map(|e| e.doc().clone())
    }
    pub(crate) fn designs_select(
        &mut self,
        identity: String,
        name: String,
        document: Value,
        cx: &mut Context<Self>,
    ) {
        self.designs_select_inner(identity, name, document, true, cx);
    }
    pub(crate) fn designs_select_inner(
        &mut self,
        identity: String,
        name: String,
        document: Value,
        restore_local: bool,
        cx: &mut Context<Self>,
    ) {
        if self.designs.drafting || self.designer.tv.busy.is_some() {
            self.notice(
                "Finish the current draft or TV review before switching designs.".into(),
                cx,
            );
            return;
        }
        if let (Some(previous), Some(doc)) =
            (self.designs.selected.as_ref(), self.designs_document(cx))
        {
            let identity = previous.identity.clone();
            self.designs.keep(identity, doc);
        }
        if let Err(e) = self.designs.persist_drafts() {
            self.notice(e, cx);
            return;
        }
        let draft = if restore_local {
            self.designs
                .drafts
                .get(&identity)
                .cloned()
                .unwrap_or_else(|| document.clone())
        } else {
            document.clone()
        };
        let prepared_editor = match Editor::from_json(&draft.to_string()) {
            Ok(editor) if editor.doc() == &draft => editor,
            Ok(_) => {
                self.notice("This editor would change unsupported fields. The complete document was preserved and not opened.".into(),cx);
                return;
            }
            Err(e) => {
                self.notice(e, cx);
                return;
            }
        };
        self.designs.error = None;
        self.designs.motif_design_context = true;
        self.designs.selected = Some(Selection {
            identity,
            name,
            baseline: document,
        });
        self.designs.previewed = None;
        self.designs.library = false;
        self.designs.tab = WorkspaceTab::Design;
        self.designs.editor_scroll.set_offset(point(px(0.), px(0.)));
        self.designs.generation += 1;
        self.designs.messages.clear();
        self.designer.editor = Some(prepared_editor);
        self.designer.origin = self
            .designs
            .selected
            .as_ref()
            .and_then(|s| s.identity.strip_prefix("saved:"))
            .and_then(|i| i.parse::<usize>().ok())
            .and_then(|i| self.designer.saved.get(i))
            .map(|s| crate::designer::Origin::Saved(s.path.clone()))
            .unwrap_or(crate::designer::Origin::Unsaved);
        self.designer.editing = true;
        cx.notify();
    }
    pub(crate) fn designs_refresh_current(&mut self, cx: &mut Context<Self>) {
        if self.designs.loading || self.runtime.state().busy {
            return;
        }
        let runtime = self.runtime.clone();
        let device = self.selected_tv(&runtime.state()).map(|tv| tv.id.clone());
        if device.is_none() {
            self.designs.error = Some("Connect a TV to read its current design.".into());
            return;
        }
        self.designs.loading = true;
        self.designs.device = device.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(crate::designs_current::read(&runtime));
        });
        crate::designer::poll(cx, rx, move |app, result, cx| {
            app.designs.loading = false;
            if app
                .selected_tv(&app.runtime.state())
                .map(|tv| tv.id.clone())
                != device
            {
                return;
            }
            match result {
                Ok(current) => {
                    app.designs.current = Some(current);
                    app.designs.error = None;
                }
                Err(error) => {
                    app.designs.current = None;
                    app.designs.error = Some(error);
                }
            }
            cx.notify();
        });
    }
    pub(crate) fn designs_open_current(&mut self, cx: &mut Context<Self>) {
        let Some(current) = self.designs.current.as_ref() else {
            return;
        };
        self.designs_select_inner(
            current.identity.clone(),
            current.name.clone(),
            current.document.clone(),
            false,
            cx,
        );
    }
    pub(crate) fn designs_preview(&mut self, cx: &mut Context<Self>) {
        self.designs.editor_scroll.set_offset(point(px(0.), px(0.)));
        if self.designs.selected.is_none() {
            return;
        }
        let Some(document) = self.designs_document(cx) else {
            return;
        };
        if let Some(issue) = crate::designer_model::validate(&document)
            .into_iter()
            .find(|i| i.level == crate::designer_model::Level::Error)
        {
            self.designs.error = Some(issue.text);
        } else {
            self.designs.previewed = Some(document);
            self.designs.error = None;
        }
        cx.notify();
    }
}
