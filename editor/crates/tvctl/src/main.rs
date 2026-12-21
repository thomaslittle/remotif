//! Development hardware entrypoint. Calls the same Engine used by the GPUI runtime.
mod mcp;
mod mcp_http;
#[path = "../../tvapp/src/native.rs"]
mod native;
use tvadb::{Engine, Options, Preset, Snapshot};
fn value(args: &[String], key: &str) -> Option<String> {
    args.iter()
        .position(|a| a == key)
        .and_then(|i| args.get(i + 1))
        .cloned()
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
fn run() -> Result<(), String> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let command = args.first().map(String::as_str).unwrap_or("help");
    if command == "mcp-http" {
        if args.len() != 1 {
            return Err(
                "tvctl mcp-http takes no arguments. Select the TV in the native Remotif app."
                    .into(),
            );
        }
        return mcp_http::serve();
    }
    if command == "mcp" {
        if args.len() != 1 {
            return Err(
                "tvctl mcp takes no arguments. Select the TV in the native Remotif app.".into(),
            );
        }
        return mcp::serve();
    }
    if command == "export" {
        let before = value(&args, "--before").ok_or("Pass --before <PNG>.")?;
        let after = value(&args, "--after").ok_or("Pass --after <PNG>.")?;
        let count = value(&args, "--count")
            .unwrap_or("0".into())
            .parse::<usize>()
            .map_err(|e| e.to_string())?;
        let elapsed = value(&args, "--elapsed")
            .unwrap_or("0".into())
            .parse::<u64>()
            .map_err(|e| e.to_string())?;
        let card = std::path::Path::new(&after)
            .parent()
            .unwrap()
            .join("before-after.png");
        let verified_home = args.iter().any(|a| a == "--verified-home");
        native::compose(&before, &after, &card, count, elapsed, verified_home)?;
        println!("Card: {}", card.display());
        if args.iter().any(|a| a == "--video") {
            let video = native::export_video(
                std::path::Path::new(&before),
                std::path::Path::new(&after),
                count,
                elapsed,
                verified_home,
            )?;
            println!("Video: {}", video.display());
        }
        return Ok(());
    }
    if command == "copy" {
        let caption = value(&args, "--caption").unwrap_or_else(|| tvadb::brand::HOOK.into());
        if let Some(path) = value(&args, "--image") {
            native::copy_card(std::path::Path::new(&path), &caption)?;
        } else {
            native::copy_text(&caption)?;
        }
        println!(
            "Copied locally. Some apps accept only one format; copy caption separately if needed."
        );
        return Ok(());
    }
    if command == "restore" {
        let path = value(&args, "--snapshot")
            .or_else(|| native::latest().map(|(_, p)| p.to_string_lossy().into_owned()))
            .ok_or("restore requires --snapshot <file>")?;
        let snapshot: Snapshot =
            serde_json::from_slice(&std::fs::read(&path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let mut engine = Engine::new(
            native::NativeTransport::new(),
            native::Disk {
                directory: std::path::PathBuf::from(path)
                    .parent()
                    .unwrap()
                    .to_path_buf(),
            },
            snapshot.device.clone(),
        );
        engine.connect(&snapshot.device)?;
        engine.restore(&snapshot, |step| println!("{step}"))?;
        println!("Original TV state verified from snapshot alone.");
        return Ok(());
    }
    if !["plan", "apply"].contains(&command) {
        println!(
            "tvctl plan|apply --target <address:port> --preset light|clean|max --home on|off --dns on|off [--output plan.json]\ntvctl restore --snapshot <snapshot.json>"
        );
        return Ok(());
    }
    let target = value(&args, "--target").ok_or("Pass an explicit --target <address:port>.")?;
    let preset_name = value(&args, "--preset").unwrap_or("clean".into());
    let json = match preset_name.as_str() {
        "light" => include_str!("../../../../schema/presets/light.json"),
        "clean" => include_str!("../../../../schema/presets/clean.json"),
        "max" => include_str!("../../../../schema/presets/max.json"),
        _ => return Err("Choose light, clean or max.".into()),
    };
    let home = value(&args, "--home").as_deref() == Some("on");
    let dns = value(&args, "--dns").as_deref() == Some("on");
    let mut preset: Preset = serde_json::from_str(json).map_err(|e| e.to_string())?;
    preset.entries.retain(|e| home || e.category != "home");
    let mut engine = Engine::new(
        native::NativeTransport::new(),
        native::Disk::new(&target),
        target.clone(),
    );
    engine.connect(&target)?;
    let snapshot = engine.snapshot(&preset)?;
    let stock_home = preset
        .entries
        .iter()
        .filter(|e| {
            e.category == "home"
                && snapshot.enabled.contains(&e.package)
                && [
                    "com.google.android.apps.tv.launcherx",
                    "com.google.android.tvlauncher",
                ]
                .contains(&e.package.as_str())
        })
        .map(|e| e.package.clone())
        .collect::<Vec<_>>();
    let options = Options {
        install_home: home,
        disable_stock_home: home && !stock_home.is_empty(),
        stock_home,
        dns_host: if dns {
            Some("dns.adguard-dns.com".into())
        } else {
            None
        },
    };
    if command == "plan" {
        let candidates = engine.home_candidates()?;
        let assessment = tvadb::home_safety::assess(&candidates, &snapshot.home);
        let plan = serde_json::json!({"target":target,"preset":preset_name,"install_home":home,"private_dns":options.dns_host,"reversible_cleanup_targets":snapshot.changed,"stock_home_candidates":options.stock_home,"stock_home_disable_allowed":options.disable_stock_home&&assessment.allowed,"stock_home_keep_reason":assessment.keep_reason,"home_candidates":candidates,"existing_home_service_migration":"Only known com.gathin.tvhome HomeKeyService entry is replaced; all other services preserved","snapshot":snapshot});
        let text = serde_json::to_string_pretty(&plan).unwrap();
        if let Some(path) = value(&args, "--output") {
            std::fs::write(&path, &text).map_err(|e| e.to_string())?;
        }
        println!("{text}");
        return Ok(());
    }
    if !home && !dns && snapshot.changed.is_empty() {
        return Err("No selected changes apply to this TV. No changes were made.".into());
    }
    let apk = native::bundle().join(format!("{}-launcher.apk", tvadb::brand::SHORT_ID));
    if home && !apk.is_file() {
        return Err("The branded launcher APK is not staged beside tvctl.".into());
    }
    let start = std::time::Instant::now();
    let outcome = engine.apply_with_options(&preset, &apk.to_string_lossy(), &options, |step| {
        println!("{step}")
    })?;
    let count = outcome.changed.len() + outcome.snapshot.stock_home_changed.len();
    let elapsed = start.elapsed().as_secs();
    let composite = engine.storage.directory.join("before-after.png");
    native::compose(
        &outcome.before,
        &outcome.after,
        &composite,
        count,
        elapsed,
        outcome.snapshot.home_changed,
    )?;
    let result = serde_json::json!({"verified":true,"disabled_count":count,"elapsed_seconds":elapsed,"snapshot":engine.storage.directory.join("snapshot.json"),"before":outcome.before,"after":outcome.after,"composite":composite,"notes":outcome.notes});
    std::fs::write(
        engine.storage.directory.join("result.json"),
        serde_json::to_vec_pretty(&result).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    println!("{}", serde_json::to_string_pretty(&result).unwrap());
    Ok(())
}
