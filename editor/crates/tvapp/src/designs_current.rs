//! Read the actual selected TV renderer and its complete persisted document.
//! Discovery never launches a renderer, writes settings, or confers apply authority.
use crate::{design_home, native, runtime::{Runtime, DeviceAccess, Phase}};
use serde_json::{Value,json};
use sha2::{Digest, Sha256};
use tvadb::Transport;

/// What the TV was showing when the design was read. Only `Home` makes a TV
/// screenshot a picture of the design; the screensaver and other apps never do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Foreground { Home, Screensaver, App(String), Unknown }

impl Foreground {
    /// Classify a resumed activity component such as `package/.Activity`.
    pub fn classify(component: &str) -> Self {
        if component.is_empty() { return Self::Unknown; }
        if component.contains("dreams.DreamActivity") { return Self::Screensaver; }
        if owned_home(component) { return Self::Home; }
        Self::App(component.split('/').next().unwrap_or(component).to_owned())
    }
}

fn owned_home(component: &str) -> bool {
    component == "dev.remotif.launcher/com.gathin.tvhome.MainActivity"
        || component == "dev.remotif.launcher/.MainActivity"
}

/// Why the current design cannot be read right now. Never an error: the
/// library shows it as a neutral notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable { Demo, NoTv, Busy, Unauthorized }

impl Unavailable {
    /// Error text for callers that need a string (background reads, MCP).
    pub fn message(self) -> &'static str {
        match self {
            Self::Demo => "Demo TV: the current design isn't read in demo mode.",
            Self::NoTv => "Connect a TV to see its current design.",
            Self::Busy => "Waiting for the current TV action to finish…",
            Self::Unauthorized => "Authorize this TV to read its current design.",
        }
    }
    /// True for text that older code stored in `designs.error` for these states.
    pub fn is_message(text: &str) -> bool {
        [Self::Demo, Self::NoTv, Self::Busy, Self::Unauthorized].iter().any(|k| k.message() == text)
            || text == "Connect a TV to read its current design."
            || text == "Connect an authorized TV and wait for its current action to finish."
            || text == "Select a connected TV to find its current design."
    }
}

/// Why the UI cannot read the selected TV's design now, or `None` when it can.
pub fn availability(runtime: &Runtime) -> Option<Unavailable> { selected(runtime).err() }

/// meta.name, then title. Never a raw slug.
pub fn design_display_name(doc: &Value) -> String {
    let text = |v: &Value| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    text(&doc["meta"]["name"]).or_else(|| text(&doc["title"])).unwrap_or_else(|| "Untitled design".into())
}

#[derive(Clone, Debug)]
pub struct CurrentDesign {
    pub device: String,
    pub identity: String,
    pub name: String,
    pub document: Value,
    pub is_foreground: bool,
    pub foreground: Foreground,
    /// UI-read only: downscaled PNG of the TV, memory only, never approval.
    pub screenshot: Option<std::sync::Arc<gpui::Image>>,
    pub captured: Option<String>,
}

fn selected(runtime: &Runtime) -> Result<String, Unavailable> {
    let state = runtime.state();
    if state.demo { return Err(Unavailable::Demo); }
    let device = state.selected_device.and_then(|i|state.devices.get(i))
        .filter(|tv|tv.state=="device").map(|tv|tv.id.clone());
    let Some(device) = device else { return Err(Unavailable::NoTv); };
    if runtime.access != DeviceAccess::Full { return Err(Unavailable::Unauthorized); }
    if state.busy || !matches!(state.phase, Phase::Found | Phase::Done) { return Err(Unavailable::Busy); }
    Ok(device)
}

fn selected_text(runtime: &Runtime) -> Result<String, String> {
    selected(runtime).map_err(|kind| kind.message().to_owned())
}

fn adb(device: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut transport=design_home::design_transport();
    let mut argv=vec!["-P".into(),tvadb::SERVER_PORT.to_string(),"-s".into(),device.into()];
    argv.extend(args.iter().map(|s|s.to_string()));
    transport.run(&argv)
}

