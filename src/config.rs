//! Configuration loader for `NativeQuit.ini` (supports hot-reloading `skip_confirmation`
//! and `language`).

use crate::lang::Lang;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::SystemTime;

static CHECK_UPDATES: AtomicBool = AtomicBool::new(true);
static WARN_OUTDATED_VISE: AtomicBool = AtomicBool::new(true);
static SKIP_CONFIRMATION: AtomicBool = AtomicBool::new(false);
static SAVE_BEFORE_QUIT: AtomicBool = AtomicBool::new(true);

struct WatchedIni {
    path: PathBuf,
    mtime: Option<SystemTime>,
}

static WATCH: Mutex<Option<WatchedIni>> = Mutex::new(None);

const INI_TEMPLATE: &[(&str, &str)] = &[
    (
        "check_updates",
        "; Check GitHub Releases on startup and show a brief in-game toast if a newer version is out.\n\
; Set to false to disable update checks.\n\
check_updates = true",
    ),
    (
        "warn_outdated_vise",
        "; Show an in-game warning on startup if the installed VISE version is below this release's minimum.\n\
warn_outdated_vise = true",
    ),
    (
        "skip_confirmation",
        "; Skip the confirmation modal and quit immediately when selecting \"Quit Game\" in the Pause Menu.\n\
skip_confirmation = false",
    ),
    (
        "save_before_quit",
        "; Offer \"Save and quit\" alongside \"Quit without saving\" in the confirmation panel.\n\
; Confirming \"Save and quit\" triggers the game's autosave and closes the game once it finishes.\n\
; Set to false to use the classic two-button YES/NO quit-without-saving prompt.\n\
save_before_quit = true",
    ),
    (
        "language",
        "; Language of the Pause Menu entry, the confirmation panel, and the update alerts.\n\
; \"auto\" follows the game's own language; or pin one: en, fr, de, it, es, pt, pl,\n\
; ru, ko, ja, zh, tr. The confirmation panel follows this live, the Pause Menu\n\
; entry label is applied on the next game start.\n\
language = auto",
    ),
];

fn default_ini() -> String {
    let mut out = String::new();
    for (i, (_, block)) in INI_TEMPLATE.iter().enumerate() {
        if i > 0 {
            out.push_str("\n\n");
        }
        out.push_str(block);
    }
    out.push('\n');
    out
}

/// Returns a new file body with any missing template sections appended (preserving all existing
/// lines, comments, and values untouched), or `None` when every template key is already present.
fn append_missing_keys(existing: &str) -> Option<(String, Vec<&'static str>)> {
    let mut present = Vec::new();
    for raw in existing.trim_start_matches('\u{FEFF}').lines() {
        let line = raw.split([';', '#']).next().unwrap_or("").trim();
        let Some((k, _)) = line.split_once('=') else {
            continue;
        };
        present.push(k.trim().to_ascii_lowercase());
    }

    let missing: Vec<(&'static str, &'static str)> = INI_TEMPLATE
        .iter()
        .copied()
        .filter(|(key, _)| !present.iter().any(|p| p == key))
        .collect();
    if missing.is_empty() {
        return None;
    }

    let eol = if existing.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut out = existing.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(eol);
    }
    let mut added_keys = Vec::with_capacity(missing.len());
    for (i, (key, block)) in missing.into_iter().enumerate() {
        let needs_blank_line = if i == 0 {
            !out.is_empty() && !out.ends_with("\n\n") && !out.ends_with("\r\n\r\n")
        } else {
            true
        };
        if needs_blank_line {
            out.push_str(eol);
        }
        out.push_str(&block.replace('\n', eol));
        out.push_str(eol);
        added_keys.push(key);
    }
    Some((out, added_keys))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ParsedConfig {
    check_updates: bool,
    warn_outdated_vise: bool,
    skip_confirmation: bool,
    save_before_quit: bool,
    language: Option<Lang>,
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
        save_before_quit: true,
        language: None,
    };
    for raw in text.trim_start_matches('\u{FEFF}').lines() {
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
        } else if key.eq_ignore_ascii_case("save_before_quit") {
            if let Some(b) = parse_bool(v) {
                cfg.save_before_quit = b;
            }
        } else if key.eq_ignore_ascii_case("language") {
            cfg.language = Lang::parse(v);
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
    SAVE_BEFORE_QUIT.store(cfg.save_before_quit, Ordering::Relaxed);
    crate::lang::set_pinned(cfg.language);
}

