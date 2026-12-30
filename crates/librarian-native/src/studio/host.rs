//! Optional owner-liveness check for a dedicated, single-job CLI process.
//! Library callers and interactive sessions do not install a guard.
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};

tokio::task_local! {
    static STOP: Arc<AtomicBool>;
}

/// Attach an interrupt to this synchronous job, including helper waits
/// and the last check before rename. Restore the previous scope when the
/// blocking thread returns to the pool, even if the operation unwinds.
pub fn with_interrupt<T>(
    stop: Arc<AtomicBool>,
    run: impl FnOnce() -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    STOP.sync_scope(stop, || {
        check()?;
        run()
    })
}

static STOPPED: OnceLock<fn() -> bool> = OnceLock::new();

/// Install once, before starting any work. The probe must never block or read data.
pub fn watch(stopped: fn() -> bool) -> anyhow::Result<()> {
    anyhow::ensure!(STOPPED.set(stopped).is_ok(), "Already watching a host");
    check()
}

pub fn watching() -> bool {
    STOPPED.get().is_some()
}

pub fn disconnected() -> bool {
    STOPPED.get().is_some_and(|f| f())
}

pub fn check() -> anyhow::Result<()> {
    anyhow::ensure!(
        !STOP
            .try_with(|stop| stop.load(Ordering::Acquire))
            .unwrap_or(false),
        super::JobIssue::Cancelled("Stopped before completion.")
    );
    anyhow::ensure!(
        !disconnected(),
        super::JobIssue::Cancelled("Stopped. The Studio host closed its control pipe.")
    );
    Ok(())
}
