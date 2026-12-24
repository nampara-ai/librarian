//! Optional owner-liveness check for a dedicated, single-job CLI process.
//! Library callers and interactive sessions do not install a guard.
use std::sync::OnceLock;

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
        !disconnected(),
        super::JobIssue::Cancelled("Stopped. The Studio host closed its control pipe.")
    );
    Ok(())
}
