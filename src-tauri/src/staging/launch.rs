//! Waiting for a launched game without blocking the UI thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Result of watching a launched game.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitOutcome {
    /// The game appeared and then exited.
    Exited,
    /// The game never appeared within the startup grace period.
    NeverAppeared,
    /// The game was still running when the maximum wait elapsed.
    TimedOut,
    /// A stop was requested while the waiting thread was still polling.
    Cancelled,
}

#[cfg(test)]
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

#[cfg(test)]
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
#[cfg(test)]
pub fn run_until_exit(
    is_running: impl Fn() -> bool,
    timing: &WaitTiming,
    now: impl FnMut() -> Duration,
    sleep: impl FnMut(Duration),
) -> WaitOutcome {
    run_until_exit_with(is_running, || false, timing, now, sleep)
}

/// Like [`run_until_exit`], with a cancellation predicate used by Stop.
#[cfg(test)]
pub fn run_until_exit_with(
    is_running: impl Fn() -> bool,
    should_stop: impl Fn() -> bool,
    timing: &WaitTiming,
    mut now: impl FnMut() -> Duration,
    mut sleep: impl FnMut(Duration),
) -> WaitOutcome {
    let start = now();
    let mut appeared = false;
    loop {
        if should_stop() {
            return WaitOutcome::Cancelled;
        }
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

/// Give the game and its process group time to exit after the launcher exits.
/// The caller still checks that cleanup is safe once this bounded wait ends.
pub fn wait_for_shutdown(
    is_running: impl Fn() -> bool,
    mut now: impl FnMut() -> Duration,
    mut sleep: impl FnMut(Duration),
) {
    let start = now();
    let timeout = Duration::from_secs(10);
    let poll = Duration::from_millis(100);
    while is_running() {
        let remaining = timeout.saturating_sub(now().saturating_sub(start));
        if remaining.is_zero() {
            break;
        }
        sleep(poll.min(remaining));
    }
}

/// Single-flight gate for one S2MM-owned game/tool process per instance.
pub fn try_begin_run(gate: &AtomicBool) -> bool {
    gate.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_ok()
}

pub fn end_run(gate: &AtomicBool) {
    gate.store(false, Ordering::SeqCst);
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
    fn launcher_exit_waits_for_remaining_game_processes() {
        let clock = Cell::new(Duration::ZERO);
        wait_for_shutdown(
            || clock.get() < Duration::from_millis(250),
            || clock.get(),
            |step| clock.set(clock.get() + step),
        );
        assert_eq!(clock.get(), Duration::from_millis(300));
    }

    #[test]
    fn launcher_exit_does_not_wait_forever_for_a_remaining_process() {
        let clock = Cell::new(Duration::ZERO);
        wait_for_shutdown(|| true, || clock.get(), |step| clock.set(clock.get() + step));
        assert_eq!(clock.get(), Duration::from_secs(10));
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

    #[test]
    fn cancellation_wakes_the_waiter() {
        let clock = Cell::new(Duration::ZERO);
        let stopped = Cell::new(false);
        let outcome = run_until_exit_with(
            || true,
            || stopped.get(),
            &timing(1_000, 10_000, 60_000, 1_000),
            || clock.get(),
            |step| {
                clock.set(clock.get() + step);
                stopped.set(true);
            },
        );
        assert_eq!(outcome, WaitOutcome::Cancelled);
    }

    #[test]
    fn only_one_run_can_be_acquired() {
        let gate = AtomicBool::new(false);
        assert!(try_begin_run(&gate));
        assert!(!try_begin_run(&gate));
        end_run(&gate);
        assert!(try_begin_run(&gate));
        end_run(&gate);
    }
}
