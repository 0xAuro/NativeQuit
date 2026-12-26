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
/// `VISE::_IS_MISSION_ACTIVE` (`() -> bool`): verified VISE built-in native.
pub const IS_MISSION_ACTIVE_HASH: u64 = 0x5649_5345_5354_4F02;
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
/// Another save is already in progress: poll once a second up to 8 seconds.
const REQUEST_RETRY_MS: u64 = 1_000;
const REQUEST_TIMEOUT_MS: u64 = 8_000;
/// Game refused the save while no save is in progress: allow one short retry, then fail fast.
const REFUSED_RETRY_MS: u64 = 400;
const MAX_REFUSED_RETRIES: u32 = 1;
const WRITE_TIMEOUT_MS: u64 = 15_000;
/// The save is counted when it is submitted; wait at least `SETTLE_MIN_MS` once
/// `!save_in_progress`, or hold up to `SETTLE_MAX_MS` while `save_in_progress` remains true.
const SETTLE_MIN_MS: u64 = 600;
const SETTLE_MAX_MS: u64 = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    Resuming {
        since: u64,
        presses: u32,
    },
    Requesting {
        since: u64,
        last_try: Option<u64>,
        retry_delay_ms: u64,
        refusals: u32,
    },
    Writing {
        since: u64,
        baseline: u64,
    },
    Settling {
        since: u64,
        save_in_progress: bool,
    },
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
    /// Another save is already in progress (`_IS_SAVE_IN_PROGRESS != 0`); retry until 8 s timeout.
    BusyInProgress,
    /// The game refused `_REQUEST_SCRIPT_SAVE` while no save is in progress; allow 1 retry at
    /// `+400 ms` then abort cleanly.
    Refused,
    /// Saving is natively blocked right now (active mission, autosave off); fail immediately.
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
            Phase::Settling {
                since,
                save_in_progress,
            } => {
                let elapsed = now.saturating_sub(since);
                if (!save_in_progress && elapsed >= SETTLE_MIN_MS) || elapsed >= SETTLE_MAX_MS {
                    self.phase = Phase::Quitting;
                    return FrameAction::Quit;
                }
            }
        }
        FrameAction::None
    }

    /// Runs on the script thread, which only happens while the game is not paused.
    /// `write_count` is `None` when the host cannot tell; `request` asks for the save;
    /// `is_save_in_progress` tracks whether storage flush is still active while settling.
    pub fn on_script_tick(
        &mut self,
        now: u64,
        mut write_count: impl FnMut() -> Option<u64>,
        mut request: impl FnMut() -> SaveAttempt,
        mut is_save_in_progress: impl FnMut() -> bool,
    ) {
        if let Phase::Resuming { .. } = self.phase {
            self.phase = Phase::Requesting {
                since: now,
                last_try: None,
                retry_delay_ms: REQUEST_RETRY_MS,
                refusals: 0,
            };
        }
        match self.phase {
            Phase::Requesting {
                since,
                last_try,
                retry_delay_ms,
                refusals,
            } => {
                if last_try.is_some_and(|t| now.saturating_sub(t) < retry_delay_ms) {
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
                    SaveAttempt::BusyInProgress => {
                        self.phase = Phase::Requesting {
                            since,
                            last_try: Some(now),
                            retry_delay_ms: REQUEST_RETRY_MS,
                            refusals: 0,
                        };
                    }
                    SaveAttempt::Refused => {
                        if refusals >= MAX_REFUSED_RETRIES {
                            self.abort();
                        } else {
                            self.phase = Phase::Requesting {
                                since,
                                last_try: Some(now),
                                retry_delay_ms: REFUSED_RETRY_MS,
                                refusals: refusals + 1,
                            };
                        }
                    }
                    SaveAttempt::Blocked => {
                        self.abort();
                    }
                }
            }
            Phase::Writing { baseline, .. }
                if write_count().is_some_and(|count| count > baseline) =>
            {
                self.phase = Phase::Settling {
                    since: now,
                    save_in_progress: is_save_in_progress(),
                };
            }
            Phase::Settling {
                ref mut save_in_progress,
                ..
            } => {
                *save_in_progress = is_save_in_progress();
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
    fn quits_only_after_the_save_was_written_and_settled() {
        let mut flow = resumed(0);
        assert_eq!(flow.on_frame(100, true), FrameAction::None);
        assert_eq!(
            flow.on_frame(400, true),
            FrameAction::LeavePause { attempt: 0 }
        );
        assert_eq!(flow.on_frame(410, true), FrameAction::None);
        flow.on_script_tick(600, || Some(7), || SaveAttempt::Accepted, || false);
        flow.on_script_tick(700, || Some(7), || panic!("asked twice"), || false);
        assert_eq!(flow.on_frame(5_000, false), FrameAction::None);
        flow.on_script_tick(5_100, || Some(8), || panic!("asked twice"), || false);
        assert_eq!(flow.on_frame(5_200, false), FrameAction::None);
        assert_eq!(flow.on_frame(5_699, false), FrameAction::None);
        assert_eq!(flow.on_frame(5_700, false), FrameAction::Quit);
        assert_eq!(flow.on_frame(5_800, false), FrameAction::None);
        assert!(flow.is_busy());
    }

    #[test]
    fn adaptive_settling_waits_while_save_in_progress_then_quits_at_cap() {
        let mut flow = resumed(0);
        flow.on_script_tick(400, || Some(1), || SaveAttempt::Accepted, || true);
        // Write submitted at t=1000 while storage write is still active.
        flow.on_script_tick(1_000, || Some(2), || panic!("asked twice"), || true);
        // Past 600ms minimum, still held while `save_in_progress == true`.
        assert_eq!(flow.on_frame(1_700, false), FrameAction::None);
        assert_eq!(flow.on_frame(3_000, false), FrameAction::None);
        // As soon as `save_in_progress` clears, the next frame quits immediately.
        flow.on_script_tick(3_100, || Some(2), || panic!("asked twice"), || false);
        assert_eq!(flow.on_frame(3_110, false), FrameAction::Quit);

        // If `save_in_progress` never clears on a stuck drive, cap at 5000ms.
        let mut slow = resumed(0);
        slow.on_script_tick(400, || Some(1), || SaveAttempt::Accepted, || true);
        slow.on_script_tick(1_000, || Some(2), || panic!("asked twice"), || true);
        assert_eq!(slow.on_frame(5_999, false), FrameAction::None);
        assert_eq!(slow.on_frame(6_000, false), FrameAction::Quit);
    }

    #[test]
    fn a_busy_in_progress_save_is_retried_for_8s_then_aborts_cleanly() {
        let mut flow = resumed(0);
        let mut asked = 0;
        for now in (500..8_400).step_by(100) {
            flow.on_script_tick(
                now,
                || Some(1),
                || {
                    asked += 1;
                    SaveAttempt::BusyInProgress
                },
                || true,
            );
            assert_eq!(flow.on_frame(now, false), FrameAction::None);
        }
        assert_eq!(asked, 8);
        assert_eq!(flow.on_frame(8_500, false), FrameAction::Abort);
        assert!(!flow.is_busy());
    }

    #[test]
    fn a_refused_save_retries_once_at_400ms_then_fast_fails() {
        let mut flow = resumed(0);
        let mut asked = 0;
        // First attempt at 350ms is refused; schedules 1 retry at +400ms (750ms).
        flow.on_script_tick(
            350,
            || Some(1),
            || {
                asked += 1;
                SaveAttempt::Refused
            },
            || false,
        );
        assert_eq!(asked, 1);
        assert!(flow.is_busy());
        assert_eq!(flow.on_frame(700, false), FrameAction::None);
        // Before 400ms retry delay passes, does not re-request.
        flow.on_script_tick(
            700,
            || Some(1),
            || {
                asked += 1;
                SaveAttempt::Refused
            },
            || false,
        );
        assert_eq!(asked, 1);
        // At 750ms (+400ms), 2nd refusal aborts immediately (~750ms total).
        flow.on_script_tick(
            750,
            || Some(1),
            || {
                asked += 1;
                SaveAttempt::Refused
            },
            || false,
        );
        assert_eq!(asked, 2);
        assert!(!flow.is_busy());
        assert_eq!(flow.on_frame(760, false), FrameAction::Abort);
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
            || false,
        );
        assert_eq!(asked, 1);
        assert!(!flow.is_busy());
        assert_eq!(flow.on_frame(510, false), FrameAction::Abort);
    }

    #[test]
    fn an_accepted_save_that_is_never_written_aborts() {
        let mut flow = resumed(0);
        flow.on_script_tick(500, || Some(3), || SaveAttempt::Accepted, || false);
        for now in (600..15_500).step_by(100) {
            flow.on_script_tick(now, || Some(3), || SaveAttempt::Accepted, || false);
            assert_eq!(flow.on_frame(now, false), FrameAction::None);
        }
        assert_eq!(flow.on_frame(15_500, false), FrameAction::Abort);
        assert!(!flow.is_busy());
    }

    #[test]
    fn a_host_that_cannot_confirm_a_save_is_not_trusted() {
        let mut flow = resumed(0);
        flow.on_script_tick(500, || None, || panic!("must not ask"), || false);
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
