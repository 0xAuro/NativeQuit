//! Configuration loader for `NativeQuit.ini` (supports hot-reloading `skip_confirmation`,
//! `save_before_quit`, and `language`).

use crate::lang::Lang;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

static CHECK_UPDATES: AtomicBool = AtomicBool::new(true);
static WARN_OUTDATED_VISE: AtomicBool = AtomicBool::new(true);
static SKIP_CONFIRMATION: AtomicBool = AtomicBool::new(false);
static SAVE_BEFORE_QUIT: AtomicBool = AtomicBool::new(true);
static NATIVE_ALERT: AtomicBool = AtomicBool::new(true);
/// Bitmask with all 20 alert backgrounds enabled (`bits 0..=19` -> backgrounds `1..=20`).
pub(crate) const ALL_BACKGROUNDS_MASK: u32 =
    (1u32 << crate::native_alert::MAX_BACKGROUND_COUNT) - 1;

static ALERT_BACKGROUND: AtomicU8 = AtomicU8::new(DEFAULT_ALERT_BACKGROUND);
static ALERT_BACKGROUND_RANDOM: AtomicBool = AtomicBool::new(true);
static ALERT_BACKGROUND_POOL: AtomicU32 = AtomicU32::new(ALL_BACKGROUNDS_MASK);
static RANDOM_BG_COUNTER: AtomicU64 = AtomicU64::new(0);
static RANDOM_BG_DECK: Mutex<BackgroundDeck> = Mutex::new(BackgroundDeck::new());
static INI_SAVE_DIRTY: AtomicBool = AtomicBool::new(false);
/// The picture behind most of the game's own alerts.
const DEFAULT_ALERT_BACKGROUND: u8 = 2;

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
        "native_alert",
        "; Ask on the game's own full-screen alert instead of the drawn panel.\n\
; The panel is used whenever the alert is not available. Set to false to always use the panel.\n\
native_alert = true",
    ),
    (
        "alert_background",
        "; Picture behind the full-screen alert: 1 to 20 (1 to 6 stock, 7 to 20 extra game silhouettes).\n\
alert_background = 2",
    ),
    (
        "alert_background_random",
        "; Pick a random picture (1 to 20) behind the full-screen alert each time it opens,\n\
; ignoring alert_background. Set to false to pin a static alert_background instead.\n\
alert_background_random = true",
    ),
    (
        "alert_background_pool",
        "; Which backgrounds (1 to 20) are included in the random rotation: \"all\" or a\n\
; comma-separated list of IDs (e.g. 1,2,4,7,8,14,15). At least one stays enabled.\n\
alert_background_pool = all",
    ),
    (
        "language",
        "; Language of the Pause Menu entry, the confirmation panel, and the update alerts.\n\
; \"auto\" follows the game's own language setting; or pin one of:\n\
; en, fr, de, it, es, pt, pl, ru, ko, ja, zh, zh-tw, tr.\n\
; Followed live: the game is asked for its language every 10 s, and the Pause Menu\n\
; entry is replaced with a newly registered one when that language changes.\n\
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

fn key_on_line(raw: &str) -> Option<String> {
    let line = raw.split([';', '#']).next().unwrap_or("").trim();
    if line.is_empty() || line.starts_with('[') {
        return None;
    }
    let (k, _) = line.split_once('=')?;
    let k = k.trim();
    (!k.is_empty()).then(|| k.to_ascii_lowercase())
}

/// Returns a new file body with any missing template sections inserted in canonical template
/// order (preserving all existing lines, comments, and values untouched), or `None` when every
/// Explicitly retired keys pruned automatically from outdated `NativeQuit.ini` files.
/// Unknown/custom user keys not listed here are never removed.
const DEPRECATED_KEYS: &[&str] = &[];

struct IniSync {
    text: String,
    added: Vec<&'static str>,
    removed: Vec<&'static str>,
}

fn is_section_divider_comment(trimmed: &str) -> bool {
    trimmed.starts_with("; ---") || trimmed.starts_with("# ---")
}

fn collapse_duplicate_blank_lines(lines: &mut Vec<String>) {
    let mut prev_blank = false;
    lines.retain(|line| {
        let blank = line.trim().is_empty();
        let keep = !(blank && prev_blank);
        prev_blank = blank;
        keep
    });
}

fn prune_deprecated_keys(
    lines: &mut Vec<String>,
    deprecated_keys: &[&'static str],
) -> Vec<&'static str> {
    let mut removed = Vec::new();
    for &dep in deprecated_keys {
        let mut removed_this = false;
        while let Some(pos) = lines
            .iter()
            .position(|l| key_on_line(l).as_deref() == Some(dep))
        {
            let mut start = pos;
            while start > 0 {
                let prev = lines[start - 1].trim();
                if (prev.starts_with(';') || prev.starts_with('#'))
                    && !is_section_divider_comment(prev)
                {
                    start -= 1;
                } else {
                    break;
                }
            }
            if start == 0 && start < pos {
                start = pos;
            }
            lines.drain(start..=pos);
            removed_this = true;
        }
        if removed_this {
            removed.push(dep);
        }
    }
    if !removed.is_empty() {
        collapse_duplicate_blank_lines(lines);
    }
    removed
}

fn insert_missing_keys(lines: &mut Vec<String>) -> Vec<&'static str> {
    let mut added_keys = Vec::new();
    for (tmpl_idx, &(key, block)) in INI_TEMPLATE.iter().enumerate() {
        if lines.iter().any(|l| key_on_line(l).as_deref() == Some(key)) {
            continue;
        }

        // Place before the first later template key already present in the file.
        let anchor_line = INI_TEMPLATE[tmpl_idx + 1..]
            .iter()
            .find_map(|(next_key, _)| {
                lines
                    .iter()
                    .position(|l| key_on_line(l).as_deref() == Some(*next_key))
            });

        let block_lines: Vec<String> = block.lines().map(str::to_string).collect();

        if let Some(mut insert_at) = anchor_line {
            // Keep contiguous comment lines directly above the anchor key attached to it,
            // stopping at `; ---` / `# ---` section dividers so headers stay above the section.
            while insert_at > 0 {
                let prev = lines[insert_at - 1].trim();
                if (prev.starts_with(';') || prev.starts_with('#'))
                    && !is_section_divider_comment(prev)
                {
                    insert_at -= 1;
                } else {
                    break;
                }
            }
            // Collapse any blank lines immediately before `insert_at` so there is always at most
            // one blank line separating the inserted block from what precedes it.
            while insert_at > 0 && lines[insert_at - 1].trim().is_empty() {
                insert_at -= 1;
                lines.remove(insert_at);
            }
            let mut to_insert = Vec::with_capacity(block_lines.len() + 2);
            if insert_at > 0 {
                to_insert.push(String::new());
            }
            to_insert.extend(block_lines);
            to_insert.push(String::new());
            lines.splice(insert_at..insert_at, to_insert);
        } else {
            // Belongs at the end: trim extra trailing blank lines so there is cleanly one blank
            // line before the newly appended section.
            while lines.last().is_some_and(|l| l.trim().is_empty()) {
                lines.pop();
            }
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.extend(block_lines);
        }
        added_keys.push(key);
    }
    added_keys
}

