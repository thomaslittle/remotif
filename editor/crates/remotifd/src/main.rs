//! CLI entry point for the Remotif LAN bridge.

use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;

use remotifd::Config;

const USAGE: &str = "\
Remotif bridge - control the selected TV from a phone on the same network.

Usage: remotifd [options]

Options:
  --bind <ip>        Listen address (default 0.0.0.0, LAN only)
  --port <port>      Listen port (default 8787)
  --token <token>    Pairing token; random per run when omitted
  --device <id>      Exact adb transport id; without it one TV is auto-selected
  --demo             Explicit offline demo TV; no device is contacted
  --web-dir <path>   Built web app directory (default web/dist)
  --data-dir <path>  Bridge data (cleanup backups, Motif threads)
  --recovery-dir <path>  Exact design/Home/routine Undo records (default: --data-dir)
  --adb <path>       adb executable (same -P 5038 server as Remotif)
  --scrcpy-server <path>  Verified scrcpy 3.3.4 server for 30-60 fps live video
  --help             Show this help

The normal path controls the connected TV. The bridge serves the built web
app and a versioned JSON API. It does not accept arbitrary shell commands,
TV addresses or credentials.
";

#[tokio::main]
async fn main() {
    let config = match parse(std::env::args().skip(1).collect()) {
        Ok(Some(config)) => config,
        Ok(None) => {
            println!("{USAGE}");
            return;
        }
        Err(error) => {
            eprintln!("remotifd: {error}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    if let Err(error) = remotifd::serve(config).await {
        eprintln!("remotifd: {error}");
        std::process::exit(1);
    }
}

fn parse(args: Vec<String>) -> Result<Option<Config>, String> {
    let mut config = Config {
        bind: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        port: 8787,
        token: Config::new_token(),
        device: None,
        demo: false,
        web_dir: remotifd::config::default_web_dir(),
        data_dir: remotifd::config::default_data_dir(),
        recovery_dir: PathBuf::new(),
        adb: None,
        scrcpy: None,
    };
    let mut args = args.into_iter().peekable();
    let mut recovery_dir: Option<PathBuf> = None;
    while let Some(argument) = args.next() {
        let value = |args: &mut std::iter::Peekable<std::vec::IntoIter<String>>| {
            args.next()
                .ok_or_else(|| format!("{argument} needs a value."))
        };
        match argument.as_str() {
            "--help" | "-h" => return Ok(None),
            "--demo" => config.demo = true,
            "--bind" => {
                config.bind = value(&mut args)?
                    .parse()
                    .map_err(|_| "--bind needs an IP address, such as 0.0.0.0.".to_string())?;
            }
            "--port" => {
                config.port = value(&mut args)?
                    .parse()
                    .map_err(|_| "--port needs a number between 1 and 65535.".to_string())?;
                if config.port == 0 {
                    return Err("--port needs a number between 1 and 65535.".into());
                }
            }
            "--token" => {
                let token = value(&mut args)?;
                if token.len() < 4
                    || token.len() > 64
                    || !token
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"-_.!".contains(&byte))
                {
                    return Err("--token needs 4-64 letters, digits, or - _ . ! characters.".into());
                }
                config.token = token;
            }
            "--device" => {
                let device = value(&mut args)?;
                if device.is_empty() || device.len() > 200 || device.contains(['\0', '\n', '\r']) {
                    return Err("--device needs one adb transport id.".into());
                }
                config.device = Some(device);
            }
            "--web-dir" => config.web_dir = PathBuf::from(value(&mut args)?),
            "--data-dir" => config.data_dir = PathBuf::from(value(&mut args)?),
            "--recovery-dir" => recovery_dir = Some(PathBuf::from(value(&mut args)?)),
            "--adb" => config.adb = Some(PathBuf::from(value(&mut args)?)),
            "--scrcpy-server" => config.scrcpy = Some(PathBuf::from(value(&mut args)?)),
            other => return Err(format!("Unknown option: {other}")),
        }
    }
    config.recovery_dir = recovery_dir.unwrap_or_else(|| config.data_dir.clone());
    Ok(Some(config))
}
