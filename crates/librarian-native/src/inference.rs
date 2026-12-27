use anyhow::Result;
use ort::environment::Environment;
use std::{
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

static SHARED: Mutex<Option<Environment>> = Mutex::new(None);
static THREADS: AtomicUsize = AtomicUsize::new(0);
static HANDS: AtomicUsize = AtomicUsize::new(1);
static BUSY: AtomicUsize = AtomicUsize::new(0);

pub struct Busy;

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.fetch_sub(1, Ordering::Relaxed);
    }
}

pub fn busy() -> Busy {
    BUSY.fetch_add(1, Ordering::Relaxed);
    Busy
}

pub fn share() -> usize {
    (threads() / BUSY.load(Ordering::Relaxed).max(1)).max(1)
}

pub fn limit_threads(count: usize) {
    THREADS.store(count, Ordering::Relaxed);
}

pub fn limit_hands(count: usize) {
    HANDS.store(count.max(1), Ordering::Relaxed);
}

pub fn hands() -> usize {
    HANDS.load(Ordering::Relaxed)
}

pub fn threads() -> usize {
    match THREADS.load(Ordering::Relaxed) {
        0 => std::thread::available_parallelism().map_or(2, usize::from),
        count => count,
    }
}

pub fn environment(engines: &Path) -> Result<Environment> {
    let runtime = crate::assets::locate(engines, "onnxruntime", crate::assets::runtime_name())?;
    let mut shared = SHARED.lock().unwrap_or_else(|held| held.into_inner());
    if let Some(environment) = shared.as_ref() {
        return Ok(environment.clone());
    }
    let environment = ort::init_from(runtime)?.with_telemetry(false).build()?;
    *shared = Some(environment.clone());
    Ok(environment)
}

/// Release the last shared ONNX environment after the process has joined its
/// readers. On macOS, retaining it into C++ static destruction can abort even
/// after a successful job. The runtime allows only one initialization per
/// process, so call this only at final shutdown.
pub fn shutdown() {
    let environment = SHARED
        .lock()
        .unwrap_or_else(|held| held.into_inner())
        .take();
    drop(environment);
}