/// Returns a new file body with any missing template keys inserted in canonical template order
/// and explicitly deprecated keys pruned (preserving all existing lines, comments, and values
/// untouched), or `None` when already up to date.
fn sync_ini_keys(existing: &str, deprecated_keys: &[&'static str]) -> Option<IniSync> {
    let has_bom = existing.starts_with('\u{FEFF}');
    let body = existing.trim_start_matches('\u{FEFF}');
    let eol = if body.contains("\r\n") { "\r\n" } else { "\n" };

    let mut lines: Vec<String> = body
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect();

    let any_missing = INI_TEMPLATE.iter().any(|(key, _)| {
        !lines
            .iter()
            .any(|l| key_on_line(l).as_deref() == Some(*key))
    });
    let any_deprecated = deprecated_keys.iter().any(|dep| {
        lines
            .iter()
            .any(|l| key_on_line(l).as_deref() == Some(*dep))
    });
    if !any_missing && !any_deprecated {
        return None;
    }

    let removed = prune_deprecated_keys(&mut lines, deprecated_keys);
    let added = insert_missing_keys(&mut lines);

    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }

    let mut out = String::new();
    if has_bom {
        out.push('\u{FEFF}');
    }
    out.push_str(&lines.join(eol));
    out.push_str(eol);
    Some(IniSync {
        text: out,
        added,
        removed,
    })
}

#[cfg(test)]
fn append_missing_keys(existing: &str) -> Option<(String, Vec<&'static str>)> {
    let synced = sync_ini_keys(existing, DEPRECATED_KEYS)?;
    Some((synced.text, synced.added))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors six independent boolean INI settings"
)]
struct ParsedConfig {
    check_updates: bool,
    warn_outdated_vise: bool,
    skip_confirmation: bool,
    save_before_quit: bool,
    native_alert: bool,
    alert_background: u8,
    alert_background_random: bool,
    alert_background_pool: u32,
    language: Option<Lang>,
}

/// Pure: returns the bit for a 1-based background index (`1..=20`), or `0` if out of range.
pub(crate) const fn bg_pool_bit(bg: u8) -> u32 {
    if bg >= 1 && bg <= crate::native_alert::MAX_BACKGROUND_COUNT {
        1u32 << (bg - 1)
    } else {
        0
    }
}

/// Pure: parses `alert_background_pool` (`"all"` or comma-separated `1..=20` IDs and `a-b` ranges)
/// into a non-empty 20-bit mask, returning `None` for invalid/empty values.
pub(crate) fn parse_background_pool(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("all") {
        return Some(ALL_BACKGROUNDS_MASK);
    }
    let mut mask = 0u32;
    for part in trimmed.split(',') {
        let token = part.trim();
        if let Some((start_s, end_s)) = token.split_once('-') {
            if let (Ok(start), Ok(end)) = (start_s.trim().parse::<u8>(), end_s.trim().parse::<u8>())
            {
                let (lo, hi) = if start <= end {
                    (start, end)
                } else {
                    (end, start)
                };
                for n in lo..=hi.min(crate::native_alert::MAX_BACKGROUND_COUNT) {
                    mask |= bg_pool_bit(n);
                }
            }
        } else if let Ok(n) = token.parse::<u8>() {
            mask |= bg_pool_bit(n);
        }
    }
    (mask != 0).then_some(mask & ALL_BACKGROUNDS_MASK)
}

/// Pure: formats a 20-bit background pool mask as `"all"` or sorted comma-separated `1..=20` IDs.
pub(crate) fn format_background_pool(mask: u32) -> String {
    let masked = mask & ALL_BACKGROUNDS_MASK;
    if masked == 0 || masked == ALL_BACKGROUNDS_MASK {
        return String::from("all");
    }
    let mut out = String::new();
    for bg in 1..=crate::native_alert::MAX_BACKGROUND_COUNT {
        if (masked & bg_pool_bit(bg)) != 0 {
            if !out.is_empty() {
                out.push(',');
            }
            out.push_str(&bg.to_string());
        }
    }
    out
}

