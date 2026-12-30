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

type FinalCheck = Box<dyn FnMut() -> anyhow::Result<()> + Send>;

tokio::task_local! {
    static FINAL_CHECK: std::cell::RefCell<FinalCheck>;
}

/// Keep a nonblocking cancellation probe available during synchronous
/// publication, when the outer async caller cannot poll its stop branch.
/// The probe runs while waiting for a renderer and once under the
/// project locks before publication. It must tolerate repeated polls and
/// never wait for I/O, call back into the project or report progress.
pub async fn with_publication_check<F: Future>(
    check: impl FnMut() -> anyhow::Result<()> + Send + 'static,
    job: F,
) -> F::Output {
    FINAL_CHECK
        .scope(std::cell::RefCell::new(Box::new(check)), job)
        .await
}

pub(super) fn check_publication() -> anyhow::Result<()> {
    FINAL_CHECK
        .try_with(|check| check.borrow_mut()())
        .unwrap_or(Ok(()))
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
