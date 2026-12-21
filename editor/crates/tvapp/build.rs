use std::{collections::HashMap, env, fs, path::PathBuf};
fn main() {
    let path = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .join("../../../schema/ui-theme.properties");
    println!("cargo:rerun-if-changed={}", path.display());
    let source = fs::read_to_string(path).expect("shared UI tokens");
    let values: HashMap<_, _> = source
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with('#') {
                None
            } else {
                line.split_once('=')
            }
        })
        .collect();
    let mut output = String::from("// Generated from schema/ui-theme.properties.\n");
    // Only the launcher-shared tokens the desktop uses; the desktop shell's own
    // brief tokens live in theme.rs.
    for (name, key) in [
        ("SURFACE_0", "color.surface0"),
        ("ON_PRIMARY", "color.on_primary"),
        ("PREVIEW", "color.preview"),
        ("PRESSED", "color.pressed"),
        ("TEXT_1", "color.text"),
        ("GREEN", "color.success"),
        ("ERROR", "color.danger"),
        ("ACCENT", "color.accent"),
    ] {
        let color = u32::from_str_radix(values[key], 16).unwrap() & 0xffffff;
        output.push_str(&format!("pub const {name}:u32=0x{color:06x};\n"));
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("ui_theme.rs"),
        output,
    )
    .unwrap();
    let icon =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("assets/icons/remotif.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    #[cfg(windows)]
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon(icon.to_str().unwrap());
        resource.set("ProductName", "Remotif");
        resource.set("FileDescription", "Remotif");
        resource.compile().expect("embed Remotif Windows icon");
    }
}
