//! One-time in-game feature alerts tracked under `<plugins_dir>/NativeSeries/NativeQuit/seen_features.txt`.
//!
//! Keeps seen-feature state outside `NativeQuit.ini` so `.asi`-only upgrades still show
//! one-time announcements without cluttering user config files. To announce a new feature
//! in a future release, append a single [`FeatureAnnouncement`] entry to [`FEATURES`].

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use crate::log;
use crate::update_check::UpdateNotice;

/// Maximum number of unseen feature alerts shown to a returning user who skipped several releases.
/// Older unseen entries beyond this cap are silently marked as seen.
pub const MAX_UNSEEN_ALERTS: usize = 2;

/// Declarative definition of a one-time feature announcement.
#[derive(Clone, Copy)]
pub struct FeatureAnnouncement {
    /// Stable ID persisted to `seen_features.txt` once shown.
    pub id: &'static str,
    /// When `true`, still shows on the initial creation of `seen_features.txt` instead of being
    /// silently seeded into the baseline. Use only for a single transition release.
    pub bypass_fresh_baseline: bool,
    /// Returns `true` when this announcement applies to the current configuration.
    pub is_applicable: fn() -> bool,
    /// Returns `(title, line1, line2)` for the current UI language.
    pub resolve_text: fn() -> (&'static str, &'static str, &'static str),
}

pub const FEATURE_SAVE_BEFORE_QUIT: &str = "save_before_quit";
pub const FEATURE_ALERT_BACKGROUND_RANDOM: &str = "alert_background_random";
pub const FEATURE_ALERT_BACKGROUND_POOL: &str = "alert_background_pool";

fn save_before_quit_text() -> (&'static str, &'static str, &'static str) {
    let t = crate::lang::strings();
    let line2 = if crate::vise::settings_entry_registered() {
        t.feature_save_line2
    } else {
        t.feature_save_ini_line2
    };
    (t.feature_alert_title, t.feature_save_line1, line2)
}

fn alert_background_random_text() -> (&'static str, &'static str, &'static str) {
    let t = crate::lang::strings();
    let line2 = if crate::vise::settings_entry_registered() {
        t.feature_random_bg_line2
    } else {
        t.feature_random_bg_ini_line2
    };
    (t.feature_alert_title, t.feature_random_bg_line1, line2)
}

fn alert_background_pool_text() -> (&'static str, &'static str, &'static str) {
    let t = crate::lang::strings();
    let line2 = if crate::vise::settings_entry_registered() {
        t.feature_bg_pool_line2
    } else {
        t.feature_bg_pool_ini_line2
    };
    (t.feature_alert_title, t.feature_bg_pool_line1, line2)
}

/// Ordered registry of one-time feature announcements. Unseen applicable entries are queued
/// FIFO on startup and shown one at a time.
pub const FEATURES: &[FeatureAnnouncement] = &[
    FeatureAnnouncement {
        id: FEATURE_SAVE_BEFORE_QUIT,
        bypass_fresh_baseline: false,
        is_applicable: crate::config::save_before_quit_enabled,
        resolve_text: save_before_quit_text,
    },
    FeatureAnnouncement {
        id: FEATURE_ALERT_BACKGROUND_RANDOM,
        bypass_fresh_baseline: false,
        is_applicable: crate::config::alert_background_random_enabled,
        resolve_text: alert_background_random_text,
    },
    FeatureAnnouncement {
        id: FEATURE_ALERT_BACKGROUND_POOL,
        bypass_fresh_baseline: false,
        is_applicable: crate::config::alert_background_random_enabled,
        resolve_text: alert_background_pool_text,
    },
];

struct PendingQueue {
    path: PathBuf,
    entries: VecDeque<&'static FeatureAnnouncement>,
}

static HAS_PENDING: AtomicBool = AtomicBool::new(false);
static PENDING: Mutex<Option<PendingQueue>> = Mutex::new(None);

/// Returns `<plugin_dir>/NativeSeries/NativeQuit/seen_features.txt`.
pub fn state_path(plugin_dir: &Path) -> PathBuf {
    plugin_dir
        .join("NativeSeries")
        .join("NativeQuit")
        .join("seen_features.txt")
}

/// Returns `true` if `feature_id` is already recorded in `path`.
pub fn is_seen(path: &Path, feature_id: &str) -> bool {
    let Ok(contents) = crate::read_bounded_utf8(path, crate::MAX_STATE_FILE_BYTES) else {
        return false;
    };
    contents
        .trim_start_matches('\u{FEFF}')
        .lines()
        .any(|line| line.trim() == feature_id)
}

/// Persists `feature_id` into `path` (creating parent directories as needed).
pub fn record_seen(path: &Path, feature_id: &str) -> std::io::Result<()> {
    if is_seen(path, feature_id) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let needs_leading_nl = crate::read_bounded_utf8(path, crate::MAX_STATE_FILE_BYTES)
        .is_ok_and(|text| !text.is_empty() && !text.ends_with('\n'));
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    if needs_leading_nl {
        file.write_all(b"\n")?;
    }
    writeln!(file, "{feature_id}")?;
    Ok(())
}

fn collect_unseen(
    path: &Path,
    features: &'static [FeatureAnnouncement],
) -> VecDeque<&'static FeatureAnnouncement> {
    let mut queue = VecDeque::new();
    for feat in features {
        if !(feat.is_applicable)() {
            continue;
        }
        if is_seen(path, feat.id) {
            continue;
        }
        queue.push_back(feat);
    }
    queue
}

