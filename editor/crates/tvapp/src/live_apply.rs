//! Push a real Home layout to the connected TV. config.xml stays the default.
use super::native;
use crate::runtime::Runtime;
use crate::tv_controls::{
    begin_mutation, load_record, read_setting, recovery_path, save_record, saved_setting, tv_owner,
    write_setting,
};
use std::time::Duration;
use tvadb::Transport;

const MORNING: &str = "{\"dock\":[\"com.spotify.tv.android\",\"com.netflix.ninja\",\"tv.twitch.android.app\",\"com.plexapp.android\"],\"homeColor\":\"#10243F\",\"backdropSource\":\"solid\",\"backdropColor\":\"#10243F\",\"showQuote\":true,\"quote\":\"Your TV, your way.\",\"quoteBy\":\"Remotif\"}";

pub(super) fn morning_hex() -> String {
    hex(MORNING.as_bytes())
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0xf) as usize] as char);
    }
    out
}

fn adb(device: &str, args: &[&str]) -> Result<String, String> {
    let mut argv = vec![
        "-P".into(),
        tvadb::SERVER_PORT.to_string(),
        "-s".into(),
        device.into(),
    ];
    argv.extend(args.iter().map(|arg| (*arg).to_string()));
    let bytes = native::NativeTransport::new()
        .run(&argv)
        .map_err(|error| error)?;
    String::from_utf8(bytes)
        .map(|text| text.trim().to_string())
        .map_err(|_| "The TV returned unreadable text.".into())
}

impl Runtime {
    /// Change only an already-installed launcher's layout and screensaver.
    /// Home installation/default-role changes belong to the setup workflow.
    pub fn push_home(&self, undo: bool) {
        let (device, guard) = match begin_mutation(self) {
            Ok(target) => target,
            Err(error) => {
                *self.note.lock().unwrap() = error;
                return;
            }
        };
        *self.note.lock().unwrap() = "working".into();
        let this = self.clone();
        std::thread::spawn(move || {
            let _guard = guard;
            let result = (|| {
                let owner = tv_owner(&device)?;
                let path = recovery_path(&device, "home-layout");
                let packages = adb(
                    &device,
                    &[
                        "shell",
                        "pm",
                        "list",
                        "packages",
                        "--user",
                        "0",
                        tvadb::LAUNCHER,
                    ],
                )?;
                if !packages
                    .lines()
                    .any(|line| line.trim() == format!("package:{}", tvadb::LAUNCHER))
                {
                    return Err("Install Remotif Home through the reviewed setup first. This action only changes an installed Home layout.".into());
                }
                let applied_layout = Some(morning_hex());
                let applied_dream =
                    Some(format!("{}/com.gathin.tvhome.TvHomeDream", tvadb::LAUNCHER));
                let record = if undo || path.exists() {
                    load_record(&path, &owner)?
                } else {
                    let record = serde_json::json!({
                        "version": 1,
                        "owner": owner,
                        "before": {
                            "remotif_home": read_setting(&device, "global", "remotif_home")?,
                            "screensaver_components": read_setting(&device, "secure", "screensaver_components")?
                        }
                    });
                    save_record(&path, &record)?;
                    record
                };
                let layout_before = saved_setting(&record["before"], "remotif_home")?;
                let dream_before = saved_setting(&record["before"], "screensaver_components")?;
                // Preflight both fields before touching either; partial applies
                // remain undoable, unrelated subsequent edits remain protected.
                for (namespace, key, before, applied) in [
                    ("global", "remotif_home", &layout_before, &applied_layout),
                    (
                        "secure",
                        "screensaver_components",
                        &dream_before,
                        &applied_dream,
                    ),
                ] {
                    let current = read_setting(&device, namespace, key)?;
                    if &current != before && &current != applied {
                        return Err("The Home layout or screensaver changed outside this action. Its backup is retained; nothing was changed.".into());
                    }
                }
                if tv_owner(&device)? != owner {
                    return Err("The TV changed before the action. Nothing was changed.".into());
                }
                write_setting(
                    &device,
                    "global",
                    "remotif_home",
                    if undo {
                        &layout_before
                    } else {
                        &applied_layout
                    },
                )?;
                write_setting(
                    &device,
                    "secure",
                    "screensaver_components",
                    if undo { &dream_before } else { &applied_dream },
                )?;
                adb(&device, &["shell", "am", "force-stop", tvadb::LAUNCHER])?;
                std::thread::sleep(Duration::from_millis(400));
                let started = adb(&device, &["shell", "am", "start", "-n", &tvadb::activity()])?;
                if started.to_ascii_lowercase().contains("error") {
                    return Err("The settings were saved, but Remotif Home did not open. The exact Undo record is retained.".into());
                }
                if undo {
                    std::fs::remove_file(path).map_err(|_| "The saved layout and screensaver were restored, but the recovery record could not be cleared. Retry Undo to finish.")?;
                }
                Ok::<_, String>(())
            })();
            let message = match result {
                Ok(()) if undo => "The saved Home layout and screensaver selection were restored and verified. Default Home was left unchanged.".into(),
                Ok(()) => "Night-sky layout and screensaver settings verified. Default Home was left unchanged. Undo is saved for this TV.".into(),
                Err(error) => error,
            };
            *this.note.lock().unwrap() = message.clone();
            this.shared.lock().unwrap().detail = message;
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn morning_layout_is_compact_hex() {
        let hex = super::morning_hex();
        assert_eq!(hex.len() % 2, 0);
        assert!(hex.starts_with("7b"));
        assert!(
            !hex.chars()
                .any(|ch| ch.is_whitespace() || ch == '"' || ch == '#')
        );
    }
}
