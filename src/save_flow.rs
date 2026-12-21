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

/// Lets the panel release the pause page before the Pause Menu is asked to close.
const RESUME_DELAY_MS: u64 = 350;
const RESUME_RETRY_MS: u64 = 2_000;
const RESUME_MAX_PRESSES: u32 = 2;
/// Long enough for the player to close the Pause Menu by hand when the key had no effect.
const RESUME_TIMEOUT_MS: u64 = 20_000;
/// The title refuses an autosave during a mission, among others.
const REQUEST_RETRY_MS: u64 = 1_000;
const REQUEST_TIMEOUT_MS: u64 = 8_000;
const WRITE_TIMEOUT_MS: u64 = 15_000;
/// The save is counted when it is submitted; this leaves the asynchronous write time to end.
const SETTLE_MS: u64 = 1_500;
const FAILURE_NOTICE_MS: u64 = 8_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    Resuming { since: u64, presses: u32 },
    Requesting { since: u64, last_try: Option<u64> },
    Writing { since: u64, baseline: u64 },
    Settling { since: u64 },
    Quitting,
    Failed { since: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameAction {
    None,
    /// Press the key that closes the Pause Menu.
    LeavePause,
    /// The save is on disk: close the game.
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    None,
    Saving,
    /// The Pause Menu is still open after the key press: ask the player to close it.
    ClosePauseMenu,
    Failed,
}

#[derive(Debug)]
pub struct SaveFlow {
    phase: Phase,
    /// After a failed save the next panel quits without saving, so quitting stays possible.
    plain_next: bool,
}

impl SaveFlow {
    pub const fn new() -> Self {
        Self {
            phase: Phase::Idle,
            plain_next: false,
        }
    }

    pub fn start(&mut self, now: u64) {
        self.phase = Phase::Resuming {
            since: now,
            presses: 0,
        };
    }

    /// A save is on its way (or done): the Pause Menu entry must not act meanwhile.
    pub fn is_busy(&self) -> bool {
        !matches!(self.phase, Phase::Idle | Phase::Failed { .. })
    }

    /// Whether the panel being opened now saves first. Uses up the pass a failure gave.
    pub fn take_mode(&mut self, enabled: bool) -> bool {
        let plain = std::mem::replace(&mut self.plain_next, false);
        if matches!(self.phase, Phase::Failed { .. }) {
            self.phase = Phase::Idle;
        }
        enabled && !plain
    }

    fn fail(&mut self, now: u64) {
        self.phase = Phase::Failed { since: now };
        self.plain_next = true;
    }

    /// Runs every drawn frame, paused or not.
    pub fn on_frame(&mut self, now: u64, paused: bool) -> FrameAction {
        match self.phase {
            Phase::Idle | Phase::Quitting => {}
            Phase::Resuming { since, presses } => {
                let waited = now.saturating_sub(since);
                let due = RESUME_DELAY_MS + u64::from(presses) * RESUME_RETRY_MS;
                if waited >= RESUME_TIMEOUT_MS {
                    self.fail(now);
                } else if paused && presses < RESUME_MAX_PRESSES && waited >= due {
                    self.phase = Phase::Resuming {
                        since,
                        presses: presses + 1,
                    };
                    return FrameAction::LeavePause;
                }
            }
            // Also ends these when the player pauses again and the script side stops.
            Phase::Requesting { since, .. } => {
                if now.saturating_sub(since) >= REQUEST_TIMEOUT_MS {
                    self.fail(now);
                }
            }
            Phase::Writing { since, .. } => {
                if now.saturating_sub(since) >= WRITE_TIMEOUT_MS {
                    self.fail(now);
                }
            }
            Phase::Settling { since } => {
                if now.saturating_sub(since) >= SETTLE_MS {
                    self.phase = Phase::Quitting;
                    return FrameAction::Quit;
                }
            }
            Phase::Failed { since } => {
                if now.saturating_sub(since) >= FAILURE_NOTICE_MS {
                    self.phase = Phase::Idle;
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
        mut request: impl FnMut() -> bool,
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
                    self.fail(now);
                    return;
                };
                self.phase = if request() {
                    Phase::Writing {
                        since: now,
                        baseline,
                    }
                } else {
                    Phase::Requesting {
                        since,
                        last_try: Some(now),
                    }
                };
            }
            Phase::Writing { baseline, .. }
                if write_count().is_some_and(|count| count > baseline) =>
            {
                self.phase = Phase::Settling { since: now };
            }
            _ => {}
        }
    }

    pub fn notice(&self) -> Notice {
        match self.phase {
            Phase::Idle | Phase::Quitting => Notice::None,
            Phase::Resuming { presses, .. } if presses >= RESUME_MAX_PRESSES => {
                Notice::ClosePauseMenu
            }
            Phase::Failed { .. } => Notice::Failed,
            _ => Notice::Saving,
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
        assert_eq!(flow.on_frame(400, true), FrameAction::LeavePause);
        assert_eq!(flow.on_frame(410, true), FrameAction::None);
        flow.on_script_tick(600, || Some(7), || true);
        flow.on_script_tick(700, || Some(7), || panic!("asked twice"));
        assert_eq!(flow.on_frame(5_000, false), FrameAction::None);
        flow.on_script_tick(5_100, || Some(8), || panic!("asked twice"));
        assert_eq!(flow.on_frame(5_200, false), FrameAction::None);
        assert_eq!(flow.on_frame(6_700, false), FrameAction::Quit);
        assert_eq!(flow.on_frame(6_800, false), FrameAction::None);
        assert!(flow.is_busy());
    }

    #[test]
    fn a_refused_save_is_retried_then_keeps_the_game_open() {
        let mut flow = resumed(0);
        let mut asked = 0;
        for now in (500..8_400).step_by(100) {
            flow.on_script_tick(
                now,
                || Some(1),
                || {
                    asked += 1;
                    false
                },
            );
            assert_eq!(flow.on_frame(now, false), FrameAction::None);
        }
        assert_eq!(asked, 8);
        assert_eq!(flow.on_frame(8_500, false), FrameAction::None);
        assert_eq!(flow.notice(), Notice::Failed);
        assert!(!flow.is_busy());
        // The next panel quits without saving, the one after saves again.
        assert!(!flow.take_mode(true));
        assert!(flow.take_mode(true));
    }

    #[test]
    fn an_accepted_save_that_is_never_written_does_not_quit() {
        let mut flow = resumed(0);
        flow.on_script_tick(500, || Some(3), || true);
        for now in (600..15_500).step_by(100) {
            flow.on_script_tick(now, || Some(3), || true);
            assert_eq!(flow.on_frame(now, false), FrameAction::None);
        }
        assert_eq!(flow.on_frame(15_500, false), FrameAction::None);
        assert_eq!(flow.notice(), Notice::Failed);
        assert_eq!(flow.on_frame(23_500, false), FrameAction::None);
        assert_eq!(flow.notice(), Notice::None);
    }

    #[test]
    fn a_host_that_cannot_confirm_a_save_is_not_trusted() {
        let mut flow = resumed(0);
        flow.on_script_tick(500, || None, || panic!("must not ask"));
        assert_eq!(flow.notice(), Notice::Failed);
    }

    #[test]
    fn a_pause_menu_that_stays_open_asks_the_player_then_gives_up() {
        let mut flow = resumed(0);
        let presses = (0..20_000)
            .step_by(50)
            .filter(|now| flow.on_frame(*now, true) == FrameAction::LeavePause)
            .count();
        assert_eq!(presses, 2);
        assert_eq!(flow.notice(), Notice::ClosePauseMenu);
        flow.on_frame(20_000, true);
        assert_eq!(flow.notice(), Notice::Failed);
    }

    #[test]
    fn no_key_is_pressed_once_the_game_runs_again() {
        let mut flow = resumed(0);
        for now in (0..19_000).step_by(100) {
            assert_eq!(flow.on_frame(now, false), FrameAction::None);
        }
    }

    #[test]
    fn disabled_option_never_saves() {
        assert!(!SaveFlow::new().take_mode(false));
    }
}