/// Pure: sanitizes a pool mask against the active background count (`6` or `20`), ensuring at
/// least one valid background bit is always set.
pub(crate) const fn effective_pool_mask(pool_mask: u32, max_count: u8) -> u32 {
    let clamped = if max_count < 1 {
        1
    } else if max_count > crate::native_alert::MAX_BACKGROUND_COUNT {
        crate::native_alert::MAX_BACKGROUND_COUNT
    } else {
        max_count
    };
    let valid_mask = (1u32 << clamped) - 1;
    let active = pool_mask & valid_mask;
    if active == 0 {
        valid_mask
    } else {
        active
    }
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
        native_alert: true,
        alert_background: DEFAULT_ALERT_BACKGROUND,
        alert_background_random: true,
        alert_background_pool: ALL_BACKGROUNDS_MASK,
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
        } else if key.eq_ignore_ascii_case("native_alert") {
            if let Some(b) = parse_bool(v) {
                cfg.native_alert = b;
            }
        } else if key.eq_ignore_ascii_case("alert_background") {
            if let Some(n) = v
                .trim()
                .parse()
                .ok()
                .filter(|n| (1..=crate::native_alert::MAX_BACKGROUND_COUNT).contains(n))
            {
                cfg.alert_background = n;
            }
        } else if key.eq_ignore_ascii_case("alert_background_random") {
            if let Some(b) = parse_bool(v) {
                cfg.alert_background_random = b;
            }
        } else if key.eq_ignore_ascii_case("alert_background_pool") {
            if let Some(mask) = parse_background_pool(v) {
                cfg.alert_background_pool = mask;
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

fn write_text_file_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("NativeQuit.ini");
    let tmp = path.with_file_name(format!("{file_name}.tmp.{}", std::process::id()));
    let atomic_res = std::fs::File::create(&tmp)
        .and_then(|mut f| {
            f.write_all(contents.as_bytes())?;
            f.sync_all()
        })
        .and_then(|()| std::fs::rename(&tmp, path));
    if atomic_res.is_ok() {
        return Ok(());
    }
    let _ = std::fs::remove_file(&tmp);
    std::fs::write(path, contents)
}

fn load_file(path: &Path) -> bool {
    let Ok(text) = crate::read_bounded_utf8(path, crate::MAX_CONFIG_FILE_BYTES) else {
        return false;
    };
    let cfg = parse_config(&text);
    CHECK_UPDATES.store(cfg.check_updates, Ordering::Relaxed);
    WARN_OUTDATED_VISE.store(cfg.warn_outdated_vise, Ordering::Relaxed);
    SKIP_CONFIRMATION.store(cfg.skip_confirmation, Ordering::Relaxed);
    SAVE_BEFORE_QUIT.store(cfg.save_before_quit, Ordering::Relaxed);
    NATIVE_ALERT.store(cfg.native_alert, Ordering::Relaxed);
    ALERT_BACKGROUND.store(cfg.alert_background, Ordering::Relaxed);
    ALERT_BACKGROUND_RANDOM.store(cfg.alert_background_random, Ordering::Relaxed);
    ALERT_BACKGROUND_POOL.store(cfg.alert_background_pool, Ordering::Relaxed);
    crate::lang::set_pinned(cfg.language);
    true
}

fn skip_json_ws(bytes: &[u8], i: &mut usize) {
    while *i < bytes.len() && bytes[*i].is_ascii_whitespace() {
        *i += 1;
    }
}

fn read_json_string(bytes: &[u8], i: &mut usize) -> Option<String> {
    if bytes.get(*i).copied() != Some(b'"') {
        return None;
    }
    *i += 1;
    let mut out = Vec::new();
    while *i < bytes.len() {
        let b = bytes[*i];
        *i += 1;
        if b == b'\\' {
            let esc = *bytes.get(*i)?;
            *i += 1;
            match esc {
                b'"' | b'\\' | b'/' => out.push(esc),
                b'b' => out.push(0x08),
                b'f' => out.push(0x0C),
                b'n' => out.push(b'\n'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                other => out.push(other),
            }
        } else if b == b'"' {
            return String::from_utf8(out).ok();
        } else {
            out.push(b);
        }
    }
    None
}

/// Brace-depth-aware extractor for `"ui": { "language": "..." }` or top-level `"language"` in
/// `vise-menu-settings.json`, handling multiline and minified JSON without extra crates.
fn parse_vise_menu_language(json: &str) -> Option<Lang> {
    let bytes = json.trim_start_matches('\u{FEFF}').as_bytes();
    let mut i = 0usize;
    let mut depth = 0i32;
    let mut expect_ui_object = false;
    let mut in_ui_object = false;
    let mut ui_lang: Option<String> = None;
    let mut top_lang: Option<String> = None;

    while i < bytes.len() {
        skip_json_ws(bytes, &mut i);
        let Some(&b) = bytes.get(i) else {
            break;
        };
        match b {
            b'{' => {
                depth += 1;
                if depth == 2 && expect_ui_object {
                    in_ui_object = true;
                }
                expect_ui_object = false;
                i += 1;
            }
            b'}' => {
                if depth == 2 {
                    in_ui_object = false;
                }
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b'"' => {
                let s = read_json_string(bytes, &mut i)?;
                skip_json_ws(bytes, &mut i);
                if bytes.get(i).copied() == Some(b':') {
                    i += 1;
                    skip_json_ws(bytes, &mut i);
                    if depth == 1 && s == "ui" && bytes.get(i).copied() == Some(b'{') {
                        expect_ui_object = true;
                    } else if depth == 1 && s == "language" && bytes.get(i).copied() == Some(b'"') {
                        top_lang = read_json_string(bytes, &mut i);
                    } else if depth == 2
                        && in_ui_object
                        && s == "language"
                        && bytes.get(i).copied() == Some(b'"')
                    {
                        ui_lang = read_json_string(bytes, &mut i);
                    }
                }
            }
            _ => {
                i += 1;
            }
        }
    }
    ui_lang.or(top_lang).and_then(|raw| Lang::parse(&raw))
}

fn read_vise_menu_language(ini_path: &Path) -> Option<Lang> {
    let settings_path = ini_path.parent()?.join("vise-menu-settings.json");
    let json = crate::read_bounded_utf8(&settings_path, crate::MAX_CONFIG_FILE_BYTES).ok()?;
    parse_vise_menu_language(&json)
}

pub fn init(path: PathBuf) {
    crate::lang::set_host_fallback(read_vise_menu_language(&path));
    if !path.exists() {
        let _ = write_text_file_atomic(&path, &default_ini());
    } else if let Ok(existing) = crate::read_bounded_utf8(&path, crate::MAX_CONFIG_FILE_BYTES) {
        if let Some(synced) = sync_ini_keys(&existing, DEPRECATED_KEYS) {
            if write_text_file_atomic(&path, &synced.text).is_ok() {
                if !synced.added.is_empty() {
                    crate::log::line(&format!(
                        "NativeQuit: appended missing NativeQuit.ini setting(s): {}",
                        synced.added.join(", ")
                    ));
                }
                if !synced.removed.is_empty() {
                    crate::log::line(&format!(
                        "NativeQuit: pruned deprecated NativeQuit.ini setting(s): {}",
                        synced.removed.join(", ")
                    ));
                }
            }
        }
    }
    if !load_file(&path) {
        let cfg = parse_config("");
        CHECK_UPDATES.store(cfg.check_updates, Ordering::Relaxed);
        WARN_OUTDATED_VISE.store(cfg.warn_outdated_vise, Ordering::Relaxed);
        SKIP_CONFIRMATION.store(cfg.skip_confirmation, Ordering::Relaxed);
        SAVE_BEFORE_QUIT.store(cfg.save_before_quit, Ordering::Relaxed);
        NATIVE_ALERT.store(cfg.native_alert, Ordering::Relaxed);
        ALERT_BACKGROUND.store(cfg.alert_background, Ordering::Relaxed);
        ALERT_BACKGROUND_RANDOM.store(cfg.alert_background_random, Ordering::Relaxed);
        ALERT_BACKGROUND_POOL.store(cfg.alert_background_pool, Ordering::Relaxed);
        crate::lang::set_pinned(cfg.language);
    }
    let mtime = file_mtime(&path);
    *WATCH
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(WatchedIni { path, mtime });
}

pub fn check_updates_enabled() -> bool {
    CHECK_UPDATES.load(Ordering::Relaxed)
}

pub fn warn_outdated_vise_enabled() -> bool {
    WARN_OUTDATED_VISE.load(Ordering::Relaxed)
}

/// Re-reads the ini when its timestamp changed, so `skip_confirmation`,
/// `save_before_quit`, and `language` apply without restarting the game.
/// If the file is temporarily locked by an editor mid-save, keeps the previous
/// mtime and active values so the next tick retries cleanly.
fn refresh_if_changed() {
    if INI_SAVE_DIRTY.load(Ordering::Acquire) {
        return;
    }
    if let Ok(mut guard) = WATCH.lock() {
        if let Some(watch) = guard.as_mut() {
            let Some(mtime) = file_mtime(&watch.path) else {
                return;
            };
            if watch.mtime != Some(mtime) && load_file(&watch.path) {
                watch.mtime = Some(mtime);
                crate::log::line("NativeQuit: reloaded NativeQuit.ini");
            }
        }
    }
}

/// Called from the tick path so a `language =` edit is picked up while playing.
pub fn reload_if_changed() {
    refresh_if_changed();
}

pub fn save_before_quit_enabled() -> bool {
    refresh_if_changed();
    SAVE_BEFORE_QUIT.load(Ordering::Relaxed)
}

/// Returns cached `(skip_confirmation, save_before_quit)` without synchronous disk I/O
/// on the Pause Menu click path (background ticks keep these hot-reloaded via `reload_if_changed`).
pub fn modal_open_flags() -> (bool, bool) {
    (
        SKIP_CONFIRMATION.load(Ordering::Relaxed),
        SAVE_BEFORE_QUIT.load(Ordering::Relaxed),
    )
}

/// Cached `(native_alert, alert_background, alert_background_random)`, read on the Pause
/// Menu click path.
pub fn native_alert_flags() -> (bool, u8, bool) {
    (
        NATIVE_ALERT.load(Ordering::Relaxed),
        ALERT_BACKGROUND.load(Ordering::Relaxed),
        ALERT_BACKGROUND_RANDOM.load(Ordering::Relaxed),
    )
}

/// Live snapshot of all user-facing settings, shared with the native Settings page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors six independent boolean INI settings"
)]
pub(crate) struct LiveConfigSnapshot {
    pub check_updates: bool,
    pub warn_outdated_vise: bool,
    pub skip_confirmation: bool,
    pub save_before_quit: bool,
    pub native_alert: bool,
    pub alert_background: u8,
    pub alert_background_random: bool,
    pub alert_background_pool: u32,
    pub language: Option<Lang>,
}

/// Returns the current in-memory values of all settings (lock-free, no disk I/O).
pub(crate) fn snapshot() -> LiveConfigSnapshot {
    LiveConfigSnapshot {
        check_updates: CHECK_UPDATES.load(Ordering::Relaxed),
        warn_outdated_vise: WARN_OUTDATED_VISE.load(Ordering::Relaxed),
        skip_confirmation: SKIP_CONFIRMATION.load(Ordering::Relaxed),
        save_before_quit: SAVE_BEFORE_QUIT.load(Ordering::Relaxed),
        native_alert: NATIVE_ALERT.load(Ordering::Relaxed),
        alert_background: ALERT_BACKGROUND.load(Ordering::Relaxed),
        alert_background_random: ALERT_BACKGROUND_RANDOM.load(Ordering::Relaxed),
        alert_background_pool: ALERT_BACKGROUND_POOL.load(Ordering::Relaxed),
        language: crate::lang::pinned(),
    }
}

/// Applies live settings changes in memory (safe on the render thread) and marks the INI dirty
/// so `flush_pending_save` persists them on the next script tick or shutdown.
pub(crate) fn apply_live_in_memory(next: LiveConfigSnapshot) {
    let pool = effective_pool_mask(
        next.alert_background_pool,
        crate::native_alert::MAX_BACKGROUND_COUNT,
    );
    CHECK_UPDATES.store(next.check_updates, Ordering::Relaxed);
    WARN_OUTDATED_VISE.store(next.warn_outdated_vise, Ordering::Relaxed);
    SKIP_CONFIRMATION.store(next.skip_confirmation, Ordering::Relaxed);
    SAVE_BEFORE_QUIT.store(next.save_before_quit, Ordering::Relaxed);
    NATIVE_ALERT.store(next.native_alert, Ordering::Relaxed);
    ALERT_BACKGROUND.store(
        next.alert_background
            .clamp(1, crate::native_alert::MAX_BACKGROUND_COUNT),
        Ordering::Relaxed,
    );
    ALERT_BACKGROUND_RANDOM.store(next.alert_background_random, Ordering::Relaxed);
    ALERT_BACKGROUND_POOL.store(pool, Ordering::Relaxed);
    crate::lang::set_pinned(next.language);
    INI_SAVE_DIRTY.store(true, Ordering::Release);
}

fn ini_bool(v: bool) -> &'static str {
    if v {
        "true"
    } else {
        "false"
    }
}

