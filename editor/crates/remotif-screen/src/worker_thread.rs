//! Bounded joins for long-lived media and network workers.

use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Wait for a worker up to `timeout`; a finished worker is always joined.
pub fn join_before(thread: JoinHandle<()>, timeout: Duration) -> bool {
    join_or_return(thread, timeout).is_ok()
}

/// Wait for a worker up to `timeout` and hand it back when it is still live.
pub fn join_or_return(thread: JoinHandle<()>, timeout: Duration) -> Result<(), JoinHandle<()>> {
    let deadline = Instant::now() + timeout;
    while !thread.is_finished() {
        if Instant::now() >= deadline {
            return Err(thread);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = thread.join();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finished_worker_is_joined() {
        let thread = std::thread::spawn(|| {});
        assert!(join_before(thread, Duration::from_secs(1)));
    }

    fn held_worker() -> (JoinHandle<()>, std::sync::mpsc::Sender<()>) {
        let (release, held) = std::sync::mpsc::channel::<()>();
        let thread = std::thread::spawn(move || {
            let _ = held.recv();
        });
        (thread, release)
    }

    #[test]
    fn a_stuck_worker_is_detached_at_the_deadline() {
        let (thread, release) = held_worker();
        assert!(!join_before(thread, Duration::from_millis(1)));
        drop(release);
    }

    #[test]
    fn a_live_worker_can_be_returned_at_the_deadline() {
        let (thread, release) = held_worker();
        let thread = join_or_return(thread, Duration::from_millis(1))
            .expect_err("worker should remain live");
        drop(release);
        assert!(thread.join().is_ok());
    }
}
