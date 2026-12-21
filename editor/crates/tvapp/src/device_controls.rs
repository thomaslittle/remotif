//! Fixed read-only Android settings-intent discovery. No caller-supplied shell/URI.
use super::*;
use serde_json::{Value, json};
use tvadb::Transport;

#[derive(Default)]
pub(crate) struct ControlsView {
    device: Option<String>,
    loading: bool,
    result: Option<Result<Value, String>>,
}
const INTENTS: &[(&str, &str)] = &[
    ("Settings", "android.settings.SETTINGS"),
    ("Display", "android.settings.DISPLAY_SETTINGS"),
    ("Sound", "android.settings.SOUND_SETTINGS"),
    ("Date & time", "android.settings.DATE_SETTINGS"),
    ("Applications", "android.settings.APPLICATION_SETTINGS"),
];
fn query(device: &str, args: &[&str]) -> Result<String, String> {
    let mut argv = vec![
        "-P".into(),
        tvadb::SERVER_PORT.to_string(),
        "-s".into(),
        device.into(),
        "shell".into(),
    ];
    argv.extend(args.iter().map(|s| s.to_string()));
    let bytes = crate::native::NativeTransport::new().run(&argv)?;
    if bytes.len() > 32768 {
        return Err("Device query exceeded its bound.".into());
    }
    String::from_utf8(bytes)
        .map(|s| s.trim().to_owned())
        .map_err(|_| "Unreadable device reply.".into())
}
pub(crate) fn read(device: &str) -> Result<Value, String> {
    let owner = crate::tv_controls::tv_owner(device)?;
    let build = query(device, &["getprop", "ro.build.fingerprint"])?;
    let api = query(device, &["getprop", "ro.build.version.sdk"])?;
    let mut entries = Vec::new();
    for (label, action) in INTENTS {
        let result = query(
            device,
            &[
                "cmd",
                "package",
                "resolve-activity",
                "--components",
                "--user",
                "0",
                "-a",
                action,
            ],
        );
        let (state, component, reason) = match result {
            Ok(text) if text == "No activity found" => (
                "unavailable",
                None,
                "No matching activity was resolved on this device.",
            ),
            Ok(text) => match tvadb::home_safety::resolved(&text) {
                Ok(value)
                    if !value.contains("ResolverActivity") && !value.contains("FallbackHome") =>
                {
                    (
                        "resolved",
                        Some(value),
                        "A handler resolved through existing ADB access. Launch/permission and visual behavior are not qualified.",
                    )
                }
                _ => (
                    "unverified",
                    None,
                    "Ambiguous, chooser or unsupported resolver reply; no operation advertised.",
                ),
            },
            Err(_) => (
                "unverified",
                None,
                "Device resolver query failed; no handler inferred from API level or brand.",
            ),
        };
        entries.push(json!({"id":action,"label":label,"min_api":1,"state":state,"component":component,"reason":reason,"access_tier":"adb_developer_read","execution_implemented":false,"fallback":"Use the TV remote's Settings menu.","source":format!("https://developer.android.com/reference/android/provider/Settings#ACTION_{}",action.strip_prefix("android.settings.").unwrap_or("SETTINGS"))}));
    }
    if owner != crate::tv_controls::tv_owner(device)?
        || build != query(device, &["getprop", "ro.build.fingerprint"])?
    {
        return Err("Device identity/build changed during discovery; refresh before use.".into());
    }
    Ok(
        json!({"schema_version":"1.0.0","device":device,"android_api":api,"build_fingerprint":build,"read_only":true,"observed_at_unix":crate::agent_inbox::now(),"fresh_read_required":true,"entries":entries,"scope":"Handler discovery only. No settings opened, permissions granted, persistent capabilities saved or arbitrary intent execution exposed."}),
    )
}
pub(crate) fn read_app_launchers(device: &str) -> Result<Value, String> {
    let owner = crate::tv_controls::tv_owner(device)?;
    let build = query(device, &["getprop", "ro.build.fingerprint"])?;
    let text = query(
        device,
        &[
            "cmd",
            "package",
            "query-activities",
            "--components",
            "--user",
            "0",
            "-a",
            "android.intent.action.MAIN",
            "-c",
            "android.intent.category.LEANBACK_LAUNCHER",
        ],
    )?;
    let mut components = std::collections::BTreeSet::new();
    if text != "No activities found" && !text.is_empty() {
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let component = tvadb::home_safety::resolved(line)
                .map_err(|_| "Unrecognized launcher query reply; no apps inferred.")?;
            if component.contains("ResolverActivity") || component.contains("FallbackHome") {
                return Err("A chooser is not an app launch target.".into());
            }
            components.insert(component);
        }
    }
    if owner != crate::tv_controls::tv_owner(device)?
        || build != query(device, &["getprop", "ro.build.fingerprint"])?
    {
        return Err("Device changed during app discovery. Refresh before use.".into());
    }
    let count = components.len();
    let entries:Vec<_>=components.into_iter().take(128).map(|component|json!({"package":component.split('/').next().unwrap_or(""),"component":component,"state":"resolved","execution_implemented":true,"execution_qualified":false,"request_tool":"request_app_open","confirmation":"native_apps_inspector","access_tier":"adb_developer_read","reason":"Actual MAIN/LEANBACK_LAUNCHER target; permission and launch behavior remain unqualified."})).collect();
    Ok(
        json!({"schema_version":"1.0.0","device":device,"build_fingerprint":build,"observed_at_unix":crate::agent_inbox::now(),"read_only":true,"fresh_read_required":true,"category_min_api":21,"total":count,"truncated":count>entries.len(),"entries":entries,"scope":"Installed TV launcher declarations, not all apps, deep links, streaming content or account access. No app opened.","source":"https://developer.android.com/reference/android/content/Intent#CATEGORY_LEANBACK_LAUNCHER"}),
    )
}