/// Pure: updates all known setting keys in `existing` in place while preserving user comments
/// and line endings, appending any missing keys from the template.
pub(crate) fn update_ini_values(existing: &str, cfg: LiveConfigSnapshot) -> String {
    let base =
        sync_ini_keys(existing, DEPRECATED_KEYS).map_or_else(|| existing.to_string(), |s| s.text);
    let has_bom = base.starts_with('\u{FEFF}');
    let body = base.trim_start_matches('\u{FEFF}');
    let eol = if body.contains("\r\n") { "\r\n" } else { "\n" };
    let bg_str = cfg
        .alert_background
        .clamp(1, crate::native_alert::MAX_BACKGROUND_COUNT)
        .to_string();
    let pool_str = format_background_pool(cfg.alert_background_pool);
    let lang_str = cfg.language.map_or("auto", Lang::code);

    let mut out = String::with_capacity(base.len() + 64);
    if has_bom {
        out.push('\u{FEFF}');
    }
    for raw_line in body.lines() {
        let trimmed = raw_line.trim();
        let replacement =
            if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
                None
            } else if let Some((k, _)) = trimmed.split_once('=') {
                let key = k.trim();
                if key.eq_ignore_ascii_case("check_updates") {
                    Some(format!("check_updates = {}", ini_bool(cfg.check_updates)))
                } else if key.eq_ignore_ascii_case("warn_outdated_vise") {
                    Some(format!(
                        "warn_outdated_vise = {}",
                        ini_bool(cfg.warn_outdated_vise)
                    ))
                } else if key.eq_ignore_ascii_case("skip_confirmation") {
                    Some(format!(
                        "skip_confirmation = {}",
                        ini_bool(cfg.skip_confirmation)
                    ))
                } else if key.eq_ignore_ascii_case("save_before_quit") {
                    Some(format!(
                        "save_before_quit = {}",
                        ini_bool(cfg.save_before_quit)
                    ))
                } else if key.eq_ignore_ascii_case("native_alert") {
                    Some(format!("native_alert = {}", ini_bool(cfg.native_alert)))
                } else if key.eq_ignore_ascii_case("alert_background") {
                    Some(format!("alert_background = {bg_str}"))
                } else if key.eq_ignore_ascii_case("alert_background_random") {
                    Some(format!(
                        "alert_background_random = {}",
                        ini_bool(cfg.alert_background_random)
                    ))
                } else if key.eq_ignore_ascii_case("alert_background_pool") {
                    Some(format!("alert_background_pool = {pool_str}"))
                } else if key.eq_ignore_ascii_case("language") {
                    Some(format!("language = {lang_str}"))
                } else {
                    None
                }
            } else {
                None
            };
        match replacement {
            Some(line) => out.push_str(&line),
            None => out.push_str(raw_line),
        }
        out.push_str(eol);
    }
    out
}