pub(crate) fn foreground(device: &str) -> Result<String, String> {
    let bytes=adb(device,&["shell","dumpsys","activity","activities"])?;
    let text=String::from_utf8(bytes).map_err(|_|"The TV returned an unreadable activity identity.")?;
    let mut activities=text.lines().filter(|line|line.contains("mResumedActivity:"))
        .filter_map(|line|line.split_whitespace().find(|part|part.contains('/')&&!part.contains('{')))
        .map(|part|part.trim_end_matches('}').to_owned());
    let activity=activities.next().ok_or("The TV did not report its foreground app. Nothing was opened.")?;
    if activities.any(|other|other!=activity) { return Err("The TV reported ambiguous foreground activities.".into()); }
    Ok(activity)
}

/// Called off the UI thread. No cached/saved draft is used as the TV's identity.
pub fn read(runtime: &Runtime) -> Result<CurrentDesign,String> {
    let device=selected_text(runtime)?;
    let mut result=read_device(&device)?;
    if result.is_foreground {
        // A capture of a different foreground than the one read is discarded.
        if let Some((shot,at,_))=capture(&device).filter(|(_,_,seen)|*seen==result.foreground) {
            result.screenshot=Some(shot); result.captured=Some(at);
        }
    }
    if selected_text(runtime)?!=device { return Err("The selected TV changed during discovery. Refresh its current design.".into()); }
    Ok(result)
}

// Best-effort read-only screenshot; any failure just means no image.
fn capture(device:&str)->Option<(std::sync::Arc<gpui::Image>,String,Foreground)> {
    let before=foreground(device).ok()?;
    let bytes=adb(device,&["exec-out","screencap","-p"]).ok()?;
    if !bytes.starts_with(b"\x89PNG") { return None; }
    let small=image::load_from_memory(&bytes).ok()?.thumbnail(1280,720);
    let mut png=std::io::Cursor::new(Vec::new());
    small.write_to(&mut png,image::ImageFormat::Png).ok()?;
    if foreground(device).ok()?!=before { return None; }
    let (_,hour,minute)=crate::tv_controls::local_day_hour_minute();
    Some((std::sync::Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png,png.into_inner())),format!("{hour:02}:{minute:02}"),Foreground::classify(&before)))
}

// Do not relax the UI reader's idle guard for discovery.
fn read_device(target:&str)->Result<CurrentDesign,String> {
    let device=target.to_owned();
    let owner=crate::tv_controls::tv_owner(&device)?;
    // Presence first: a TV without Remotif Home is not "showing another app".
    let status=design_home::status(&device)?;
    let Some(launcher_version)=status.launcher_version else {
        return Err("Remotif Home isn't installed on this TV. Set it up in Home setup; no renderer was opened.".into());
    };
    if !status.supported {
        return Err(format!("Remotif Home on this TV is versionCode {launcher_version}; this page needs versionCode {} or later. Update it in Home setup; nothing was opened.",tvadb::design::MIN_LAUNCHER_VERSION));
    }
    let before=foreground(&device)?;
    if !owned_renderer(&before) { return Err("Your TV is showing another app. Its saved designs remain available; no renderer was opened.".into()); }
    let document=status.document.ok_or("Your TV is using legacy Home settings, not a design document. Edit those settings in Designs; no template was invented.")?;
    let name=design_display_name(&document);
    let digest=format!("{:x}",Sha256::digest(document.to_string().as_bytes()));
    let mut result=CurrentDesign {device:device.clone(),identity:format!("design-v1:{device}:{digest}"),name,
        document,is_foreground:true,foreground:Foreground::classify(&before),screenshot:None,captured:None};
    if crate::tv_controls::tv_owner(&device)?!=owner || foreground(&device)?!=before {
        result.is_foreground=false;
        result.foreground=Foreground::Unknown;
        return Err("The selected TV or foreground design changed during discovery. Refresh its current design.".into());
    }
    Ok(result)
}

