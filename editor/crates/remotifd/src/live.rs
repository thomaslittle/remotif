//! Designs, live Home and routine endpoints for the phone bridge.
//!
//! All TV writes go through `remotif_live`, the same engine the desktop app uses. The bridge
//! never accepts a shell command or a raw setting: the phone sends a built-in design id, a
//! complete validated design document, a Home layout patch, or one allowlisted routine choice,
//! then confirms the returned plan id. Every write keeps an exact, physical-TV-bound backup.

use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};
use remotif_live::{Tv, design, home, routines};
use crate::adb::AdbTransport;
use crate::state::{AppState, BridgeError, Cache, PendingChange, now_ms};

const DESIGN_TTL: Duration = Duration::from_secs(120);
const HOME_TTL: Duration = Duration::from_secs(120);
const ROUTINE_TTL: Duration = Duration::from_secs(120);

impl AppState {
    pub fn live_tv(&self, device: &str) -> Tv<AdbTransport> {
        Tv::new(
            AdbTransport::new(self.config.adb_executable()),
            device,
            self.config.data_dir.join("tmp"),
        )
    }

    fn live_device(&self) -> Result<String, BridgeError> {
        if self.config.demo {
            return Err(BridgeError::unavailable(
                "This is a demo bridge. Designs, Home and routines need a real TV; nothing here is simulated.",
            ));
        }
        Ok(self.require_tv()?.id)
    }

    fn tv_name(&self) -> String {
        self.require_tv()
            .map(|tv| tv.name)
            .unwrap_or_else(|_| "Your TV".into())
    }

    pub fn designs_blocking(&self, refresh: bool) -> Result<Value, BridgeError> {
        if !refresh {
            let core = self.core.lock().unwrap();
            if let Some(cache) = &core.designs
                && cache.at.elapsed() < Duration::from_secs(8)
            {
                return Ok(cache.value.clone());
            }
        }
        let device = self.live_device()?;
        let mut tv = self.live_tv(&device);
        let _guard = self.adb_lock.lock().unwrap();
        let status = design::status(&mut tv, &self.config.recovery_dir)
            .map_err(BridgeError::unavailable)?;
        let mut value = design::read_result(&status);
        value["catalog"] = design::gallery();
        value["demo"] = json!(false);
        value["measured"] = json!({"source": "installed package and Settings.Global remotif_design"});
        self.core.lock().unwrap().designs = Some(Cache {
            at: Instant::now(),
            value: value.clone(),
        });
        Ok(value)
    }

    /// A built-in document for local editing. This reads the bundled JSON and never touches
    /// the TV; the TV still validates a full document again at preview/apply time.
    pub fn design_document_blocking(&self, id: &str) -> Result<Value, BridgeError> {
        let text = design::built_in(id)
            .ok_or_else(|| BridgeError::not_found("Unknown built-in design."))?;
        let document: Value = serde_json::from_str(text)
            .map_err(|_| BridgeError::internal("The built-in design is not valid JSON."))?;
        Ok(json!({"id": id, "document": document}))
    }

    pub fn design_preview_blocking(
        &self,
        design_id: Option<String>,
        document: Option<Value>,
    ) -> Result<Value, BridgeError> {
        let device = self.live_device()?;
        let change = match (design_id, document) {
            (Some(id), None) => {
                let text = design::built_in(&id)
                    .ok_or_else(|| BridgeError::bad_request("Unknown built-in design."))?;
                design::Change::Apply(text.into())
            }
            (None, Some(document)) => {
                let text = serde_json::to_string(&document)
                    .map_err(|_| BridgeError::bad_request("That design is not valid JSON."))?;
                design::Change::Apply(text)
            }
            _ => {
                return Err(BridgeError::bad_request(
                    "Send exactly one of design_id or document.",
                ));
            }
        };
        let before = self.designs_blocking(false)?;
        let name = self.tv_name();
        let mut tv = self.live_tv(&device);
        let plan = {
            let _guard = self.adb_lock.lock().unwrap();
            design::preview(&mut tv, &self.config.recovery_dir, name, change)
                .map_err(BridgeError::unavailable)?
        };
        let response = json!({
            "plan_id": plan.id,
            "action": plan.action.label(),
            "design": plan.meta,
            "summary": plan.summary,
            "active_before": before["design"]["active"],
            "screensaver_after": plan.after.dream,
            "expires_in_s": DESIGN_TTL.as_secs(),
            "note": "Confirming writes Settings.Global remotif_design and sets the Remotif screensaver. The exact previous design and screensaver are saved for Undo.",
        });
        self.core.lock().unwrap().pending_design = Some(PendingChange {
            id: plan.id.clone(),
            plan,
            created_at_ms: now_ms(),
            expires_at: Instant::now() + DESIGN_TTL,
        });
        Ok(response)
    }