fn ensure_state_file_exists(path: &Path) {
    if path.exists() {
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = OpenOptions::new().create(true).append(true).open(path);
}

fn prepare_queue(
    path: &Path,
    features: &'static [FeatureAnnouncement],
) -> VecDeque<&'static FeatureAnnouncement> {
    // `seen_features.txt` is the sole source of truth for new vs returning users.
    // On first startup when it does not exist yet, create it immediately (even if empty) and
    // silently seed all current features unless marked `bypass_fresh_baseline`.
    let mut queue = if path.exists() {
        collect_unseen(path, features)
    } else {
        ensure_state_file_exists(path);
        let mut q = VecDeque::new();
        for feat in features {
            if feat.bypass_fresh_baseline {
                if (feat.is_applicable)() {
                    q.push_back(feat);
                }
            } else {
                let _ = record_seen(path, feat.id);
            }
        }
        q
    };

    // Keep at most MAX_UNSEEN_ALERTS and silently retire any older unseen entries.
    while queue.len() > MAX_UNSEEN_ALERTS {
        if let Some(older) = queue.pop_front() {
            let _ = record_seen(path, older.id);
        }
    }
    queue
}

/// Queues unseen, applicable feature announcements from [`FEATURES`], creating
/// `seen_features.txt` on first launch and capping returning-user backlogs at [`MAX_UNSEEN_ALERTS`].
pub fn init(plugin_dir: Option<&Path>) {
    let Some(dir) = plugin_dir else {
        return;
    };
    let path = state_path(dir);
    let entries = prepare_queue(&path, FEATURES);
    if entries.is_empty() {
        return;
    }
    let ids: Vec<&str> = entries.iter().map(|f| f.id).collect();
    log::line(&format!(
        "NativeQuit: queued {} one-time feature alert(s): {}",
        ids.len(),
        ids.join(", ")
    ));
    *PENDING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(PendingQueue { path, entries });
    HAS_PENDING.store(true, Ordering::Release);
}

pub fn has_pending() -> bool {
    HAS_PENDING.load(Ordering::Acquire)
}

pub fn peek_pending() -> Option<UpdateNotice> {
    if !has_pending() {
        return None;
    }
    let guard = PENDING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let feat = guard.as_ref()?.entries.front()?;
    let (title, line1, line2) = (feat.resolve_text)();
    Some(UpdateNotice::FeatureAlert {
        title: title.to_string(),
        line1: line1.to_string(),
        line2: line2.to_string(),
    })
}

