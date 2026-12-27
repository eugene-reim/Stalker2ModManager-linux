//! Waiting for a launched game without blocking the UI thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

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
    fn only_one_run_can_be_acquired() {
        let gate = AtomicBool::new(false);
        assert!(try_begin_run(&gate));
        assert!(!try_begin_run(&gate));
        end_run(&gate);
        assert!(try_begin_run(&gate));
        end_run(&gate);
    }
}