    pub fn take_design_plan(&self, id: &str) -> Result<design::Plan, BridgeError> {
        let mut core = self.core.lock().unwrap();
        let pending = core.pending_design.take().ok_or_else(|| {
            BridgeError::conflict("That design preview expired. Preview the design again.")
        })?;
        if pending.id != id {
            core.pending_design = Some(pending);
            return Err(BridgeError::conflict(
                "That design preview does not match this TV. Preview again.",
            ));
        }
        if pending.expires_at <= Instant::now() {
            return Err(BridgeError::conflict(
                "That design preview expired. Preview the design again.",
            ));
        }
        Ok(pending.plan)
    }

    pub fn execute_design_blocking(&self, plan: design::Plan) -> Result<Value, BridgeError> {
        let device = self.live_device()?;
        if plan.target != device {
            return Err(BridgeError::conflict(
                "The TV changed since the preview. Preview the design again.",
            ));
        }
        let mut tv = self.live_tv(&device);
        let result = {
            let _guard = self.adb_lock.lock().unwrap();
            design::execute(&mut tv, &self.config.recovery_dir, &plan)
                .map_err(BridgeError::unavailable)?
        };
        self.clear_live_cache();
        Ok(result)
    }

    pub fn design_direct_blocking(
        &self,
        change: design::Change,
    ) -> Result<Value, BridgeError> {
        let device = self.live_device()?;
        let name = self.tv_name();
        let mut tv = self.live_tv(&device);
        let _guard = self.adb_lock.lock().unwrap();
        let plan = design::preview(&mut tv, &self.config.recovery_dir, name, change)
            .map_err(BridgeError::unavailable)?;
        let result =
            design::execute(&mut tv, &self.config.recovery_dir, &plan).map_err(BridgeError::unavailable)?;
        drop(_guard);
        self.clear_live_cache();
        Ok(result)
    }

    pub fn home_blocking(&self, refresh: bool) -> Result<Value, BridgeError> {
        if !refresh {
            let core = self.core.lock().unwrap();
            if let Some(cache) = &core.home
                && cache.at.elapsed() < Duration::from_secs(8)
            {
                return Ok(cache.value.clone());
            }
        }
        let device = self.live_device()?;
        let mut tv = self.live_tv(&device);
        let _guard = self.adb_lock.lock().unwrap();
        let mut value = home::read(&mut tv, &self.config.recovery_dir)
            .map_err(BridgeError::unavailable)?;
        value["demo"] = json!(false);
        self.core.lock().unwrap().home = Some(Cache {
            at: Instant::now(),
            value: value.clone(),
        });
        Ok(value)
    }

    pub fn home_preview_blocking(&self, layout: Value) -> Result<Value, BridgeError> {
        if layout.is_null() || layout.as_object().is_none_or(|object| object.is_empty()) {
            return Err(BridgeError::bad_request("Choose at least one Home field to change."));
        }
        let layout: tvadb::home::Layout = serde_json::from_value(layout)
            .map_err(|error| BridgeError::bad_request(format!("That Home change is not supported: {error}")))?;
        layout.validate().map_err(BridgeError::bad_request)?;
        let device = self.live_device()?;
        let name = self.tv_name();
        let mut tv = self.live_tv(&device);
        let plan = {
            let _guard = self.adb_lock.lock().unwrap();
            home::preview(&mut tv, &self.config.recovery_dir, name, Some(layout))
                .map_err(BridgeError::unavailable)?
        };
        let response = json!({
            "plan_id": plan.id,
            "action": if plan.undoing {"undo"} else {"apply"},
            "layout": plan.layout,
            "expires_in_s": HOME_TTL.as_secs(),
            "undo_available": plan.recovery.is_some(),
            "note": "Applying writes Settings.Global remotif_home and restarts Remotif Home. The exact previous layout and screensaver are saved for Undo.",
        });
        self.core.lock().unwrap().pending_home = Some(PendingChange {
            id: plan.id.clone(),
            plan,
            created_at_ms: now_ms(),
            expires_at: Instant::now() + HOME_TTL,
        });
        Ok(response)
    }

