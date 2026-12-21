//! Looping video that a design names (`shader.video`) and where it lives on the TV.
//!
//! Built-in designs that need footage ship it inside the app ([`BUNDLED`]). Previewing such a design
//! reports the media in its summary, and confirming it stages the file as part of the same reviewed apply,
//! before any setting is written, after checking the TV has the free space Android needs.
use serde_json::Value;

use crate::Tv;
use tvadb::Transport;

/// The launcher's app-specific external files folder for media, writable through adb.
pub const DIR: &str = "/sdcard/Android/data/dev.remotif.launcher/files/media";
/// Android's low-storage threshold is a tenth of the storage, at most this much; below it installs
/// are refused and the system slows down. Many TVs have only 4 GB.
pub const ANDROID_THRESHOLD_MAX: u64 = 500 * 1024 * 1024;
/// Headroom on top of that threshold: one launcher update and its caches.
pub const HEADROOM: u64 = 32 * 1024 * 1024;

/// Footage shipped for built-in designs: (media id, MP4 bytes). `schema/media/<id>.mp4`.
pub const BUNDLED: [(&str, &[u8]); 1] = [(
    "reactor-hall",
    include_bytes!("../../../../schema/media/reactor-hall.mp4"),
)];

pub fn bundled(id: &str) -> Option<&'static [u8]> {
    BUNDLED.iter().find(|(name, _)| *name == id).map(|(_, bytes)| *bytes)
}

/// `(total, free)` bytes from `df -k` output.
pub fn parse_df(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().rev().find(|l| l.split_whitespace().count() >= 5)?;
    let parts: Vec<&str> = line.split_whitespace().collect();
    let total = parts.get(1)?.parse::<u64>().ok()? * 1024;
    let free = parts.get(3)?.parse::<u64>().ok()? * 1024;
    Some((total, free))
}

/// Free space that must remain after staging: Android's low-storage threshold (a tenth of the
/// storage, at most 500 MiB) plus [`HEADROOM`].
pub fn reserve(total: u64) -> u64 {
    (total / 10).min(ANDROID_THRESHOLD_MAX) + HEADROOM
}

/// `ls -l` lines (`perms links owner group size date time name`) as (name, bytes).
pub fn parse_ls(listing: &str) -> Vec<(String, u64)> {
    listing
        .lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 8 || !parts[0].starts_with('-') {
                return None;
            }
            Some((parts.last()?.to_string(), parts[4].parse().ok()?))
        })
        .collect()
}

/// The error for a staging that would leave too little free space, else None.
pub fn room_error(name: &str, size: u64, total: u64, free: u64, replaced: u64) -> Option<String> {
    let after = (free + replaced).saturating_sub(size);
    (after < reserve(total)).then(|| {
        format!(
            "Staging {name} ({} MB) would leave this TV with {} MB free of {} MB; it needs at least {} MB free to install updates and run smoothly. Delete staged media (list_media, delete_media) or free space on the TV, then try again.",
            size >> 20,
            after >> 20,
            total >> 20,
            reserve(total) >> 20
        )
    })
}

impl<T: Transport> Tv<T> {
    pub fn media_files(&mut self) -> Vec<(String, u64)> {
        parse_ls(&self.adb(&["shell", "ls", "-l", DIR]).unwrap_or_default())
    }

    pub fn storage(&mut self) -> Option<(u64, u64)> {
        parse_df(&self.adb(&["shell", "df", "-k", "/sdcard"]).ok()?)
    }

    /// Copies a bundled file to the TV and verifies its size. Nothing else is changed.
    pub fn stage_bundled(&mut self, id: &str) -> Result<(), String> {
        let bytes = bundled(id).ok_or_else(|| format!("No bundled media named {id}."))?;
        let name = format!("{id}.mp4");
        let existing = self.media_files();
        if existing.iter().any(|(n, size)| *n == name && *size == bytes.len() as u64) {
            return Ok(());
        }
        if let Some((total, free)) = self.storage() {
            let replaced = existing.iter().find(|(n, _)| *n == name).map_or(0, |(_, b)| *b);
            if let Some(error) = room_error(&name, bytes.len() as u64, total, free, replaced) {
                return Err(format!("{error} Nothing was changed."));
            }
        }
        std::fs::create_dir_all(&self.scratch)
            .map_err(|_| "Could not prepare the media upload. Nothing was changed.".to_string())?;
        let local = self.scratch.join(format!("media-{}.mp4", crate::id()));
        std::fs::write(&local, bytes).map_err(|_| "Could not prepare the media upload. Nothing was changed.".to_string())?;
        self.adb(&["shell", "mkdir", "-p", DIR])?;
        let remote = format!("{DIR}/{name}");
        let pushed = self.adb(&["push", &local.to_string_lossy(), &remote]);
        let _ = std::fs::remove_file(&local);
        pushed?;
        let stored = self.media_files().into_iter().find(|(n, _)| *n == name).map(|(_, b)| b);
        if stored != Some(bytes.len() as u64) {
            return Err(format!("The TV stored {stored:?} bytes of {name}, expected {}. The design was not applied.", bytes.len()));
        }
        Ok(())
    }
}

/// The `media` entry of a design summary for a built-in's footage.
pub fn summary_entry(id: &str, bytes: u64, action: &str) -> Value {
    serde_json::json!({"id": id, "bytes": bytes, "bundled": true, "action": action})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn df_reserve_and_room() {
        let text = "Filesystem 1K-blocks Used Available Use% Mounted on\n/dev/fuse 4277040 3881000 211764 95% /storage/emulated\n";
        let (total, free) = parse_df(text).unwrap();
        assert_eq!(reserve(total), total / 10 + HEADROOM, "a 4 GB TV: a tenth plus headroom");
        assert_eq!(reserve(64 << 30), ANDROID_THRESHOLD_MAX + HEADROOM, "a large disk: the 500 MiB cap plus headroom");
        assert!(room_error("a.mp4", 12 << 20, total, free, 0).is_some(), "211 MB free is below the reserve");
        assert!(room_error("a.mp4", 12 << 20, total, 486 << 20, 0).is_none(), "486 MB free leaves room for 12 MB");
        assert!(room_error("a.mp4", 40 << 20, total, 486 << 20, 0).is_some());
        assert!(room_error("a.mp4", 12 << 20, total, 455 << 20, 12 << 20).is_none(), "a replaced file frees its bytes");
    }

    #[test]
    fn ls_lines_and_the_bundle() {
        let text = "total 12\n-rw-rw---- 1 u0_a1 sdcard_rw 12900000 2026-10-26 17:34 reactor-hall.mp4\ndrwxrwx--x 2 u0_a1 sdcard_rw 4096 2026-10-26 17:34 sub\n";
        assert_eq!(parse_ls(text), vec![("reactor-hall.mp4".to_string(), 12_900_000)]);
        assert!(bundled("reactor-hall").is_some_and(|b| b.len() > 1_000_000 && &b[4..8] == b"ftyp"));
        assert!(bundled("nope").is_none());
    }
}