pub fn init(path: PathBuf) {
    if !path.exists() {
        let _ = std::fs::write(&path, default_ini());
    } else if let Ok(existing) = std::fs::read_to_string(&path) {
        if let Some((updated, added)) = append_missing_keys(&existing) {
            if std::fs::write(&path, updated).is_ok() {
                crate::log::line(&format!(
                    "NativeQuit: appended missing NativeQuit.ini setting(s): {}",
                    added.join(", ")
                ));
            }
        }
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

/// Re-reads the ini when its timestamp changed, so `skip_confirmation` and
/// `language` apply without restarting the game.
fn refresh_if_changed() {
    if let Ok(mut guard) = WATCH.lock() {
        if let Some(watch) = guard.as_mut() {
            let mtime = file_mtime(&watch.path);
            if watch.mtime != mtime {
                load_file(&watch.path);
                watch.mtime = mtime;
            }
        }
    }
}

/// Called from the tick path so a `language =` edit is picked up while playing.
pub fn reload_if_changed() {
    refresh_if_changed();
}

pub fn skip_confirmation_enabled() -> bool {
    refresh_if_changed();
    SKIP_CONFIRMATION.load(Ordering::Relaxed)
}

pub fn save_before_quit_enabled() -> bool {
    refresh_if_changed();
    SAVE_BEFORE_QUIT.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::{append_missing_keys, default_ini, parse_config, ParsedConfig};
    use crate::lang::Lang;

    #[test]
    fn save_before_quit_is_on_by_default_and_can_be_disabled() {
        assert!(parse_config("").save_before_quit);
        assert!(parse_config("save_before_quit = maybe").save_before_quit);
        assert!(!parse_config("save_before_quit = false ; classic quit").save_before_quit);
    }

    #[test]
    fn parses_check_updates_and_skip_confirmation_with_defaults() {
        assert_eq!(
            parse_config(""),
            ParsedConfig {
                check_updates: true,
                warn_outdated_vise: true,
                skip_confirmation: false,
                save_before_quit: true,
                language: None,
            }
        );
        assert_eq!(
            parse_config("check_updates = false\nskip_confirmation = true ; instant quit\n"),
            ParsedConfig {
                check_updates: false,
                warn_outdated_vise: true,
                skip_confirmation: true,
                save_before_quit: true,
                language: None,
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
                save_before_quit: true,
                language: None,
            }
        );
    }

    #[test]
    fn append_missing_keys_preserves_existing_values_and_comments() {
        let old = "; custom comment\ncheck_updates = false\nskip_confirmation = true\n";
        let (updated, added) = append_missing_keys(old).expect("missing keys should be appended");
        assert_eq!(
            added,
            vec!["warn_outdated_vise", "save_before_quit", "language"]
        );
        assert!(updated.starts_with(old));
        let cfg = parse_config(&updated);
        assert!(!cfg.check_updates);
        assert!(cfg.skip_confirmation);
        assert!(cfg.warn_outdated_vise);
        assert!(cfg.save_before_quit);
        assert_eq!(cfg.language, None);
        // Running a second time is a no-op.
        assert!(append_missing_keys(&updated).is_none());
    }

    #[test]
    fn append_missing_keys_handles_case_insensitivity_and_crlf() {
        let old = "Check_Updates = false\r\nWARN_OUTDATED_VISE = false\r\nSkip_Confirmation = false\r\nSave_Before_Quit = false\r\n";
        let (updated, added) = append_missing_keys(old).expect("language should be appended");
        assert_eq!(added, vec!["language"]);
        assert!(updated.starts_with(old));
        assert!(updated.contains("language = auto\r\n"));
        let cfg = parse_config(&updated);
        assert!(!cfg.check_updates);
        assert!(!cfg.warn_outdated_vise);
        assert!(!cfg.save_before_quit);
    }

    #[test]
    fn handles_utf8_bom_and_trailing_blank_line() {
        let old = "\u{FEFF}check_updates = false\r\nwarn_outdated_vise = false\r\nskip_confirmation = false\r\nsave_before_quit = false\r\n\r\n";
        let (updated, added) = append_missing_keys(old).expect("only language should be appended");
        assert_eq!(added, vec!["language"]);
        assert!(updated.starts_with(old));
        assert!(
            !updated.contains("\r\n\r\n\r\n"),
            "should not insert an extra blank line when one is already present"
        );
        let cfg = parse_config(&updated);
        assert!(!cfg.check_updates);
        assert!(!cfg.warn_outdated_vise);
        assert!(!cfg.save_before_quit);
        assert!(append_missing_keys(&updated).is_none());
    }

    #[test]
    fn default_ini_contains_every_template_key_and_is_up_to_date() {
        let ini = default_ini();
        assert!(append_missing_keys(&ini).is_none());
        let cfg = parse_config(&ini);
        assert!(cfg.check_updates);
        assert!(cfg.warn_outdated_vise);
        assert!(!cfg.skip_confirmation);
        assert!(cfg.save_before_quit);
        assert_eq!(cfg.language, None);
    }

    #[test]
    fn language_can_be_pinned_or_left_on_auto() {
        assert_eq!(
            parse_config("language = ru\n").language,
            Some(Lang::Ru),
            "short code pins the language"
        );
        assert_eq!(
            parse_config("language = pt-BR ; brazilian\n").language,
            Some(Lang::Pt),
            "locale form and trailing comment are accepted"
        );
        assert_eq!(
            parse_config("language = auto\n").language,
            None,
            "auto follows the game"
        );
        assert_eq!(
            parse_config("language = klingon\n").language,
            None,
            "unknown value falls back to following the game"
        );
    }
}
