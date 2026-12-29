use anyhow::Result;
use ort::{
    environment::Environment,
    session::{RunOptions, Session, builder::SessionBuilder},
};
use std::{
    path::Path,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

static SHARED: Mutex<Option<Environment>> = Mutex::new(None);
static THREADS: AtomicUsize = AtomicUsize::new(0);
static HANDS: AtomicUsize = AtomicUsize::new(1);
static BUSY: AtomicUsize = AtomicUsize::new(0);
static LEAN: AtomicBool = AtomicBool::new(false);
static ROOM: OnceLock<fn() -> Option<u64>> = OnceLock::new();

/// What one more page reader takes with its models.
const READER: u64 = 1 << 30;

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
    if lean() {
        return 1;
    }
    HANDS.load(Ordering::Relaxed)
}

/// Work with one page reader and as little memory as possible.
pub fn slim(on: bool) {
    LEAN.store(on, Ordering::Relaxed);
}

pub fn lean() -> bool {
    LEAN.load(Ordering::Relaxed)
}

/// How to learn the free memory of the machine.
pub fn measure_room(room: fn() -> Option<u64>) {
    let _ = ROOM.set(room);
}

fn room() -> Option<u64> {
    ROOM.get().and_then(|room| room())
}

/// Whether one more page reader fits. Other programs may have taken the memory
/// that was free when the work was planned.
pub fn roomy() -> bool {
    fits(None, room(), 0)
}

/// Whether one more page reader fits beside the `hired` new ones. A reader
/// loads a model when a page first needs it, so the free memory of the moment
/// does not show what the readers hired before will still take.
fn fits(before: Option<u64>, now: Option<u64>, hired: usize) -> bool {
    let enough = |free: u64, readers: usize| free > READER * readers as u64 + READER / 4;
    now.is_none_or(|free| enough(free, 1)) && before.is_none_or(|free| enough(free, hired + 1))
}

/// The memory that was free before the page readers of a document were hired.
pub struct Room(Option<u64>);

impl Room {
    pub fn measure() -> Self {
        Self(room())
    }

    pub fn fits(&self, hired: usize) -> bool {
        fits(self.0, room(), hired)
    }
}

/// Options for one run of a model. It gives its working memory back at the
/// end, because a page reader holds several models and runs one at a time.
pub fn run_options() -> Result<RunOptions> {
    let mut options = RunOptions::new()?;
    options.set("memory.enable_memory_arena_shrinkage", "cpu:0")?;
    Ok(options)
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

/// How every model is opened. Its threads sleep while they wait for work. By
/// default the runtime lets them keep a processor busy, which costs more than
/// the work itself and slows down everything that runs beside it.
pub fn session(environment: &Environment, threads: usize) -> Result<SessionBuilder> {
    Session::builder(environment)?
        .with_intra_threads(threads)
        .map_err(|e| anyhow::anyhow!(e.to_string()))?
        .with_intra_op_spinning(false)
        .map_err(|e| anyhow::anyhow!(e.to_string()))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readers_that_have_not_loaded_their_models_are_counted() {
        let most = |before: u64, now: u64| {
            let more = |hired: &usize| fits(Some(before), Some(now), *hired);
            (0..4).take_while(more).count()
        };
        // Nothing seems to be taken yet, but only two readers fit.
        assert_eq!(most(3 * READER, 3 * READER), 2);
        assert_eq!(most(6 * READER, 6 * READER), 4);
        // Another program has taken the memory since.
        assert_eq!(most(6 * READER, READER), 0);
        assert!(fits(None, None, 3));
    }
}
