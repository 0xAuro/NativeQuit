//! One-time in-game feature alerts tracked under `<plugins_dir>/NativeSeries/NativeQuit/seen_features.txt`.
//!
//! Keeps seen-feature state outside `NativeQuit.ini` so `.asi`-only upgrades still show
//! one-time announcements without cluttering user config files.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use crate::log;
use crate::update_check::UpdateNotice;

pub const FEATURE_SAVE_BEFORE_QUIT: &str = "save_before_quit";

static HAS_PENDING: AtomicBool = AtomicBool::new(false);
static PENDING: Mutex<Option<(&'static str, PathBuf)>> = Mutex::new(None);

/// Returns `<plugin_dir>/NativeSeries/NativeQuit/seen_features.txt`.
pub fn state_path(plugin_dir: &Path) -> PathBuf {
    plugin_dir
        .join("NativeSeries")
        .join("NativeQuit")
        .join("seen_features.txt")
}

/// Returns `true` if `feature_id` is already recorded in `path`.
pub fn is_seen(path: &Path, feature_id: &str) -> bool {
    let Ok(contents) = fs::read_to_string(path) else {
        return false;
    };
    contents.lines().any(|line| line.trim() == feature_id)
}

/// Persists `feature_id` into `path` (creating parent directories as needed).
pub fn record_seen(path: &Path, feature_id: &str) -> std::io::Result<()> {
    if is_seen(path, feature_id) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{feature_id}")?;
    Ok(())
}

/// Queues the one-time `save_before_quit` feature alert if it has not been shown yet
/// and `save_before_quit` is currently enabled.
pub fn init(plugin_dir: Option<&Path>, save_before_quit_enabled: bool) {
    if !save_before_quit_enabled {
        return;
    }
    let Some(dir) = plugin_dir else {
        return;
    };
    let path = state_path(dir);
    if is_seen(&path, FEATURE_SAVE_BEFORE_QUIT) {
        return;
    }
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some((FEATURE_SAVE_BEFORE_QUIT, path));
    HAS_PENDING.store(true, Ordering::Release);
    log::line("NativeQuit: queued one-time feature alert (save_before_quit)");
}

pub fn has_pending() -> bool {
    HAS_PENDING.load(Ordering::Acquire)
}

pub fn peek_pending() -> Option<UpdateNotice> {
    if !has_pending() {
        return None;
    }
    let guard = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().map(|_| UpdateNotice::FeatureSaveBeforeQuit)
}

/// Marks the currently pending feature alert as seen on disk once it starts displaying.
pub fn mark_shown() {
    let entry = PENDING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|(id, path)| (*id, path.clone()));
    if let Some((id, path)) = entry {
        if let Err(err) = record_seen(&path, id) {
            log::line(&format!(
                "NativeQuit: failed to write seen feature state: {err}"
            ));
        }
    }
}

pub fn clear_pending() {
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    HAS_PENDING.store(false, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "native_quit_feature_alert_{name}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn state_path_uses_native_series_hierarchy() {
        let path = state_path(Path::new("plugins"));
        assert_eq!(
            path,
            PathBuf::from("plugins")
                .join("NativeSeries")
                .join("NativeQuit")
                .join("seen_features.txt")
        );
    }

    #[test]
    fn records_seen_features_without_clobbering_previous_entries() {
        let root = temp_dir("record");
        let path = state_path(&root);
        assert!(!is_seen(&path, FEATURE_SAVE_BEFORE_QUIT));

        record_seen(&path, "older_feature").unwrap();
        record_seen(&path, FEATURE_SAVE_BEFORE_QUIT).unwrap();
        record_seen(&path, FEATURE_SAVE_BEFORE_QUIT).unwrap();

        assert!(is_seen(&path, "older_feature"));
        assert!(is_seen(&path, FEATURE_SAVE_BEFORE_QUIT));
        let contents = fs::read_to_string(&path).unwrap();
        assert_eq!(contents.lines().count(), 2);

        let _ = fs::remove_dir_all(&root);
    }
}