/// Persists any pending live settings edits to `NativeQuit.ini` off the DX12 Present thread.
pub(crate) fn flush_pending_save() {
    if !INI_SAVE_DIRTY.swap(false, Ordering::AcqRel) {
        return;
    }
    let snap = snapshot();
    let Ok(mut guard) = WATCH.lock() else {
        return;
    };
    let Some(watch) = guard.as_mut() else {
        return;
    };
    let existing = crate::read_bounded_utf8(&watch.path, crate::MAX_CONFIG_FILE_BYTES)
        .unwrap_or_else(|_| default_ini());
    let updated = update_ini_values(&existing, snap);
    if write_text_file_atomic(&watch.path, &updated).is_ok() {
        watch.mtime = file_mtime(&watch.path);
    } else {
        INI_SAVE_DIRTY.store(true, Ordering::Release);
    }
}

/// Returns `true` when randomized full-screen exit alert backgrounds are active.
pub fn alert_background_random_enabled() -> bool {
    NATIVE_ALERT.load(Ordering::Relaxed) && ALERT_BACKGROUND_RANDOM.load(Ordering::Relaxed)
}

/// `SplitMix64` step used to drive unbiased Fisher-Yates shuffles.
const fn splitmix64_next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

const MAX_BG_DECK_LEN: usize = crate::native_alert::MAX_BACKGROUND_COUNT as usize;
const RECENT_GUARD_LEN: usize = 4;

/// Pure Fisher-Yates shuffle bag for randomized alert backgrounds.
///
/// Deals every picture `1..=count` in a uniformly random permutation before reshuffling,
/// so every picture is guaranteed to appear once per cycle with zero starvation. Across a
/// reshuffle boundary, none of the last `min(4, count / 2)` shown pictures can appear in
/// the leading slots of the next deck.
struct BackgroundDeck {
    order: [u8; MAX_BG_DECK_LEN],
    len: usize,
    pos: usize,
    pool_mask: u32,
    recent: [u8; RECENT_GUARD_LEN],
    recent_len: usize,
}

impl BackgroundDeck {
    const fn new() -> Self {
        Self {
            order: [0; MAX_BG_DECK_LEN],
            len: 0,
            pos: 0,
            pool_mask: 0,
            recent: [0; RECENT_GUARD_LEN],
            recent_len: 0,
        }
    }

    fn is_recent(&self, pic: u8, guard: usize) -> bool {
        let n = self.recent_len.min(guard);
        let start = self.recent_len - n;
        self.recent[start..self.recent_len].contains(&pic)
    }

    fn push_recent(&mut self, pic: u8) {
        if self.recent_len < RECENT_GUARD_LEN {
            self.recent[self.recent_len] = pic;
            self.recent_len += 1;
        } else {
            self.recent.copy_within(1..RECENT_GUARD_LEN, 0);
            self.recent[RECENT_GUARD_LEN - 1] = pic;
        }
    }

