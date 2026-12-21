//! Native-only reviewed foreground handover. No package/data/settings changes.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tvadb::Transport;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Plan {
    pub device: String,
    pub package: String,
    component: String,
    previous: String,
    owner: Value,
    design_kind: String,
    design_sha256: String,
    design_revision: Option<u64>,
    pub created: u64,
}
#[derive(Default)]
pub(crate) struct View {
    pub pending: Option<Plan>,
    busy: bool,
    pub message: Option<String>,
}
fn path() -> std::path::PathBuf {
    crate::native::data().join("app-open-recovery.json")
}
fn adb(device: &str, args: &[&str]) -> Result<String, String> {
    let mut argv = vec![
        "-P".into(),
        tvadb::SERVER_PORT.to_string(),
        "-s".into(),
        device.into(),
    ];
    argv.extend(args.iter().map(|s| s.to_string()));
    let bytes = crate::native::NativeTransport::new().run(&argv)?;
    if bytes.len() > 32768 {
        return Err("App control response exceeded its bound.".into());
    }
    String::from_utf8(bytes)
        .map(|s| s.trim().to_owned())
        .map_err(|_| "Unreadable TV reply.".into())
}
fn foreground(device: &str) -> Result<String, String> {
    crate::designs_current::foreground(device)
}
fn owned(component: &str) -> bool {
    component == "dev.remotif.launcher/com.gathin.tvhome.MainActivity"
        || component == "dev.remotif.launcher/android.service.dreams.DreamActivity"
}
fn package_valid(package: &str) -> bool {
    !package.is_empty()
        && package.len() < 256
        && package
            .split('.')
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
}
/// The only package allowed to recover its own Home from another foreground app. This is a
/// narrow post-update/handoff exception; every third-party app still requires an owned Remotif
/// foreground and the normal native review.
fn return_home_package(package: &str) -> bool {
    package == tvadb::LAUNCHER
}