static PENDING_SEEN_WRITE: Mutex<Option<(&'static str, PathBuf)>> = Mutex::new(None);
static HAS_PENDING_SEEN_WRITE: AtomicBool = AtomicBool::new(false);

/// Queues the front pending feature alert to be persisted off the DX12 Present thread.
pub fn mark_shown() {
    let entry = {
        let guard = PENDING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .as_ref()
            .and_then(|q| q.entries.front().map(|f| (f.id, q.path.clone())))
    };
    if let Some((id, path)) = entry {
        *PENDING_SEEN_WRITE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((id, path));
        HAS_PENDING_SEEN_WRITE.store(true, Ordering::Release);
    }
}

/// Flushes any queued seen-feature write on the script tick or shutdown (never inside `on_hud`).
pub fn flush_pending_seen() {
    if !HAS_PENDING_SEEN_WRITE.swap(false, Ordering::AcqRel) {
        return;
    }
    let entry = PENDING_SEEN_WRITE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    if let Some((id, path)) = entry {
        if let Err(err) = record_seen(&path, id) {
            log::line(&format!(
                "NativeQuit: failed to write seen feature state: {err}"
            ));
        }
    }
}

/// Pops the finished front alert so any remaining queued alerts can display next.
pub fn clear_pending() {
    let mut guard = PENDING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let still_pending = if let Some(q) = guard.as_mut() {
        let _ = q.entries.pop_front();
        if q.entries.is_empty() {
            *guard = None;
            false
        } else {
            true
        }
    } else {
        false
    };
    HAS_PENDING.store(still_pending, Ordering::Release);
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

    fn always_on() -> bool {
        true
    }

    fn always_off() -> bool {
        false
    }

    fn sample_text_a() -> (&'static str, &'static str, &'static str) {
        ("Title A", "Line A1", "Line A2")
    }

    fn sample_text_b() -> (&'static str, &'static str, &'static str) {
        ("Title B", "Line B1", "Line B2")
    }

    static TEST_FEATURES: &[FeatureAnnouncement] = &[
        FeatureAnnouncement {
            id: "feat_a",
            bypass_fresh_baseline: false,
            is_applicable: always_on,
            resolve_text: sample_text_a,
        },
        FeatureAnnouncement {
            id: "feat_disabled",
            bypass_fresh_baseline: false,
            is_applicable: always_off,
            resolve_text: sample_text_a,
        },
        FeatureAnnouncement {
            id: "feat_b",
            bypass_fresh_baseline: false,
            is_applicable: always_on,
            resolve_text: sample_text_b,
        },
    ];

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

        // Appending to a hand-edited file without a trailing newline must start on a new line.
        let no_nl = root.join("no_nl.txt");
        fs::write(&no_nl, "manual_entry").unwrap();
        record_seen(&no_nl, "next_entry").unwrap();
        assert!(is_seen(&no_nl, "manual_entry"));
        assert!(is_seen(&no_nl, "next_entry"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn collect_unseen_preserves_fifo_order_and_skips_seen_or_inapplicable() {
        let root = temp_dir("queue");
        let path = state_path(&root);

        let all = collect_unseen(&path, TEST_FEATURES);
        let ids: Vec<&str> = all.iter().map(|f| f.id).collect();
        assert_eq!(ids, vec!["feat_a", "feat_b"]);

        record_seen(&path, "feat_a").unwrap();
        let remaining = collect_unseen(&path, TEST_FEATURES);
        let ids: Vec<&str> = remaining.iter().map(|f| f.id).collect();
        assert_eq!(ids, vec!["feat_b"]);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn fresh_install_creates_baseline_and_respects_bypass_exclusion() {
        static WITH_BYPASS: &[FeatureAnnouncement] = &[
            FeatureAnnouncement {
                id: "old_feat",
                bypass_fresh_baseline: false,
                is_applicable: always_on,
                resolve_text: sample_text_a,
            },
            FeatureAnnouncement {
                id: "transition_feat",
                bypass_fresh_baseline: true,
                is_applicable: always_on,
                resolve_text: sample_text_b,
            },
        ];
        let root = temp_dir("fresh");
        let path = state_path(&root);

        let queued = prepare_queue(&path, WITH_BYPASS);
        let ids: Vec<&str> = queued.iter().map(|f| f.id).collect();
        assert!(path.exists());
        assert_eq!(ids, vec!["transition_feat"]);
        assert!(is_seen(&path, "old_feat"));
        assert!(!is_seen(&path, "transition_feat"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_registry_still_creates_seen_features_file() {
        let root = temp_dir("empty");
        let path = state_path(&root);
        let queued = prepare_queue(&path, &[]);
        assert!(queued.is_empty());
        assert!(path.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn returning_user_backlog_caps_to_latest_and_retires_older() {
        static MANY: &[FeatureAnnouncement] = &[
            FeatureAnnouncement {
                id: "f1",
                bypass_fresh_baseline: false,
                is_applicable: always_on,
                resolve_text: sample_text_a,
            },
            FeatureAnnouncement {
                id: "f2",
                bypass_fresh_baseline: false,
                is_applicable: always_on,
                resolve_text: sample_text_a,
            },
            FeatureAnnouncement {
                id: "f3",
                bypass_fresh_baseline: false,
                is_applicable: always_on,
                resolve_text: sample_text_b,
            },
            FeatureAnnouncement {
                id: "f4",
                bypass_fresh_baseline: false,
                is_applicable: always_on,
                resolve_text: sample_text_b,
            },
        ];
        let root = temp_dir("cap");
        let path = state_path(&root);
        ensure_state_file_exists(&path);

        let queued = prepare_queue(&path, MANY);
        let ids: Vec<&str> = queued.iter().map(|f| f.id).collect();
        assert_eq!(ids, vec!["f3", "f4"]);
        assert!(is_seen(&path, "f1"));
        assert!(is_seen(&path, "f2"));
        assert!(!is_seen(&path, "f3"));
        assert!(!is_seen(&path, "f4"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn production_features_seed_silently_on_fresh_install_and_queue_on_upgrade() {
        let fresh_root = temp_dir("prod_fresh");
        let fresh_path = state_path(&fresh_root);
        let fresh_queue = prepare_queue(&fresh_path, FEATURES);
        assert!(
            fresh_queue.is_empty(),
            "fresh install should silently seed save_before_quit instead of showing a toast"
        );
        assert!(is_seen(&fresh_path, FEATURE_SAVE_BEFORE_QUIT));
        assert!(is_seen(&fresh_path, FEATURE_ALERT_BACKGROUND_RANDOM));
        assert!(is_seen(&fresh_path, FEATURE_ALERT_BACKGROUND_POOL));
        let _ = fs::remove_dir_all(&fresh_root);

        let upgrade_root = temp_dir("prod_upgrade");
        let upgrade_path = state_path(&upgrade_root);
        ensure_state_file_exists(&upgrade_path);
        let upgrade_queue = prepare_queue(&upgrade_path, FEATURES);
        let ids: Vec<&str> = upgrade_queue.iter().map(|f| f.id).collect();
        let mut expected = Vec::new();
        if crate::config::save_before_quit_enabled() {
            expected.push(FEATURE_SAVE_BEFORE_QUIT);
        }
        if crate::config::alert_background_random_enabled() {
            expected.push(FEATURE_ALERT_BACKGROUND_RANDOM);
            expected.push(FEATURE_ALERT_BACKGROUND_POOL);
        }
        if expected.len() > MAX_UNSEEN_ALERTS {
            let skip = expected.len() - MAX_UNSEEN_ALERTS;
            expected.drain(..skip);
        }
        assert_eq!(ids, expected);
        let _ = fs::remove_dir_all(&upgrade_root);
    }
}
