//! Optional "save, then quit" sequence (`save_before_quit = true`).
//!
//! The title only runs its scripts, and so only accepts a save request, while it is not
//! paused. Confirming the panel therefore leaves the Pause Menu, asks for the title's own
//! autosave, waits until the host has seen that save handed to storage, and only then lets
//! the game close. When any of this does not happen, the game stays open and says so: a
//! save that cannot be confirmed is never reported as done.
//!
//! This file holds the decisions only, with time passed in, so they can be tested.

/// `MISC::_REQUEST_SCRIPT_SAVE`: the title's free-roam autosave, which writes the autosave
/// slot. `_PLM_QUEUE_SAVEGAME_OPERATION` is not usable here: it reports success but only
/// fills a buffer in memory.
pub const REQUEST_SAVE_HASH: u64 = 0xC558_FB94_2845_F764;
/// `VISE::_STORY_SAVE_WRITE_COUNT`: story saves the host has seen submitted to storage.
pub const SAVE_WRITE_COUNT_HASH: u64 = 0x5649_5345_5354_4F04;
/// `MISC::_IS_SAVE_IN_PROGRESS` (`() -> bool`).
pub const IS_SAVE_IN_PROGRESS_HASH: u64 = 0xF5B0_5E48_C919_637E;
/// `SCRIPT::_SAVEGAME_IS_AUTOSAVE_ENABLED` (`() -> bool`).
pub const SAVEGAME_IS_AUTOSAVE_ENABLED_HASH: u64 = 0x3CFB_9100_DA26_9303;