pub(crate) fn prepare(device: &str, package: &str) -> Result<Plan, String> {
    if path().exists() {
        return Err(
            "Return to the previous TV design first. Its recovery record is retained.".into(),
        );
    }
    if !package_valid(package) {
        return Err("Invalid package identifier.".into());
    }
    let owner = crate::tv_controls::tv_owner(device)?;
    let previous = foreground(device)?;
    let return_home = return_home_package(package);
    if !return_home && !owned(&previous) {
        return Err("The TV is showing another app. Open the intended Remotif design first; nothing changed.".into());
    }
    let (component, design_kind, design_sha256, design_revision) = if return_home {
        // Resolve the launcher's own HOME activity, never an arbitrary exported panel/tool.
        if !adb(device, &["shell", "pm", "path", package])?.starts_with("package:") {
            return Err("Remotif Home is not installed on this TV.".into());
        }
        (tvadb::activity(), String::new(), String::new(), None)
    } else {
        let design = crate::designs_current::read_for_agent(device)?;
        let component = tvadb::home_safety::resolved(&adb(
            device,
            &[
                "shell",
                "cmd",
                "package",
                "resolve-activity",
                "--components",
                "--user",
                "0",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.LEANBACK_LAUNCHER",
                "-p",
                package,
            ],
        )?)
        .map_err(|_| "This package has no unambiguous TV launch activity. Nothing was opened.")?;
        if component.split('/').next() != Some(package) || component.contains("ResolverActivity") {
            return Err("No unambiguous TV launch target for this package.".into());
        }
        (
            component,
            design["kind"].as_str().unwrap_or("").into(),
            design["document_sha256"].as_str().unwrap_or("").into(),
            design["revision"].as_u64(),
        )
    };
    if foreground(device)? != previous || crate::tv_controls::tv_owner(device)? != owner {
        return Err("TV changed while preparing the review.".into());
    }
    Ok(Plan {
        device: device.into(),
        package: package.into(),
        component,
        previous,
        owner,
        design_kind,
        design_sha256,
        design_revision,
        created: crate::agent_inbox::now(),
    })
}
pub(crate) fn execute(plan: &Plan) -> Result<String, String> {
    if crate::agent_inbox::now().saturating_sub(plan.created) > 120 || path().exists() {
        return Err("App review expired or another recovery is pending. Prepare again.".into());
    }
    let fresh = prepare(&plan.device, &plan.package)?;
    if fresh.owner != plan.owner
        || fresh.component != plan.component
        || fresh.previous != plan.previous
        || fresh.design_sha256 != plan.design_sha256
        || fresh.design_revision != plan.design_revision
    {
        return Err("TV/app target changed. Review again; nothing opened.".into());
    }
    if return_home_package(&plan.package) {
        let design_before = crate::design_home::read_value(&plan.device)?;
        let home_before =
            crate::tv_controls::read_setting(&plan.device, "global", "remotif_home")?;
        let dream_before = crate::tv_controls::read_setting(
            &plan.device,
            "secure",
            "screensaver_components",
        )?;
        adb(
            &plan.device,
            &["shell", "am", "start", "-W", "-n", &plan.component],
        )?;
        if foreground(&plan.device)?.split('/').next() != Some(plan.package.as_str()) {
            return Err("Remotif Home did not come to the foreground. No settings were changed.".into());
        }
        if crate::design_home::read_value(&plan.device)? != design_before
            || crate::tv_controls::read_setting(&plan.device, "global", "remotif_home")?
                != home_before
            || crate::tv_controls::read_setting(
                &plan.device,
                "secure",
                "screensaver_components",
            )? != dream_before
        {
            return Err("Remotif opened, but its design or HOME settings changed unexpectedly. Inspect the TV.".into());
        }
        return Ok(
            "Opened Remotif Home. The saved design, default HOME and screensaver settings were preserved."
                .into(),
        );
    }
    let bytes = serde_json::to_vec(plan).map_err(|e| e.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path())
        .map_err(|_| "Could not reserve app handover recovery.")?;
    use std::io::Write;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| "Could not save recovery; app not opened.")?;
    adb(
        &plan.device,
        &["shell", "am", "start", "-W", "-n", &plan.component],
    )?;
    if foreground(&plan.device)?.split('/').next() != Some(plan.package.as_str()) {
        return Err("App launch not verified. Recovery retained; inspect the TV.".into());
    }
    Ok(format!(
        "Opened {}. Return to previous TV design is available; Remotif did not clear app data or reconfigure settings.",
        plan.package
    ))
}
fn restore(device: &str) -> Result<String, String> {
    let bytes = std::fs::read(path()).map_err(|_| "No app handover recovery is available.")?;
    if bytes.len() > 16384 {
        return Err("Recovery record exceeds its bound; preserve it.".into());
    }
    let plan: Plan =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid recovery record; preserve it.")?;
    if plan.device != device
        || plan.owner != crate::tv_controls::tv_owner(device)?
        || !owned(&plan.previous)
    {
        return Err("Recovery device/owner mismatch. Nothing changed.".into());
    }
    let document = if plan.design_kind == "design_v1" {
        crate::design_home::status(device)?
            .document
            .ok_or("Stored design disappeared; recovery retained.")?
    } else {
        return Err("Unknown recovery renderer; preserve record.".into());
    };
    use sha2::{Digest, Sha256};
    let digest = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&document).map_err(|e| e.to_string())?)
    );
    if digest != plan.design_sha256 {
        return Err(
            "The previous design changed. Return did not replace it; recovery retained.".into(),
        );
    }
    let current = foreground(device)?;
    if current != plan.previous {
        if current.split('/').next() != Some(plan.package.as_str()) {
            return Err(
                "Another app is foreground. Return did not displace it; recovery retained.".into(),
            );
        }
        adb(
            device,
            &["shell", "am", "start", "-W", "-n", &plan.previous],
        )?;
    }
    if foreground(device)? != plan.previous {
        return Err("Previous TV screen not verified; recovery retained.".into());
    }
    std::fs::rename(
        path(),
        crate::native::data().join(format!(
            "app-open-recovered-{}.json",
            crate::agent_inbox::id()
        )),
    )
    .map_err(|_| "TV returned; recovery archival failed. Preserve the record.")?;
    Ok("Returned to the previous Remotif screen. Remotif did not change stored designs or clear app data.".into())
}
impl TvApp {
    pub(crate) fn app_open_controls(
        &mut self,
        package: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.runtime.state();
        let target = self
            .selected_tv(&state)
            .filter(|t| t.state == "device")
            .map(|t| t.id.clone());
        let enabled = self.agent_bridge.pending.is_none()
            && self.agent_bridge.home_pending.is_none()
            && self.agent_bridge.design_pending.is_none()
            && self.runtime.access == crate::runtime::DeviceAccess::Full
            && !state.demo
            && target.is_some()
            && !state.busy
            && !self.app_open.busy;
        let pending = self
            .agent_bridge
            .app_open_pending
            .as_ref()
            .map(|p| p.plan.clone())
            .or_else(|| self.app_open.pending.clone());
        div().flex().flex_col().gap(px(8.))
   .child(components::control("app-open-review","Review opening on TV...",components::ButtonKind::Secondary,enabled&&package.is_some()&&!path().exists()&&self.agent_bridge.app_open_pending.is_none()).on_click(cx.listener(move|this,_,_,cx|{
    let(Some(device),Some(package))=(target.clone(),package.clone())else{return};this.app_open.busy=true;let(tx,rx)=std::sync::mpsc::channel();std::thread::spawn(move||{let _=tx.send(prepare(&device,&package));});
    crate::designer::poll(cx,rx,|app,result,cx|{app.app_open.busy=false;match result{Ok(plan)=>{app.app_open.pending=Some(plan);app.app_open.message=None},Err(e)=>app.app_open.message=Some(e)}cx.notify();});cx.notify();
   })))
   .when_some(pending,|d,plan|{
        let returning=plan.package==tvadb::LAUNCHER;
        d.child(ui::meta(if returning{
            "Open Remotif Home on this TV? This is the launcher's own recovery/post-update handoff. It uses the installed HOME activity, keeps the saved design and default HOME unchanged, and does not clear app data."
        }else{
            "Open this app on this TV? This replaces the visible screen, not its saved design. Saved designs remain intact; Remotif does not clear app data. The app may use its normal account/network access. Return reopens the prior Remotif screen."
        }))
        .child(components::control("app-open-confirm",if returning{"Open Remotif Home"}else{"Open app on TV"},components::ButtonKind::Primary,enabled).on_click(cx.listener(move|this,_,_,cx|{if this.agent_bridge.app_open_pending.is_some(){this.agent_bridge.confirm_app_open(&this.runtime);cx.notify();return}let Some(plan)=this.app_open.pending.take()else{return};if !this.selected_tv(&this.runtime.state()).is_some_and(|tv|tv.id==plan.device&&tv.state=="device"){this.app_open.message=Some("Selected TV changed; prepare a new review.".into());cx.notify();return}this.app_open_work(cx,move||execute(&plan));})))
        .child(components::control("app-open-cancel","Cancel",components::ButtonKind::Secondary,enabled).on_click(cx.listener(|this,_,_,cx|{this.app_open.pending=None;this.agent_bridge.cancel_app_open();this.app_open.message=Some("App opening cancelled. Nothing opened.".into());cx.notify();})))
   })
   .when(path().exists(),|d|d.child(components::control("app-open-return","Return to previous TV design",components::ButtonKind::Secondary,enabled).on_click(cx.listener(|this,_,_,cx|{let state=this.runtime.state();let Some(device)=this.selected_tv(&state).map(|t|t.id.clone())else{return};this.app_open_work(cx,move||restore(&device));}))))
   .when_some(self.app_open.message.clone().or_else(||if self.agent_bridge.app_open_pending.is_some()||self.agent_bridge.message.starts_with("App opening") {Some(self.agent_bridge.message.clone())}else{None}),|d,text|d.child(ui::meta(text)))
   .into_any_element()
    }
    fn app_open_work(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) {
        if self.runtime.access != crate::runtime::DeviceAccess::Full
            || self.runtime.state().busy
            || self.app_open.busy
        {
            return;
        }
        let (_, guard) = match crate::tv_controls::begin_mutation(&self.runtime) {
            Ok(value) => value,
            Err(e) => {
                self.app_open.message = Some(e);
                cx.notify();
                return;
            }
        };
        self.app_open.busy = true;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _guard = guard;
            let _ = tx.send(work());
        });
        crate::designer::poll(cx, rx, |app, result, cx| {
            app.app_open.busy = false;
            app.app_open.message = Some(match result {
                Ok(s) => s,
                Err(e) => e,
            });
            app.designs.current = None;
            app.designs_refresh_current(cx);
            cx.notify();
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::return_home_package;

    #[test]
    fn only_remotif_itself_may_return_from_a_foreign_foreground() {
        assert!(return_home_package(tvadb::LAUNCHER));
        assert!(!return_home_package("com.netflix.ninja"));
        assert!(!return_home_package("com.google.android.apps.tv.launcherx"));
    }
}
