//! Panic containment for the media and network threads.
//!
//! A panic on one worker must end that worker and be reported, never take the
//! caller down. The CLI and the future desktop host both read the last
//! description from here.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

const MAX_DETAIL: usize = 400;

static CONTAINED: AtomicU64 = AtomicU64::new(0);

fn last() -> &'static Mutex<String> {
    static LAST: OnceLock<Mutex<String>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new(String::new()))
}

fn payload_message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|message| (*message).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-text panic payload".to_owned())
}

pub fn record(worker: &str, detail: &str) {
    CONTAINED.fetch_add(1, Ordering::AcqRel);
    *last()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = format!("{worker}: {detail}");
    eprintln!("remotif-screen: contained panic in {worker}: {detail}");
}

/// Panics contained so far, and the latest as "<worker>: <description>".
pub fn report() -> (u64, String) {
    (
        CONTAINED.load(Ordering::Acquire),
        last()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone(),
    )
}

pub fn run<R>(worker: &str, body: impl FnOnce() -> R) -> Result<R, String> {
    catch_unwind(AssertUnwindSafe(body)).map_err(|payload| {
        let detail: String = payload_message(payload.as_ref())
            .chars()
            .take(MAX_DETAIL)
            .collect();
        record(worker, &detail);
        detail
    })
}

/// A thread body with its panic contained and the result returned to its owner.
pub fn worker<T: Send + 'static>(
    name: &'static str,
    body: impl FnOnce() -> T + Send + 'static,
) -> impl FnOnce() -> Result<T, String> + Send + 'static {
    move || run(name, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_contained_counted_and_described() {
        let before = report().0;
        let outcome = run("unit-worker", || -> u32 { panic!("boom {}", 7) });
        let detail = outcome.expect_err("the panic is returned");
        assert!(detail.contains("boom 7"), "{detail}");
        assert!(report().0 > before);
    }

    #[test]
    fn a_clean_body_returns_its_value() {
        assert_eq!(run("unit-clean", || 7), Ok(7));
    }
}