/// Additive production MCP discovery. Never opens a renderer or changes a draft.
pub(crate) fn read_for_agent(device:&str)->Result<Value,String> {
    let current=read_device(device)?;
    let encoded=serde_json::to_vec(&current.document).map_err(|e|e.to_string())?;
    let omitted=encoded.len()>tvadb::agent::MAX_MESSAGE.saturating_sub(4096);
    Ok(json!({"schema_version":"1.0.0","device":current.device,
        "identity":current.identity,"name":current.name,
        "kind":"design_v1",
        "is_foreground":current.is_foreground,
        "document":if omitted {Value::Null}else{current.document},
        "document_omitted":omitted,
        "document_omitted_reason":if omitted {json!("The MCP message envelope is 64 KiB; the document itself is stored and can be edited in the desktop Designer.")}else{Value::Null},
        "document_bytes":encoded.len(),
        "document_sha256":format!("{:x}",Sha256::digest(&encoded)),
        "read_only":true,"authority":"Observation only. Use the design contract's fresh preview and native review; this identity is not an apply token."}))
}

fn owned_renderer(component:&str)->bool {
    component=="dev.remotif.launcher/com.gathin.tvhome.MainActivity"
        || component=="dev.remotif.launcher/.MainActivity"
        || component=="dev.remotif.launcher/android.service.dreams.DreamActivity"
}

/// Test fixture: forget this device's renderer handover records.
#[cfg(any(test, feature = "headless"))]
pub(crate) fn reset_workspace_recovery(device:&str) {
    let _=std::fs::remove_dir_all(recovery_directory(device));
}

fn recovery_directory(device:&str)->std::path::PathBuf {
    native::data().join("design-workspace-recovery").join(format!("{:x}",Sha256::digest(device.as_bytes())))
}

fn read_record(path:&std::path::Path)->Result<Value,String> {
    let raw=std::fs::read(path).map_err(|_|"The design handover record is unavailable; preserve recovery files.")?;
    if raw.len()>512*1024 { return Err("The design handover record exceeds its bound.".into()); }
    serde_json::from_slice(&raw).map_err(|_|"The design handover record is invalid; preserve it for recovery.".into())
}

fn write_record(path:&std::path::Path,value:&Value)->Result<(),String> {
    native::durable_write(path,&serde_json::to_vec(value).map_err(|e|e.to_string())?)
}

/// Canonical hash shared by the TV status and the apply-time revision check.
pub fn document_sha256(document:&Value)->String {
    format!("{:x}",Sha256::digest(serde_json::to_vec(document).unwrap_or_default()))
}

/// Hash of the TV's current design, or empty for classic Home. Read-only.
pub fn current_document_sha256(device:&str)->Result<Option<String>,String> {
    let Some(raw)=design_home::read_value(device)? else { return Ok(None); };
    let json=remotif_live::design::decode(&raw)
        .ok_or("The TV's current design could not be read; nothing was changed.")?;
    let document:Value=serde_json::from_str(&json)
        .map_err(|_|"The TV's current design is invalid; nothing was changed.".to_string())?;
    Ok(Some(document_sha256(&document)))
}

/// A desktop draft may only replace exactly the revision the page last read.
/// `expected` is empty for classic Home; None means the page has not read the TV.
fn revision_guard(expected:Option<&str>,actual:Option<&str>)->Result<(),String> {
    let expected=expected.ok_or("Read the TV design before applying. Nothing was changed.")?;
    if expected != actual.unwrap_or("") {
        return Err("The TV design changed since this page read it. Refresh the design before applying; nothing was changed.".into());
    }
    Ok(())
}