    fn reshuffle(&mut self, seed: u64, active_mask: u32) {
        let mut total = 0usize;
        for bg in 1..=crate::native_alert::MAX_BACKGROUND_COUNT {
            if (active_mask & bg_pool_bit(bg)) != 0 {
                self.order[total] = bg;
                total += 1;
            }
        }
        let mut rng = seed ^ 0xA076_1D64_78BD_642F;
        for i in (1..total).rev() {
            let j = (splitmix64_next(&mut rng) as usize) % (i + 1);
            self.order.swap(i, j);
        }
        // Keep the leading slots of a freshly reshuffled deck disjoint from the most recent picks.
        let guard = self.recent_len.min(total / 2);
        if guard > 0 {
            for slot in 0..guard {
                if self.is_recent(self.order[slot], guard) {
                    if let Some(cand) =
                        (guard..total).find(|&k| !self.is_recent(self.order[k], guard))
                    {
                        self.order.swap(slot, cand);
                    }
                }
            }
        }
        self.len = total;
        self.pos = 0;
        self.pool_mask = active_mask;
    }

    fn next(&mut self, seed: u64, count: u8, pool_mask: u32) -> u8 {
        let active = effective_pool_mask(pool_mask, count);
        if active.is_power_of_two() {
            let pick = (active.trailing_zeros() + 1) as u8;
            self.pool_mask = active;
            self.len = 1;
            self.pos = 1;
            self.push_recent(pick);
            return pick;
        }
        if self.pool_mask != active || self.pos >= self.len {
            self.reshuffle(seed, active);
        }
        let pick = self.order[self.pos];
        self.pos += 1;
        self.push_recent(pick);
        pick
    }
}