/// Lets the panel release the pause page before the Pause Menu is asked to close.
const RESUME_DELAY_MS: u64 = 350;
const RESUME_RETRY_MS: u64 = 700;
const RESUME_MAX_PRESSES: u32 = 4;
const RESUME_TIMEOUT_MS: u64 = 6_000;
/// The title refuses an autosave during a mission, among others.
const REQUEST_RETRY_MS: u64 = 1_000;
const REQUEST_TIMEOUT_MS: u64 = 8_000;
const WRITE_TIMEOUT_MS: u64 = 15_000;
/// The save is counted when it is submitted; this leaves the asynchronous write time to end.
const SETTLE_MS: u64 = 1_500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    Resuming { since: u64, presses: u32 },
    Requesting { since: u64, last_try: Option<u64> },
    Writing { since: u64, baseline: u64 },
    Settling { since: u64 },
    Quitting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameAction {
    None,
    /// Close the Pause Menu (carries the 0-based attempt index so the caller can alternate
    /// between gamepad Start and keyboard Esc on retry).
    LeavePause {
        attempt: u32,
    },
    /// The save is on disk: close the game.
    Quit,
    /// Saving could not be confirmed: dismiss the saving overlay and keep the game open.
    Abort,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveAttempt {
    /// Save request was accepted; now wait for `write_count` to advance.
    Accepted,
    /// Transient refusal (e.g. another save is already in progress); retry until timeout.
    Retry,
    /// Saving is natively blocked right now (mission, cutscene, wanted, dead, autosave off);
    /// fail immediately without retrying.
    Blocked,
}

#[derive(Debug)]
pub struct SaveFlow {
    phase: Phase,
    aborted: bool,
}

impl SaveFlow {
    pub const fn new() -> Self {
        Self {
            phase: Phase::Idle,
            aborted: false,
        }
    }

    pub fn start(&mut self, now: u64) {
        self.aborted = false;
        self.phase = Phase::Resuming {
            since: now,
            presses: 0,
        };
    }

    /// A save is on its way (or done): the Pause Menu entry must not act meanwhile.
    pub fn is_busy(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    fn abort(&mut self) {
        self.phase = Phase::Idle;
        self.aborted = true;
    }

    /// Runs every drawn frame, paused or not.
    pub fn on_frame(&mut self, now: u64, paused: bool) -> FrameAction {
        if std::mem::take(&mut self.aborted) {
            return FrameAction::Abort;
        }
        match self.phase {
            Phase::Idle | Phase::Quitting => {}
            Phase::Resuming { since, presses } => {
                let waited = now.saturating_sub(since);
                let due = RESUME_DELAY_MS + u64::from(presses) * RESUME_RETRY_MS;
                if waited >= RESUME_TIMEOUT_MS {
                    self.phase = Phase::Idle;
                    return FrameAction::Abort;
                } else if paused && presses < RESUME_MAX_PRESSES && waited >= due {
                    self.phase = Phase::Resuming {
                        since,
                        presses: presses + 1,
                    };
                    return FrameAction::LeavePause { attempt: presses };
                }
            }
            // Also ends these when the player pauses again and the script side stops.
            Phase::Requesting { since, .. } => {
                if now.saturating_sub(since) >= REQUEST_TIMEOUT_MS {
                    self.phase = Phase::Idle;
                    return FrameAction::Abort;
                }
            }
            Phase::Writing { since, .. } => {
                if now.saturating_sub(since) >= WRITE_TIMEOUT_MS {
                    self.phase = Phase::Idle;
                    return FrameAction::Abort;
                }
            }
            Phase::Settling { since } => {
                if now.saturating_sub(since) >= SETTLE_MS {
                    self.phase = Phase::Quitting;
                    return FrameAction::Quit;
                }
            }
        }
        FrameAction::None
    }

    /// Runs on the script thread, which only happens while the game is not paused.
    /// `write_count` is `None` when the host cannot tell; `request` asks for the save.
    pub fn on_script_tick(
        &mut self,
        now: u64,
        mut write_count: impl FnMut() -> Option<u64>,
        mut request: impl FnMut() -> SaveAttempt,
    ) {
        if let Phase::Resuming { .. } = self.phase {
            self.phase = Phase::Requesting {
                since: now,
                last_try: None,
            };
        }
        match self.phase {
            Phase::Requesting { since, last_try } => {
                if last_try.is_some_and(|t| now.saturating_sub(t) < REQUEST_RETRY_MS) {
                    return;
                }
                let Some(baseline) = write_count() else {
                    self.abort();
                    return;
                };
                match request() {
                    SaveAttempt::Accepted => {
                        self.phase = Phase::Writing {
                            since: now,
                            baseline,
                        };
                    }
                    SaveAttempt::Retry => {
                        self.phase = Phase::Requesting {
                            since,
                            last_try: Some(now),
                        };
                    }
                    SaveAttempt::Blocked => {
                        self.abort();
                    }
                }
            }
            Phase::Writing { baseline, .. }
                if write_count().is_some_and(|count| count > baseline) =>
            {
                self.phase = Phase::Settling { since: now };
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resumed(now: u64) -> SaveFlow {
        let mut flow = SaveFlow::new();
        flow.start(now);
        flow
    }

    #[test]
    fn quits_only_after_the_save_was_written() {
        let mut flow = resumed(0);
        assert_eq!(flow.on_frame(100, true), FrameAction::None);
        assert_eq!(
            flow.on_frame(400, true),
            FrameAction::LeavePause { attempt: 0 }
        );
        assert_eq!(flow.on_frame(410, true), FrameAction::None);
        flow.on_script_tick(600, || Some(7), || SaveAttempt::Accepted);
        flow.on_script_tick(700, || Some(7), || panic!("asked twice"));
        assert_eq!(flow.on_frame(5_000, false), FrameAction::None);
        flow.on_script_tick(5_100, || Some(8), || panic!("asked twice"));
        assert_eq!(flow.on_frame(5_200, false), FrameAction::None);
        assert_eq!(flow.on_frame(6_700, false), FrameAction::Quit);
        assert_eq!(flow.on_frame(6_800, false), FrameAction::None);
        assert!(flow.is_busy());
    }

    #[test]
    fn a_refused_save_is_retried_then_aborts_cleanly() {
        let mut flow = resumed(0);
        let mut asked = 0;
        for now in (500..8_400).step_by(100) {
            flow.on_script_tick(
                now,
                || Some(1),
                || {
                    asked += 1;
                    SaveAttempt::Retry
                },
            );
            assert_eq!(flow.on_frame(now, false), FrameAction::None);
        }
        assert_eq!(asked, 8);
        assert_eq!(flow.on_frame(8_500, false), FrameAction::Abort);
        assert!(!flow.is_busy());
    }

    #[test]
    fn a_natively_blocked_save_aborts_immediately_without_retrying() {
        let mut flow = resumed(0);
        let mut asked = 0;
        flow.on_script_tick(
            500,
            || Some(1),
            || {
                asked += 1;
                SaveAttempt::Blocked
            },
        );
        assert_eq!(asked, 1);
        assert!(!flow.is_busy());
        assert_eq!(flow.on_frame(510, false), FrameAction::Abort);
    }

    #[test]
    fn an_accepted_save_that_is_never_written_aborts() {
        let mut flow = resumed(0);
        flow.on_script_tick(500, || Some(3), || SaveAttempt::Accepted);
        for now in (600..15_500).step_by(100) {
            flow.on_script_tick(now, || Some(3), || SaveAttempt::Accepted);
            assert_eq!(flow.on_frame(now, false), FrameAction::None);
        }
        assert_eq!(flow.on_frame(15_500, false), FrameAction::Abort);
        assert!(!flow.is_busy());
    }

    #[test]
    fn a_host_that_cannot_confirm_a_save_is_not_trusted() {
        let mut flow = resumed(0);
        flow.on_script_tick(500, || None, || panic!("must not ask"));
        assert!(!flow.is_busy());
        assert_eq!(flow.on_frame(510, false), FrameAction::Abort);
    }

    #[test]
    fn a_pause_menu_that_stays_open_retries_then_aborts() {
        let mut flow = resumed(0);
        let mut presses = 0;
        let mut aborted = false;
        for now in (0..=6_000).step_by(50) {
            match flow.on_frame(now, true) {
                FrameAction::LeavePause { attempt } => {
                    assert_eq!(attempt, presses);
                    presses += 1;
                }
                FrameAction::Abort => aborted = true,
                _ => {}
            }
        }
        assert_eq!(presses, 4);
        assert!(aborted);
        assert!(!flow.is_busy());
    }

    #[test]
    fn no_key_is_pressed_once_the_game_runs_again() {
        let mut flow = resumed(0);
        for now in (0..5_900).step_by(100) {
            assert_eq!(flow.on_frame(now, false), FrameAction::None);
        }
    }
}
