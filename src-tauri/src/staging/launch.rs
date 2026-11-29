//! Waiting for a launched game without blocking the UI thread.

use std::time::Duration;

/// Result of watching a launched game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitOutcome {
    /// The game appeared and then exited.
    Exited,
    /// The game never appeared within the startup grace period.
    NeverAppeared,
    /// The game was still running when the maximum wait elapsed.
    TimedOut,
}

#[derive(Clone, Debug)]
pub struct WaitTiming {
    /// Poll interval while waiting.
    pub poll: Duration,
    /// Time allowed for Steam/Lutris/Wine to start the game.
    pub grace: Duration,
    /// Maximum time to wait for the game process to exit.
    pub timeout: Duration,
    /// Extra pause after the process disappears so Wine/Proton can flush files.
    pub settle: Duration,
}

impl Default for WaitTiming {
    fn default() -> Self {
        WaitTiming {
            poll: Duration::from_secs(1),
            grace: Duration::from_secs(120),
            timeout: Duration::from_secs(12 * 60 * 60),
            settle: Duration::from_secs(3),
        }
    }
}

/// Polls `is_running` until the game exits or a limit is reached.
///
/// `now` returns time since an arbitrary fixed origin; `sleep` is injected so the
/// grace/timeout logic can be tested without real waits.
pub fn run_until_exit(
    is_running: impl Fn() -> bool,
    timing: &WaitTiming,
    mut now: impl FnMut() -> Duration,
    mut sleep: impl FnMut(Duration),
) -> WaitOutcome {
    let start = now();
    let mut appeared = false;
    loop {
        let elapsed = now().saturating_sub(start);
        if is_running() {
            appeared = true;
            if elapsed >= timing.timeout {
                return WaitOutcome::TimedOut;
            }
        } else if appeared {
            if !timing.settle.is_zero() {
                sleep(timing.settle);
            }
            return WaitOutcome::Exited;
        } else if elapsed >= timing.grace {
            return WaitOutcome::NeverAppeared;
        }
        if !timing.poll.is_zero() {
            sleep(timing.poll);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn timing(poll_ms: u64, grace_ms: u64, timeout_ms: u64, settle_ms: u64) -> WaitTiming {
        WaitTiming {
            poll: Duration::from_millis(poll_ms),
            grace: Duration::from_millis(grace_ms),
            timeout: Duration::from_millis(timeout_ms),
            settle: Duration::from_millis(settle_ms),
        }
    }

    #[test]
    fn waits_for_appearance_then_exit() {
        let clock = Cell::new(Duration::ZERO);
        let calls = Cell::new(0u32);
        let outcome = run_until_exit(
            || {
                let call = calls.get();
                calls.set(call + 1);
                // false, false, true, true, false
                call >= 2 && call < 4
            },
            &timing(1_000, 10_000, 60_000, 2_000),
            || clock.get(),
            |step| clock.set(clock.get() + step),
        );
        assert_eq!(outcome, WaitOutcome::Exited);
        assert_eq!(clock.get(), Duration::from_secs(6));
    }

    #[test]
    fn reports_game_that_never_appears() {
        let clock = Cell::new(Duration::ZERO);
        let outcome = run_until_exit(
            || false,
            &timing(2_000, 5_000, 60_000, 1_000),
            || clock.get(),
            |step| clock.set(clock.get() + step),
        );
        assert_eq!(outcome, WaitOutcome::NeverAppeared);
        assert_eq!(clock.get(), Duration::from_secs(6));
    }

    #[test]
    fn reports_timeout_while_game_is_still_running() {
        let clock = Cell::new(Duration::ZERO);
        let outcome = run_until_exit(
            || true,
            &timing(2_000, 5_000, 5_000, 1_000),
            || clock.get(),
            |step| clock.set(clock.get() + step),
        );
        assert_eq!(outcome, WaitOutcome::TimedOut);
        assert_eq!(clock.get(), Duration::from_secs(6));
    }

    #[test]
    fn an_already_running_game_is_not_reported_as_never_appeared() {
        let clock = Cell::new(Duration::ZERO);
        let calls = Cell::new(0u32);
        let outcome = run_until_exit(
            || {
                let call = calls.get();
                calls.set(call + 1);
                call < 2
            },
            &timing(1_000, 1_000, 60_000, 0),
            || clock.get(),
            |step| clock.set(clock.get() + step),
        );
        assert_eq!(outcome, WaitOutcome::Exited);
        assert_eq!(clock.get(), Duration::from_secs(2));
    }
}
