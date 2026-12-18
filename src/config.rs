//! Configuration loader for `NativeQuit.ini`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

static CHECK_UPDATES: AtomicBool = AtomicBool::new(true);

const DEFAULT_INI: &str = "\
; Check GitHub Releases on startup and show a brief in-game toast if a newer version is out.\n\
; Set to false to disable update checks.\n\
check_updates = true\n";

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

fn parse_check_updates(text: &str) -> bool {
    let mut enabled = true;
    for raw in text.lines() {
        let line = raw.split([';', '#']).next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if k.trim().eq_ignore_ascii_case("check_updates") {
            if let Some(b) = parse_bool(v) {
                enabled = b;
            }
        }
    }
    enabled
}

pub fn init(path: PathBuf) {
    if !path.exists() {
        let _ = std::fs::write(&path, DEFAULT_INI);
        CHECK_UPDATES.store(true, Ordering::Relaxed);
        return;
    }
    load_file(&path);
}

fn load_file(path: &Path) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    CHECK_UPDATES.store(parse_check_updates(&text), Ordering::Relaxed);
}

pub fn check_updates_enabled() -> bool {
    CHECK_UPDATES.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::parse_check_updates;

    #[test]
    fn parses_check_updates_values_and_defaults_true() {
        assert!(parse_check_updates(""));
        assert!(parse_check_updates("check_updates = true\n"));
        assert!(!parse_check_updates("check_updates = false\n"));
        assert!(!parse_check_updates("check_updates = 0 ; comment\n"));
        assert!(parse_check_updates("check_updates = invalid\n"));
    }
}