/// Explicit native Apply only; caller holds the existing TV mutation guard.
/// The existing settings engine remains responsible for validation and exact Undo.
pub fn apply_design_v1(_runtime:&Runtime,device:&str,document_json:&str,expected_sha256:Option<&str>)->Result<Value,String> {
    revision_guard(expected_sha256,current_document_sha256(device)?.as_deref())?;
    let before_foreground=foreground(device)?;
    if !owned_renderer(&before_foreground) {
        return Err("Your TV is showing another app. Open the intended TV design before applying; nothing was changed.".into());
    }
    let directory=recovery_directory(device);
    std::fs::create_dir_all(&directory).map_err(|_|"Could not preserve the renderer handover before Apply.")?;
    let index=directory.join("current.json");
    // A workspace operation has its own exact immediate-before backup. The older
    // design-home recovery chain is retained verbatim, not rebased or discarded.
    let backup_name=format!("{}.settings.json",crate::agent_inbox::id());
    let backup=directory.join(&backup_name);
    let mut tv=remotif_live::Tv::new(design_home::design_transport(),device,native::data().join("tmp"));
    let plan=remotif_live::design::preview_with(&mut tv,&backup,"Selected TV".into(),design_home::Change::Apply(document_json.into()))?;
    let original_foreground=before_foreground.clone();
    let mut record=json!({"version":1,"plan_id":plan.id,"device":device,"owner":plan.owner,
        "before_foreground":original_foreground,"observed_foreground":before_foreground,
        "before_settings_sha256":plan.before.design.as_deref().map(|v|format!("{:x}",Sha256::digest(v.as_bytes()))),
        "after_settings_sha256":plan.after.design.as_deref().map(|v|format!("{:x}",Sha256::digest(v.as_bytes()))),
        "settings_backup":backup_name,"state":"pending"});
    // Keep immutable intention evidence even if the settings engine loses its reply.
    write_record(&directory.join(format!("{}.intent.json",plan.id)),&record)?;
    write_record(&index,&record)?;
    let result=remotif_live::design::execute_with(&mut tv,&backup,&plan);
    record["state"]=json!(if result.is_ok(){"verified"}else{"needs_reconciliation"});
    write_record(&directory.join(format!("{}.outcome.json",plan.id)),&record)?;
    write_record(&index,&record)?;
    result
}

/// Restore settings through their existing guarded exact Undo. Never open an
/// unrelated component or infer success.
pub fn undo_design_v1(runtime:&Runtime,device:&str)->Result<Value,String> {
    let path=recovery_directory(device).join("current.json");
    if !path.exists() { return design_home::undo(runtime,device); }
    let mut record=read_record(&path)?;
    if record["version"]!=1 || record["device"]!=device || record["state"]!="verified"
        || record["owner"]!=crate::tv_controls::tv_owner(device)? {
        return Err("Renderer handover needs reconciliation before Undo; previous settings and records are retained.".into());
    }
    record["before_foreground"].as_str().filter(|s|owned_renderer(s))
        .ok_or("The previous renderer could not be verified.")?;
    if !owned_renderer(&foreground(device)?) { return Err("Another app is foreground. Undo did not displace it or change settings.".into()); }
    let backup=workspace_backup(device,&record)?;
    let mut tv=remotif_live::Tv::new(design_home::design_transport(),device,native::data().join("tmp"));
    let plan=remotif_live::design::preview_with(&mut tv,&backup,"Selected TV".into(),design_home::Change::Undo)?;
    let mut result=remotif_live::design::execute_with(&mut tv,&backup,&plan)?;
    record["state"]=json!("restored");
    write_record(&path,&record)?;
    result["message"]=json!("Your previous design is back on the TV.");
    Ok(result)
}

fn workspace_backup(device:&str,record:&Value)->Result<std::path::PathBuf,String> {
    let name=record["settings_backup"].as_str().ok_or("Renderer recovery has no settings backup.")?;
    if name.len()>128 || !name.ends_with(".settings.json") || !name.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b)) || name.contains("..") {
        return Err("Renderer settings backup identity is invalid.".into());
    }
    Ok(recovery_directory(device).join(name))
}

pub fn status_design_v1(device:&str)->Result<design_home::Status,String> {
    let index=recovery_directory(device).join("current.json");
    if !index.exists() { return design_home::status(device); }
    let record=read_record(&index)?;
    if record["state"]!="verified" { return design_home::status(device); }
    let backup=workspace_backup(device,&record)?;
    let mut tv=remotif_live::Tv::new(design_home::design_transport(),device,native::data().join("tmp"));
    remotif_live::design::status_with(&mut tv,&backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stale_desktop_revision_is_rejected_before_any_write() {
        assert!(revision_guard(Some("old"), Some("new")).is_err());
        assert!(revision_guard(Some("same"), Some("same")).is_ok());
        assert!(revision_guard(Some(""), None).is_ok());
        assert!(revision_guard(None, Some("new")).is_err());
    }

    #[test]
    fn document_hash_is_stable_and_exact() {
        let value = json!({"surfaces":{"home":{"widgets":[]}},"meta":{"id":"m"}});
        assert_eq!(document_sha256(&value), document_sha256(&value.clone()));
        assert_eq!(document_sha256(&value).len(), 64);
    }
}
