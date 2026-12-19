//! Configuration loader for `NativeQuit.ini` (supports hot-reloading `skip_confirmation`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::SystemTime;

static CHECK_UPDATES: AtomicBool = AtomicBool::new(true);
static WARN_OUTDATED_VISE: AtomicBool = AtomicBool::new(true);
static SKIP_CONFIRMATION: AtomicBool = AtomicBool::new(false);

struct WatchedIni {
    path: PathBuf,
    mtime: Option<SystemTime>,
}

static WATCH: Mutex<Option<WatchedIni>> = Mutex::new(None);

const DEFAULT_INI: &str = "\
; Check GitHub Releases on startup and show a brief in-game toast if a newer version is out.\n\
; Set to false to disable update checks.\n\
check_updates = true\n\
\n\
; Show an in-game warning on startup if the installed VISE version is below this release's minimum.\n\
warn_outdated_vise = true\n\
\n\
; Skip the confirmation modal and quit immediately when selecting \"Quit Game\" in the Pause Menu.\n\
skip_confirmation = false\n";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ParsedConfig {
    check_updates: bool,
    warn_outdated_vise: bool,
    skip_confirmation: bool,
}

fn parse_bool(raw: &str) -> Option<bool> {
    let token = raw.trim();
    if token.eq_ignore_ascii_case("true")
        || token == "1"
        || token.eq_ignore_ascii_case("yes")
        || token.eq_ignore_ascii_case("on")
    {
        Some(true)
    } else if token.eq_ignore_ascii_case("false")
        || token == "0"
        || token.eq_ignore_ascii_case("no")
        || token.eq_ignore_ascii_case("off")
    {
        Some(false)
    } else {
        None
    }
}

fn parse_config(text: &str) -> ParsedConfig {
    let mut cfg = ParsedConfig {
        check_updates: true,
        warn_outdated_vise: true,
        skip_confirmation: false,
    };
    for raw in text.lines() {
        let line = raw.split([';', '#']).next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        if key.eq_ignore_ascii_case("check_updates") {
            if let Some(b) = parse_bool(v) {
                cfg.check_updates = b;
            }
        } else if key.eq_ignore_ascii_case("warn_outdated_vise") {
            if let Some(b) = parse_bool(v) {
                cfg.warn_outdated_vise = b;
            }
        } else if key.eq_ignore_ascii_case("skip_confirmation") {
            if let Some(b) = parse_bool(v) {
                cfg.skip_confirmation = b;
            }
        }
    }
    cfg
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok().and_then(|m| m.modified().ok())
}

fn load_file(path: &Path) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let cfg = parse_config(&text);
    CHECK_UPDATES.store(cfg.check_updates, Ordering::Relaxed);
    WARN_OUTDATED_VISE.store(cfg.warn_outdated_vise, Ordering::Relaxed);
    SKIP_CONFIRMATION.store(cfg.skip_confirmation, Ordering::Relaxed);
}

pub fn init(path: PathBuf) {
    if !path.exists() {
        let _ = std::fs::write(&path, DEFAULT_INI);
    }
    load_file(&path);
    let mtime = file_mtime(&path);
    *WATCH.lock().unwrap_or_else(|e| e.into_inner()) = Some(WatchedIni { path, mtime });
}

pub fn check_updates_enabled() -> bool {
    CHECK_UPDATES.load(Ordering::Relaxed)
}

pub fn warn_outdated_vise_enabled() -> bool {
    WARN_OUTDATED_VISE.load(Ordering::Relaxed)
}

pub fn skip_confirmation_enabled() -> bool {
    if let Ok(mut guard) = WATCH.lock() {
        if let Some(watch) = guard.as_mut() {
            let mtime = file_mtime(&watch.path);
            if watch.mtime != mtime {
                load_file(&watch.path);
                watch.mtime = mtime;
            }
        }
    }
    SKIP_CONFIRMATION.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::{parse_config, ParsedConfig};

    #[test]
    fn parses_check_updates_and_skip_confirmation_with_defaults() {
        assert_eq!(
            parse_config(""),
            ParsedConfig {
                check_updates: true,
                warn_outdated_vise: true,
                skip_confirmation: false,
            }
        );
        assert_eq!(
            parse_config("check_updates = false\nskip_confirmation = true ; instant quit\n"),
            ParsedConfig {
                check_updates: false,
                warn_outdated_vise: true,
                skip_confirmation: true,
            }
        );
        assert_eq!(
            parse_config(
                "check_updates = 0\nwarn_outdated_vise = false\nskip_confirmation = invalid\n"
            ),
            ParsedConfig {
                check_updates: false,
                warn_outdated_vise: false,
                skip_confirmation: false,
            }
        );
    }
}