    pub fn take_home_plan(&self, id: &str) -> Result<home::Plan, BridgeError> {
        let mut core = self.core.lock().unwrap();
        let pending = core.pending_home.take().ok_or_else(|| {
            BridgeError::conflict("That Home preview expired. Preview the layout again.")
        })?;
        if pending.id != id {
            core.pending_home = Some(pending);
            return Err(BridgeError::conflict(
                "That Home preview does not match this TV. Preview again.",
            ));
        }
        if pending.expires_at <= Instant::now() {
            return Err(BridgeError::conflict(
                "That Home preview expired. Preview the layout again.",
            ));
        }
        Ok(pending.plan)
    }

    pub fn execute_home_blocking(&self, plan: home::Plan) -> Result<Value, BridgeError> {
        let device = self.live_device()?;
        if plan.target != device {
            return Err(BridgeError::conflict(
                "The TV changed since the preview. Preview the layout again.",
            ));
        }
        let mut tv = self.live_tv(&device);
        let result = {
            let _guard = self.adb_lock.lock().unwrap();
            home::execute(&mut tv, &self.config.recovery_dir, &plan)
                .map_err(BridgeError::unavailable)?
        };
        self.clear_live_cache();
        Ok(result)
    }

    pub fn home_undo_blocking(&self) -> Result<Value, BridgeError> {
        let device = self.live_device()?;
        let name = self.tv_name();
        let mut tv = self.live_tv(&device);
        let _guard = self.adb_lock.lock().unwrap();
        let plan = home::preview(&mut tv, &self.config.recovery_dir, name, None)
            .map_err(BridgeError::unavailable)?;
        let result = home::execute(&mut tv, &self.config.recovery_dir, &plan)
            .map_err(BridgeError::unavailable)?;
        drop(_guard);
        self.clear_live_cache();
        Ok(result)
    }

    pub fn routines_blocking(&self, refresh: bool) -> Result<Value, BridgeError> {
        if !refresh {
            let core = self.core.lock().unwrap();
            if let Some(cache) = &core.routines
                && cache.at.elapsed() < Duration::from_secs(8)
            {
                return Ok(cache.value.clone());
            }
        }
        let device = self.live_device()?;
        let mut tv = self.live_tv(&device);
        let _guard = self.adb_lock.lock().unwrap();
        let state = routines::read(&mut tv, &self.config.recovery_dir)
            .map_err(BridgeError::unavailable)?;
        let value = json!({
            "animation": state.animation,
            "screensaver": state.screensaver,
            "animation_undo": state.animation_undo,
            "screensaver_undo": state.screensaver_undo,
            "demo": false,
        });
        self.core.lock().unwrap().routines = Some(Cache {
            at: Instant::now(),
            value: value.clone(),
        });
        Ok(value)
    }

