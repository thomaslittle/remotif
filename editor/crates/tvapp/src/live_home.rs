//! Reviewed, device-bound live launcher layouts. Theme documents are separate.
//!
//! The transport, exact backup and merge/validate rules live in `remotif_live::home`, shared
//! with the phone bridge. This module binds them to the desktop's native ADB transport and
//! adds the desktop's widget-source and design discovery fields.
use crate::{design_home, native, runtime::Runtime};
use serde_json::{Value, json};

#[allow(unused_imports)]
pub use remotif_live::home::{Plan, Settings};
pub use remotif_live::Tv;
#[allow(unused_imports)]
pub(crate) use remotif_live::home::capabilities;
#[allow(unused_imports)]
pub(crate) use remotif_live::version_code;

/// A pending MCP Home review.
pub struct Pending {
    pub request_id: String,
    pub plan: Plan,
}

fn native_tv(device: &str) -> Tv<native::NativeTransport> {
    Tv::new(
        native::NativeTransport::new(),
        device,
        native::data().join("tmp"),
    )
}

pub fn read(target: &str) -> Result<Value, String> {
    let mut tv = native_tv(target);
    let snapshot = remotif_live::home::read(&mut tv, &native::data())?;
    let installed = snapshot["installed"].as_bool().unwrap_or(false);
    let version = snapshot["launcher_version_code"].as_u64().unwrap_or(0);
    let design = design_home::describe_current(
        target,
        installed,
        version,
        design_home::Settings {
            design: design_home::read_value(target)?,
            dream: snapshot["screensaver"].as_str().map(str::to_owned),
        },
    );
    Ok(json!({
        "installed": installed,
        "launcher_version_code": version,
        "layout": snapshot["layout"],
        "raw_layout": snapshot["raw_layout"],
        "screensaver": snapshot["screensaver"],
        "supported_layout": snapshot["supported_layout"],
        "capabilities": snapshot["capabilities"],
        "widget_sources": crate::widget_data::sources(),
        "theme_document_renderer": design.supported,
        "design": design.discovery(),
        "undo_available": snapshot["undo_available"],
    }))
}

pub fn preview(
    target: String,
    name: String,
    layout: Option<tvadb::home::Layout>,
) -> Result<Plan, String> {
    let mut tv = native_tv(&target);
    remotif_live::home::preview(&mut tv, &native::data(), name, layout)
}

pub fn execute(runtime: &Runtime, plan: &Plan, device: &str) -> Result<Value, String> {
    let mut tv = native_tv(device);
    let result = remotif_live::home::execute(&mut tv, &native::data(), plan)?;
    if let Some(message) = result["message"].as_str() {
        *runtime.note.lock().unwrap() = message.into();
    }
    Ok(result)
}
