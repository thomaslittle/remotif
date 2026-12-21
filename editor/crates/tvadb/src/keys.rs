//! One remote-key allowlist for every Remotif client.
//!
//! The desktop remote uses the human labels; the LAN bridge uses stable
//! protocol names. Both resolve through this module, so a key can never be
//! available to one client and silently missing from the other.

/// Map a remote-pad label used by the desktop UI to one Android key.
/// Unknown labels and Power (desktop policy) are refused.
pub fn keycode_for(label: &str) -> Result<&'static str, String> {
    Ok(match label {
        "Up" => "KEYCODE_DPAD_UP",
        "Down" => "KEYCODE_DPAD_DOWN",
        "Left" => "KEYCODE_DPAD_LEFT",
        "Right" => "KEYCODE_DPAD_RIGHT",
        "OK" => "KEYCODE_DPAD_CENTER",
        "Back" => "KEYCODE_BACK",
        "Home" => "KEYCODE_HOME",
        "Wake TV" => "KEYCODE_WAKEUP",
        "Menu" => "KEYCODE_MENU",
        "Channel up" => "KEYCODE_CHANNEL_UP",
        "Channel down" => "KEYCODE_CHANNEL_DOWN",
        "Volume down" => "KEYCODE_VOLUME_DOWN",
        "Volume up" => "KEYCODE_VOLUME_UP",
        "Mute" => "KEYCODE_VOLUME_MUTE",
        "Play or pause" => "KEYCODE_MEDIA_PLAY_PAUSE",
        "Rewind" => "KEYCODE_MEDIA_REWIND",
        "Fast forward" => "KEYCODE_MEDIA_FAST_FORWARD",
        "Power" => return Err("Power stays on the TV's own remote.".into()),
        _ => return Err(format!("That key is not on the remote. ({label})")),
    })
}

/// Keys the LAN bridge accepts. The bridge is a second remote, so it includes
/// Power; the desktop UI keeps its existing policy above.
pub const BRIDGE_KEYS: [&str; 16] = [
    "up",
    "down",
    "left",
    "right",
    "ok",
    "back",
    "home",
    "menu",
    "volume_up",
    "volume_down",
    "mute",
    "play_pause",
    "rewind",
    "fast_forward",
    "power",
    "wake",
];

/// Map a stable protocol key name to exactly one Android keycode.
pub fn bridge_keycode(name: &str) -> Result<&'static str, String> {
    Ok(match name {
        "up" => "KEYCODE_DPAD_UP",
        "down" => "KEYCODE_DPAD_DOWN",
        "left" => "KEYCODE_DPAD_LEFT",
        "right" => "KEYCODE_DPAD_RIGHT",
        "ok" => "KEYCODE_DPAD_CENTER",
        "back" => "KEYCODE_BACK",
        "home" => "KEYCODE_HOME",
        "menu" => "KEYCODE_MENU",
        "volume_up" => "KEYCODE_VOLUME_UP",
        "volume_down" => "KEYCODE_VOLUME_DOWN",
        "mute" => "KEYCODE_VOLUME_MUTE",
        "play_pause" => "KEYCODE_MEDIA_PLAY_PAUSE",
        "rewind" => "KEYCODE_MEDIA_REWIND",
        "fast_forward" => "KEYCODE_MEDIA_FAST_FORWARD",
        "power" => "KEYCODE_POWER",
        "wake" => "KEYCODE_WAKEUP",
        _ => return Err(format!("Unknown remote key: {name}")),
    })
}