    pub fn routine_preview_blocking(
        &self,
        animation_scale: Option<String>,
        screensaver_enabled: Option<bool>,
    ) -> Result<Value, BridgeError> {
        let change = match (animation_scale, screensaver_enabled) {
            (Some(scale), None) => routines::Change::Animation { scale },
            (None, Some(enabled)) => routines::Change::Screensaver { enabled },
            _ => {
                return Err(BridgeError::bad_request(
                    "Send exactly one of animation_scale or screensaver_enabled.",
                ));
            }
        };
        let device = self.live_device()?;
        let name = self.tv_name();
        let mut tv = self.live_tv(&device);
        let plan = {
            let _guard = self.adb_lock.lock().unwrap();
            routines::preview(&mut tv, &self.config.recovery_dir, name, change)
                .map_err(BridgeError::unavailable)?
        };
        let response = json!({
            "plan_id": plan.id,
            "before": plan.before,
            "after": plan.after,
            "expires_in_s": ROUTINE_TTL.as_secs(),
            "note": "The exact previous values are saved for Undo before the first write.",
        });
        self.core.lock().unwrap().pending_routine = Some(PendingChange {
            id: plan.id.clone(),
            plan,
            created_at_ms: now_ms(),
            expires_at: Instant::now() + ROUTINE_TTL,
        });
        Ok(response)
    }

    pub fn take_routine_plan(&self, id: &str) -> Result<routines::Plan, BridgeError> {
        let mut core = self.core.lock().unwrap();
        let pending = core.pending_routine.take().ok_or_else(|| {
            BridgeError::conflict("That routine preview expired. Preview the change again.")
        })?;
        if pending.id != id {
            core.pending_routine = Some(pending);
            return Err(BridgeError::conflict(
                "That routine preview does not match this TV. Preview again.",
            ));
        }
        if pending.expires_at <= Instant::now() {
            return Err(BridgeError::conflict(
                "That routine preview expired. Preview the change again.",
            ));
        }
        Ok(pending.plan)
    }

    pub fn execute_routine_blocking(
        &self,
        plan: routines::Plan,
    ) -> Result<Value, BridgeError> {
        let device = self.live_device()?;
        if plan.target != device {
            return Err(BridgeError::conflict(
                "The TV changed since the preview. Preview the change again.",
            ));
        }
        let mut tv = self.live_tv(&device);
        let result = {
            let _guard = self.adb_lock.lock().unwrap();
            routines::execute(&mut tv, &self.config.recovery_dir, &plan)
                .map_err(BridgeError::unavailable)?
        };
        self.clear_live_cache();
        Ok(result)
    }

    pub fn routine_undo_blocking(
        &self,
        kind: routines::Undo,
    ) -> Result<Value, BridgeError> {
        let device = self.live_device()?;
        let name = self.tv_name();
        let mut tv = self.live_tv(&device);
        let _guard = self.adb_lock.lock().unwrap();
        let plan = routines::preview_undo(&mut tv, &self.config.recovery_dir, name, kind)
            .map_err(BridgeError::unavailable)?;
        let result = routines::execute(&mut tv, &self.config.recovery_dir, &plan)
            .map_err(BridgeError::unavailable)?;
        drop(_guard);
        self.clear_live_cache();
        Ok(result)
    }

    pub fn clear_live_cache(&self) {
        let mut core = self.core.lock().unwrap();
        core.designs = None;
        core.home = None;
        core.routines = None;
        core.preview = None;
    }
}

/// Body of `POST /designs/preview`.
#[derive(Deserialize)]
pub struct DesignPreviewRequest {
    #[serde(default)]
    pub design_id: Option<String>,
    #[serde(default)]
    pub document: Option<Value>,
}

/// Body of `POST /home/preview`.
#[derive(Deserialize)]
pub struct HomePreviewRequest {
    pub layout: Value,
}

/// Body of `POST /routines/preview`.
#[derive(Deserialize)]
pub struct RoutinePreviewRequest {
    #[serde(default)]
    pub animation_scale: Option<String>,
    #[serde(default)]
    pub screensaver_enabled: Option<bool>,
}

/// Body of `POST /routines/undo`.
#[derive(Deserialize)]
pub struct RoutineUndoRequest {
    pub kind: String,
}

pub fn undo_kind(kind: &str) -> Result<routines::Undo, BridgeError> {
    match kind {
        "animation" | "animations" => Ok(routines::Undo::Animation),
        "screensaver" => Ok(routines::Undo::Screensaver),
        _ => Err(BridgeError::bad_request(
            "Choose animation or screensaver to undo.",
        )),
    }
}

/// Bridge-side design/Home/routine job ids share the job naming of cleanup.
pub fn job_label(action: &str, name: &str) -> String {
    format!("{action} {name}")
}
