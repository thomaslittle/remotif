//! Actual saved TV captures, independent of the last status message.
use std::path::PathBuf;
#[derive(Default, Clone)]
pub struct CaptureState {
    pub loading: bool,
    pub message: String,
}
pub struct Capture {
    pub path: PathBuf,
    pub name: String,
    pub thumbnail: PathBuf,
    pub clip: bool,
}
pub fn directory() -> PathBuf {
    crate::native::data().join("captures")
}
pub fn list() -> Vec<Capture> {
    let Ok(entries) = std::fs::read_dir(directory()) else {
        return Vec::new();
    };
    let mut files = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let meta = entry.metadata().ok()?;
            let ext = path.extension()?.to_str()?;
            if !meta.is_file() || !matches!(ext, "png" | "mp4") {
                return None;
            }
            Some((
                meta.modified().ok(),
                Capture {
                    name: path.file_name()?.to_string_lossy().into_owned(),
                    thumbnail: {
                        let thumb = directory().join(".thumbs").join(path.file_name()?);
                        if thumb.is_file() { thumb } else { path.clone() }
                    },
                    clip: ext == "mp4",
                    path,
                },
            ))
        })
        .collect::<Vec<_>>();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files.truncate(48);
    files.into_iter().map(|(_, file)| file).collect()
}