impl TvApp {
    pub(crate) fn app_launchers_panel(
        &mut self,
        state: &State,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let target = self
            .selected_tv(state)
            .filter(|t| t.state == "device")
            .map(|t| t.id.clone());
        if self.app_launchers.device != target {
            self.app_launchers = ControlsView {
                device: target.clone(),
                ..Default::default()
            };
        }
        let summary = self.app_launchers.result.as_ref().map(|r| match r {
            Ok(v) => format!(
                "{} TV launch targets found. Opening has not been tested. {}",
                v["total"],
                v["entries"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .take(6)
                    .filter_map(|e| e["package"].as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Err(e) => e.clone(),
        });
        ui::card().p(px(CARD_PAD)).flex_shrink_0().flex().flex_col().gap(px(6.))
   .child(ui::heading("Apps with TV launch targets"))
   .child(ui::meta("Read this TV's launcher declarations. Nothing opens; accounts and content are not accessed. Refresh after reconnect or app updates."))
   .child(div().flex().child(components::control("app-launchers-read",if self.app_launchers.loading{"Checking..."}else{"Check TV app entry points"},components::ButtonKind::Secondary,target.is_some()&&!state.busy&&!self.app_launchers.loading).on_click(cx.listener(move|this,_,_,cx|{
    let Some(device)=target.clone() else{return};this.app_launchers.loading=true;let(tx,rx)=std::sync::mpsc::channel();let observed=device.clone();std::thread::spawn(move||{let _=tx.send(read_app_launchers(&observed));});
    crate::designer::poll(cx,rx,move|app,result,cx|{if app.app_launchers.device.as_ref()==Some(&device){app.app_launchers.loading=false;app.app_launchers.result=Some(result);}cx.notify();});cx.notify();
   }))))
   .when_some(summary,|d,text|d.child(ui::meta(text)))
   .into_any_element()
    }
    pub(crate) fn device_controls_panel(
        &mut self,
        state: &State,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let target = self
            .selected_tv(state)
            .filter(|t| t.state == "device")
            .map(|t| t.id.clone());
        if self.device_controls.device != target {
            self.device_controls = ControlsView {
                device: target.clone(),
                ..Default::default()
            };
        }
        let rows = self.device_controls.result.as_ref().map(|r| match r {
            Ok(value) => value["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| {
                    format!(
                        "{}: {}",
                        e["label"].as_str().unwrap_or(""),
                        match e["state"].as_str() {
                            Some("resolved") => "entry point found (opening unverified)",
                            Some("unavailable") => "no entry point found",
                            _ => "not verified",
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join("  |  "),
            Err(e) => e.clone(),
        });
        ui::card().p(px(CARD_PAD)).flex_shrink_0().flex().flex_col().gap(px(6.))
   .child(ui::heading("TV settings support"))
   .child(ui::meta("Check this device's settings entry points. Read-only snapshot; nothing opens or changes. Refresh after reconnect or firmware changes."))
   .child(div().flex().child(components::control("device-controls-read",if self.device_controls.loading{"Checking..."}else{"Check settings support"},components::ButtonKind::Secondary,target.is_some()&&!state.busy&&!self.device_controls.loading).on_click(cx.listener(move|this,_,_,cx|{
    let Some(device)=target.clone() else{return};this.device_controls.loading=true;let (tx,rx)=std::sync::mpsc::channel();let observed=device.clone();
    std::thread::spawn(move||{let _=tx.send(read(&observed));});
    crate::designer::poll(cx,rx,move|app,result,cx|{if app.device_controls.device.as_ref()==Some(&device){app.device_controls.loading=false;app.device_controls.result=Some(result);}cx.notify();});cx.notify();
   }))))
   .when_some(rows,|d,rows|d.child(ui::meta(rows)))
   .into_any_element()
    }
}