/// Picks the next randomized alert background picture (`1..=20`, or `1..=6` on fallback)
/// from the user's enabled randomization pool via a Fisher-Yates shuffle bag so every enabled
/// picture is shown once per full cycle before reshuffling, and recent picks never immediately
/// repeat across a reshuffle boundary.
pub fn random_alert_background() -> u8 {
    let count = crate::native_alert::active_background_count();
    let pool = ALERT_BACKGROUND_POOL.load(Ordering::Relaxed);
    let clock = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let step = RANDOM_BG_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = u64::from(std::process::id());
    let seed = clock ^ step.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ pid.rotate_left(17);
    let mut deck = RANDOM_BG_DECK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    deck.next(seed, count, pool)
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
    fn native_alert_is_on_by_default_and_refuses_unknown_backgrounds() {
        let cfg = parse_config("");
        assert!(cfg.native_alert);
        assert_eq!(cfg.alert_background, 2);
        assert!(cfg.alert_background_random);
        let cfg = parse_config("native_alert = false\nalert_background = 4 ; custom\n");
        assert!(!cfg.native_alert);
        assert_eq!(cfg.alert_background, 4);
        assert_eq!(parse_config("alert_background = 7").alert_background, 7);
        assert_eq!(parse_config("alert_background = 20").alert_background, 20);
        assert_eq!(parse_config("alert_background = 0").alert_background, 2);
        assert_eq!(parse_config("alert_background = 21").alert_background, 2);
        assert_eq!(parse_config("alert_background = -1").alert_background, 2);
        assert_eq!(parse_config("alert_background = blue").alert_background, 2);
        assert!(!parse_config("alert_background_random = false").alert_background_random);
        assert!(parse_config("alert_background_random = maybe").alert_background_random);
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
                native_alert: true,
                alert_background: 2,
                alert_background_random: true,
                alert_background_pool: super::ALL_BACKGROUNDS_MASK,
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
                native_alert: true,
                alert_background: 2,
                alert_background_random: true,
                alert_background_pool: super::ALL_BACKGROUNDS_MASK,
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
                native_alert: true,
                alert_background: 2,
                alert_background_random: true,
                alert_background_pool: super::ALL_BACKGROUNDS_MASK,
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
            vec![
                "warn_outdated_vise",
                "save_before_quit",
                "native_alert",
                "alert_background",
                "alert_background_random",
                "alert_background_pool",
                "language"
            ]
        );
        // Existing custom comment and values are preserved, and warn_outdated_vise is inserted
        // in canonical order between check_updates and skip_confirmation.
        let pos_check = updated.find("check_updates = false").unwrap();
        let pos_warn = updated.find("warn_outdated_vise = true").unwrap();
        let pos_skip = updated.find("skip_confirmation = true").unwrap();
        let pos_save = updated.find("save_before_quit = true").unwrap();
        let pos_bg_random = updated.find("alert_background_random = true").unwrap();
        let pos_lang = updated.find("language = auto").unwrap();
        assert!(updated.starts_with("; custom comment\ncheck_updates = false\n"));
        assert!(
            pos_check < pos_warn
                && pos_warn < pos_skip
                && pos_skip < pos_save
                && pos_save < pos_bg_random
                && pos_bg_random < pos_lang
        );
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
    fn inserts_missing_middle_key_in_exact_template_position() {
        let without_warn = "\
; Check GitHub Releases on startup and show a brief in-game toast if a newer version is out.
; Set to false to disable update checks.
check_updates = false

; Skip the confirmation modal and quit immediately when selecting \"Quit Game\" in the Pause Menu.
skip_confirmation = true

; Offer \"Save and quit\" alongside \"Quit without saving\" in the confirmation panel.
; Confirming \"Save and quit\" triggers the game's autosave and closes the game once it finishes.
; Set to false to use the classic two-button YES/NO quit-without-saving prompt.
save_before_quit = false

; Ask on the game's own full-screen alert instead of the drawn panel.
; The panel is used whenever the alert is not available. Set to false to always use the panel.
native_alert = true

; Picture behind the full-screen alert: 1 to 20 (1 to 6 stock, 7 to 20 extra game silhouettes).
alert_background = 2

; Pick a random picture (1 to 20) behind the full-screen alert each time it opens,
; ignoring alert_background. Set to false to pin a static alert_background instead.
alert_background_random = true

; Which backgrounds (1 to 20) are included in the random rotation: \"all\" or a
; comma-separated list of IDs (e.g. 1,2,4,7,8,14,15). At least one stays enabled.
alert_background_pool = all

; Language of the Pause Menu entry, the confirmation panel, and the update alerts.
; \"auto\" follows the game's own language setting; or pin one of:
; en, fr, de, it, es, pt, pl, ru, ko, ja, zh, zh-tw, tr.
; Followed live: the game is asked for its language every 10 s, and the Pause Menu
; entry is replaced with a newly registered one when that language changes.
language = en
";
        let (updated, added) =
            append_missing_keys(without_warn).expect("warn_outdated_vise should be inserted");
        assert_eq!(added, vec!["warn_outdated_vise"]);
        let expected = default_ini()
            .replace("check_updates = true", "check_updates = false")
            .replace("skip_confirmation = false", "skip_confirmation = true")
            .replace("save_before_quit = true", "save_before_quit = false")
            .replace("language = auto", "language = en");
        assert_eq!(updated, expected);
    }

    #[test]
    fn handles_utf8_bom_and_trailing_blank_lines() {
        let old = "\u{FEFF}check_updates = false\r\nwarn_outdated_vise = false\r\nskip_confirmation = false\r\nsave_before_quit = false\r\nnative_alert = false\r\nalert_background = 0\r\n\r\n\r\n";
        let (updated, added) = append_missing_keys(old)
            .expect("alert_background_random and language should be appended");
        assert_eq!(
            added,
            vec![
                "alert_background_random",
                "alert_background_pool",
                "language"
            ]
        );
        assert!(updated.starts_with("\u{FEFF}check_updates = false\r\n"));
        assert!(
            !updated.contains("\r\n\r\n\r\n"),
            "extra trailing blank lines should be collapsed to one blank line"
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
        assert!(cfg.alert_background_random);
        assert_eq!(cfg.language, None);
    }

    #[test]
    fn random_background_covers_every_picture_and_never_repeats_last() {
        use super::{random_alert_background, BackgroundDeck};

        for count in [6u8, 20u8] {
            let mut deck = BackgroundDeck::new();
            let guard = usize::from(count / 2).min(4);
            let mut prev_tail: Vec<u8> = Vec::new();
            for cycle in 0..8u64 {
                let mut seen = vec![false; usize::from(count) + 1];
                let mut cycle_picks = Vec::with_capacity(usize::from(count));
                for step in 0..u64::from(count) {
                    let entropy = cycle.wrapping_mul(10_007).wrapping_add(step);
                    let pic = deck.next(entropy, count, super::ALL_BACKGROUNDS_MASK);
                    assert!(
                        (1..=count).contains(&pic),
                        "out-of-range pic {pic} for count={count}"
                    );
                    assert!(
                        !seen[usize::from(pic)],
                        "duplicate pic {pic} within single cycle {cycle} (count={count})"
                    );
                    seen[usize::from(pic)] = true;
                    cycle_picks.push(pic);
                }
                // Every picture 1..=count appeared exactly once in this cycle.
                for (pic, hit) in seen.iter().enumerate().skip(1) {
                    assert!(*hit, "pic {pic} missing in cycle {cycle} (count={count})");
                }
                // Leading `guard` picks of the new cycle never repeat the trailing `guard` picks
                // of the previous cycle.
                if !prev_tail.is_empty() {
                    for &head in &cycle_picks[..guard] {
                        assert!(
                            !prev_tail.contains(&head),
                            "reshuffle boundary repeated recent pic {head} (prev_tail={prev_tail:?}, head={:?})",
                            &cycle_picks[..guard]
                        );
                    }
                }
                prev_tail = cycle_picks[cycle_picks.len() - guard..].to_vec();
            }
        }

        let mut prev = random_alert_background();
        assert!((1..=crate::native_alert::MAX_BACKGROUND_COUNT).contains(&prev));
        for _ in 0..50 {
            let next = random_alert_background();
            assert!((1..=6).contains(&next));
            assert_ne!(next, prev, "consecutive opens must not repeat background");
            prev = next;
        }
    }

    #[test]
    fn parses_vise_menu_settings_language_fallback() {
        use super::parse_vise_menu_language;

        // Standard multiline VISE menu settings file with nested "ui" object.
        assert_eq!(
            parse_vise_menu_language("{\n  \"ui\": {\n    \"language\": \"zh-CN\"\n  }\n}\n"),
            Some(Lang::Zh)
        );
        // Minified single-line JSON with Traditional Chinese.
        assert_eq!(
            parse_vise_menu_language(r#"{"version":1,"ui":{"theme":"dark","language":"zh-TW"}}"#),
            Some(Lang::ZhTw)
        );
        // Top-level "language" fallback and UTF-8 BOM tolerance.
        assert_eq!(
            parse_vise_menu_language("\u{FEFF}{\"language\":\"ja\"}"),
            Some(Lang::Ja)
        );
        // Escaped braces/quotes inside string values and nested objects inside "ui" do not
        // confuse depth tracking.
        assert_eq!(
            parse_vise_menu_language(
                r#"{"note":"{\"language\":\"fr\"}","other":{"language":"es"},"ui":{"items":[{"language":"pl"}],"language":"de"}}"#
            ),
            Some(Lang::De)
        );
        // Unrelated nested object's "language" is ignored.
        assert_eq!(
            parse_vise_menu_language(r#"{"other":{"language":"fr"}}"#),
            None
        );
        // "ui"."language" takes precedence over top-level "language", including "auto".
        assert_eq!(
            parse_vise_menu_language(r#"{"language":"fr","ui":{"language":"auto"}}"#),
            None
        );
        assert_eq!(
            parse_vise_menu_language(r#"{"ui":{"language":"en"}}"#),
            Some(Lang::En)
        );
        assert_eq!(
            parse_vise_menu_language(r#"{"ui":{"language":"auto"}}"#),
            None
        );
        assert_eq!(
            parse_vise_menu_language(r#"{"ui":{"language":"klingon"}}"#),
            None
        );
        assert_eq!(parse_vise_menu_language(r#"{"ui":{"language":123}}"#), None);
        assert_eq!(parse_vise_menu_language(r#"{"ui":{"language":"zh"#), None);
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
            parse_config("language = zh-TW ; traditional\n").language,
            Some(Lang::ZhTw),
            "traditional chinese pins zh-tw separately from simplified zh"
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

    #[test]
    fn update_ini_values_preserves_comments_and_round_trips_all_fields() {
        let initial = "; custom user header\n".to_string() + &default_ini();
        let next = super::LiveConfigSnapshot {
            check_updates: false,
            warn_outdated_vise: false,
            skip_confirmation: true,
            save_before_quit: false,
            native_alert: false,
            alert_background: 5,
            alert_background_random: false,
            alert_background_pool: super::bg_pool_bit(2)
                | super::bg_pool_bit(7)
                | super::bg_pool_bit(14),
            language: Some(Lang::ZhTw),
        };
        let written = super::update_ini_values(&initial, next);
        assert!(written.starts_with("; custom user header\n"));
        assert!(written.contains("alert_background_pool = 2,7,14\n"));
        assert!(written.contains("language = zh-tw\n"));
        let parsed = parse_config(&written);
        assert_eq!(parsed.check_updates, next.check_updates);
        assert_eq!(parsed.warn_outdated_vise, next.warn_outdated_vise);
        assert_eq!(parsed.skip_confirmation, next.skip_confirmation);
        assert_eq!(parsed.save_before_quit, next.save_before_quit);
        assert_eq!(parsed.native_alert, next.native_alert);
        assert_eq!(parsed.alert_background, next.alert_background);
        assert_eq!(parsed.alert_background_random, next.alert_background_random);
        assert_eq!(parsed.alert_background_pool, next.alert_background_pool);
        assert_eq!(parsed.language, next.language);
    }

    #[test]
    fn background_pool_parsing_formatting_and_deck_subset() {
        use super::{
            bg_pool_bit, format_background_pool, parse_background_pool, BackgroundDeck,
            ALL_BACKGROUNDS_MASK,
        };

        assert_eq!(parse_background_pool("all"), Some(ALL_BACKGROUNDS_MASK));
        assert_eq!(parse_background_pool("ALL"), Some(ALL_BACKGROUNDS_MASK));
        assert_eq!(parse_background_pool(""), None);
        assert_eq!(parse_background_pool("0,21,nope"), None);
        let subset = bg_pool_bit(1) | bg_pool_bit(8) | bg_pool_bit(15);
        assert_eq!(parse_background_pool("15, 1, 8, 99, 1"), Some(subset));
        assert_eq!(format_background_pool(subset), "1,8,15");
        assert_eq!(format_background_pool(ALL_BACKGROUNDS_MASK), "all");
        assert_eq!(format_background_pool(0), "all");

        let mut deck = BackgroundDeck::new();
        for cycle in 0..6u64 {
            let mut picks = Vec::new();
            for step in 0..3u64 {
                picks.push(deck.next(cycle * 97 + step, 20, subset));
            }
            picks.sort_unstable();
            assert_eq!(picks, vec![1, 8, 15]);
        }

        // Single-item pool returns that item without looping.
        let single = bg_pool_bit(14);
        for step in 0..5u64 {
            assert_eq!(deck.next(step, 20, single), 14);
        }
    }

    #[test]
    fn malformed_booleans_fall_back_to_defaults_without_corrupting_siblings() {
        let cfg = parse_config(
            "check_updates = nope\nwarn_outdated_vise = 42\nskip_confirmation = maybe\nsave_before_quit = false\nalert_background_random = 42\n",
        );
        assert_eq!(
            cfg,
            ParsedConfig {
                check_updates: true,
                warn_outdated_vise: true,
                skip_confirmation: false,
                save_before_quit: false,
                native_alert: true,
                alert_background: 2,
                alert_background_random: true,
                alert_background_pool: super::ALL_BACKGROUNDS_MASK,
                language: None,
            }
        );
    }

    #[test]
    fn sync_ini_keys_prunes_explicitly_deprecated_keys_and_preserves_custom_lines() {
        use super::sync_ini_keys;

        let mut old = default_ini();
        old.push_str(
            "\n; --- Legacy ---\n; Retired toggle comment\nold_toggle = true\n\n; Keep my note\ncustom_note = hello\n",
        );
        let synced = sync_ini_keys(&old, &["old_toggle"]).expect("deprecated key should be pruned");
        assert!(synced.added.is_empty());
        assert_eq!(synced.removed, vec!["old_toggle"]);
        assert!(!synced.text.contains("old_toggle"));
        assert!(!synced.text.contains("Retired toggle comment"));
        assert!(synced.text.contains("; --- Legacy ---"));
        assert!(synced.text.contains("custom_note = hello"));
        assert!(!synced.text.contains("\n\n\n"));
        assert!(sync_ini_keys(&synced.text, &["old_toggle"]).is_none());
    }

    #[test]
    fn default_ini_matches_example_file_verbatim() {
        let example = include_str!("../NativeQuit.ini.example").replace("\r\n", "\n");
        assert_eq!(default_ini(), example);
    }

    #[test]
    fn sync_ini_keys_preserves_section_divider_above_anchor_key() {
        let old = "; --- General ---\nwarn_outdated_vise = true\nskip_confirmation = false\nsave_before_quit = true\nnative_alert = true\nalert_background = 2\nalert_background_random = false\nalert_background_pool = all\nlanguage = auto\n";
        let (updated, added) = append_missing_keys(old).expect("check_updates should be inserted");
        assert_eq!(added, vec!["check_updates"]);
        let div_pos = updated.find("; --- General ---").unwrap();
        let check_pos = updated.find("check_updates = true").unwrap();
        let warn_pos = updated.find("warn_outdated_vise = true").unwrap();
        assert!(
            div_pos < check_pos && check_pos < warn_pos,
            "check_updates should be inserted below the section divider, got:\n{updated}"
        );
    }

    #[test]
    fn atomic_write_creates_and_overwrites_ini_without_leaving_temp_file() {
        use super::write_text_file_atomic;

        let dir = std::env::temp_dir().join(format!(
            "native_quit_atomic_ini_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ini_path = dir.join("NativeQuit.ini");

        write_text_file_atomic(&ini_path, "skip_confirmation = true\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(&ini_path).unwrap(),
            "skip_confirmation = true\n"
        );
        write_text_file_atomic(&ini_path, "skip_confirmation = false\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(&ini_path).unwrap(),
            "skip_confirmation = false\n"
        );
        let entries: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["NativeQuit.ini"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
