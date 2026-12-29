use super::{Outcome, Parsed, Request, ledger::Ledger, memory, plan::Item, worker};
use anyhow::{Context, Result, bail};
use librarian_native::{
    parse,
    parse_outputs::{Artifact, Outputs, Staged},
};
use std::{
    collections::{HashMap, VecDeque},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use worker::{Job, Known, Order, Reply, Settings, Side, Spread};

const GIB: u64 = 1 << 30;
const DRAWING: u64 = 30;
const BATCH_ITEMS: usize = 16;
const BATCH_BYTES: u64 = 64 << 20;
const BATCH_AGE: Duration = Duration::from_millis(200);
const PASSED: &[&str] = &[
    "PATH",
    "HOME",
    "TMPDIR",
    "TMP",
    "TEMP",
    "LANG",
    "LC_ALL",
    "TESSDATA_PREFIX",
    "LD_LIBRARY_PATH",
    "DYLD_LIBRARY_PATH",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "USERPROFILE",
    "LOCALAPPDATA",
    "APPDATA",
    "PROGRAMDATA",
];

enum Event {
    Reply(usize, Reply),
    Gone(usize),
}

struct Held {
    item: usize,
    since: Instant,
    markdown: PathBuf,
    layout: Option<PathBuf>,
    images: Option<PathBuf>,
    attachments: Option<PathBuf>,
}

// Keep the first reason through process exit. A later sample may be empty
// and buffered replies can arrive after the watchdog has stopped the child.
enum Fault {
    Memory(u64),
    Stalled(u64),
    Reader(String),
}

struct Worker {
    id: usize,
    child: Child,
    input: ChildStdin,
    held: Option<Held>,
    heard: Instant,
    drawing: bool,
    limit: u64,
    isolated: bool,
    fault: Option<Fault>,
    queued: Arc<AtomicUsize>,
    size: u64,
    missed_sample: bool,
}

impl Drop for Worker {
    fn drop(&mut self) {
        end(&mut self.child);
        let _ = self.child.wait();
    }
}

fn end(child: &mut Child) {
    #[cfg(unix)]
    if let Some(group) = i32::try_from(child.id())
        .ok()
        .and_then(rustix::process::Pid::from_raw)
    {
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    }
    let _ = child.kill();
}

#[derive(Clone, Default)]
struct Trouble {
    losses: Vec<String>,
    retry_limit: Option<worker::RetryLimit>,
    lost_drawing: bool,
    reduced: bool,
    alone: bool,
    retried: bool,
}

struct Finished {
    item: usize,
    record: Parsed,
    staged: Option<Staged>,
    since: Instant,
}

#[derive(Default)]
struct Pending {
    batch: Vec<Finished>,
    bytes: u64,
    deadline: Option<Instant>,
}

impl Pending {
    fn wait(&self) -> Duration {
        match self.deadline {
            Some(deadline) => deadline.saturating_duration_since(Instant::now()),
            None => Duration::from_millis(250),
        }
    }

    fn due(&self) -> bool {
        self.batch.len() >= BATCH_ITEMS || self.bytes >= BATCH_BYTES || self.wait().is_zero()
    }

    fn take(&mut self) -> Vec<Finished> {
        std::mem::take(self).batch
    }

    // Split before a pair that won't fit. An oversized or unmeasurable
    // pair is due immediately, on its own.
    fn push(&mut self, finished: Finished, arrived: Instant) -> Option<Vec<Finished>> {
        let Some(staged) = &finished.staged else {
            return Some(vec![finished]);
        };
        let bytes = [&staged.layout.path, &staged.markdown.path]
            .into_iter()
            .chain(staged.beside.iter().map(|artifact| &artifact.path))
            .fold(0_u64, |total, path| {
                total.saturating_add(path.symlink_metadata().map_or(u64::MAX, |m| m.len()))
            });
        let split = !self.batch.is_empty()
            && (self.due() || self.bytes.saturating_add(bytes) > BATCH_BYTES);
        let ready = split.then(|| self.take());
        // Measure from the first Done, independent of how long parsing took.
        self.deadline.get_or_insert(arrived + BATCH_AGE);
        self.bytes = self.bytes.saturating_add(bytes);
        self.batch.push(finished);
        ready
    }
}

pub struct Crew<'a> {
    request: &'a Request<'a>,
    items: &'a [Item],
    staging: PathBuf,
    settings: Settings,
    // On any exit, shut down workers before releasing staging, then
    // release the destination lock last. Fields drop in declaration order.
    workers: Vec<Worker>,
    outputs: Option<Outputs>,
    ledger: Ledger,
    send: mpsc::Sender<Event>,
    events: mpsc::Receiver<Event>,
    next: usize,
    trouble: HashMap<usize, Trouble>,
    room: u64,
    heard: bool,
    early: usize,
    shown: Instant,
    crowd: usize,
}

pub(super) fn need(request: &Request<'_>, items: &[Item]) -> u64 {
    let pdf = items.iter().any(|item| parse::drawn(&item.source));
    // An automatic run may load the page models as well for a scan.
    let models = request.structure.is_some() || request.automatic;
    match (pdf, request.ocr.is_some(), models) {
        (true, _, true) => 9 * GIB / 4,
        (true, true, false) => 5 * GIB / 4,
        _ => GIB / 2,
    }
}

const READERS: usize = 4;

/// Pages of one file that are read at the same time, however much memory is
/// free. Each further one takes about a gigabyte.
const PAGES: usize = 2;

fn cores() -> usize {
    std::thread::available_parallelism().map_or(2, usize::from)
}

pub fn workers(request: &Request<'_>, items: &[Item], room: u64) -> usize {
    let fits = (room / need(request, items)).max(1) as usize;
    // The shared vision server has one slot. Keep line reads from timing
    // out behind a different worker's long-running table transcription.
    let fits = if request.careful.tables && request.careful.lines {
        1
    } else if request.careful.tables {
        fits.min(READERS)
    } else {
        fits
    };
    request
        .jobs
        .unwrap_or_else(cores)
        .min(fits)
        .clamp(1, items.len().max(1))
}

fn spread(request: &Request<'_>, items: &[Item], room: u64, crowd: usize) -> Spread {
    let threads = (cores() / crowd).max(1);
    let spare = request
        .ceiling(room / crowd as u64)
        .saturating_sub(need(request, items));
    let most = request.jobs.map_or(PAGES, |jobs| jobs.max(PAGES));
    Spread {
        threads,
        hands: threads.min(1 + (spare / GIB) as usize).min(most),
    }
}

impl<'a> Crew<'a> {
    pub fn new(
        request: &'a Request<'a>,
        items: &'a [Item],
        ledger: Ledger,
        outputs: Option<Outputs>,
        staging: PathBuf,
        crowd: usize,
        room: u64,
    ) -> Self {
        let (send, events) = mpsc::channel();
        Self {
            request,
            items,
            ledger,
            outputs,
            staging,
            settings: Settings {
                root: request.root.into(),
                pdfium: request.pdfium.map(Into::into),
                options: request.options,
                words: request.words,
                ocr: request.ocr.map(str::to_owned),
                selective: request.selective || request.automatic,
                automatic: request.automatic,
                multilingual: request.multilingual,
                vision: None,
                structure: request.structure,
                careful: request.careful,
                redlines: request.redlines,
                spread: spread(request, items, room, crowd),
            },
            workers: Vec::new(),
            send,
            events,
            next: 0,
            trouble: HashMap::new(),
            room,
            heard: false,
            early: 0,
            shown: Instant::now(),
            crowd,
        }
    }

    pub fn consulting(mut self, vision: Option<String>) -> Self {
        self.settings.vision = vision;
        self
    }

    // A replacement must get the same allowance as the reader it replaces,
    // including any slots it gained as the last ordinary jobs finished.
    fn reader_limit(&self) -> u64 {
        self.request
            .ceiling((self.room / self.crowd as u64).max(2 * GIB))
    }

    fn widen(&mut self, queue: &mut Queue) {
        if !queue.last() {
            return;
        }
        self.workers.retain(|worker| worker.held.is_some());
        let crowd = self.workers.len();
        if crowd == 0 || crowd == self.crowd {
            return;
        }
        self.crowd = crowd;
        let limit = self.reader_limit();
        self.settings.spread = spread(self.request, self.items, self.room, crowd);
        let Ok(mut line) = serde_json::to_vec(&Order::Spread(self.settings.spread)) else {
            return;
        };
        line.push(b'\n');
        for worker in &mut self.workers {
            if worker.isolated || worker.fault.is_some() {
                continue;
            }
            worker.limit = limit;
            let _ = worker.input.write_all(&line);
        }
    }

    fn hire(&mut self, limit: u64, isolated: bool) -> Result<()> {
        let mut command = Command::new(std::env::current_exe()?);
        command
            .arg(worker::ARG)
            .env_clear()
            .envs(
                PASSED
                    .iter()
                    .filter_map(|name| Some((name, std::env::var_os(name)?))),
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn().context("Cannot start a parse worker")?;
        let input = child
            .stdin
            .take()
            .context("The parse worker has no input")?;
        let output = child
            .stdout
            .take()
            .context("The parse worker has no output")?;
        let id = self.next;
        self.next += 1;
        let send = self.send.clone();
        let queued = Arc::new(AtomicUsize::new(0));
        let waiting = Arc::clone(&queued);
        std::thread::Builder::new()
            .name("parse-replies".into())
            .spawn(move || {
                for line in BufReader::new(output).split(b'\n') {
                    let Ok(line) = line else { break };
                    let Ok(reply) = serde_json::from_slice(&line) else {
                        continue;
                    };
                    waiting.fetch_add(1, Ordering::Release);
                    if send.send(Event::Reply(id, reply)).is_err() {
                        return;
                    }
                }
                let _ = send.send(Event::Gone(id));
            })?;
        let mut worker = Worker {
            id,
            child,
            input,
            held: None,
            heard: Instant::now(),
            drawing: false,
            limit,
            isolated,
            queued,
            fault: None,
            size: 0,
            missed_sample: false,
        };
        if self.request.worker_memory.is_some()
            && !memory::held(&[worker.child.id()]).contains_key(&worker.child.id())
        {
            bail!(
                "Cannot sample reader memory. No file was assigned to this worker. Check system permissions for --worker-memory-mib."
            );
        }
        let mut line = if isolated {
            let mut settings = self.settings.clone();
            settings.spread = Spread {
                threads: 1,
                hands: 1,
            };
            serde_json::to_vec(&settings)?
        } else {
            serde_json::to_vec(&self.settings)?
        };
        line.push(b'\n');
        let _ = worker.input.write_all(&line);
        self.workers.push(worker);
        Ok(())
    }

    fn assign(&mut self, at: usize, item: usize) -> Result<()> {
        let source = &self.items[item];
        let trouble = self.trouble.get(&item);
        let attempt = trouble.map_or(1, |t| t.losses.len() + 1);
        let file = |ending: &str| self.staging.join(format!("{item}.{attempt}.{ending}"));
        let markdown = file("md");
        let layout = self.outputs.is_some().then(|| file("json"));
        let known = self
            .request
            .output
            .zip(self.ledger.settled(&source.source))
            .and_then(|(folder, record)| {
                let mut files = vec![
                    (
                        source.markdown(folder).as_path().into(),
                        record.markdown_blake3.clone()?,
                    ),
                    (
                        source.layout(folder).as_path().into(),
                        record.layout_blake3.clone()?,
                    ),
                ];
                for (folder, saved) in [
                    (source.images(folder), &record.images),
                    (source.attachments(folder), &record.attachments),
                ] {
                    files.extend(saved.iter().map(|(name, digest)| {
                        (folder.join(name).as_path().into(), digest.clone())
                    }));
                }
                Some(Known {
                    source: record.source_blake3.clone()?,
                    reader: record.reader.clone(),
                    files,
                })
            });
        let images =
            (self.request.options.linked && self.outputs.is_some()).then(|| file("images"));
        let attachments =
            (self.request.attachments && self.outputs.is_some()).then(|| file("attachments"));
        let side = |stem: &Option<PathBuf>, target: PathBuf| {
            stem.as_deref().map(|stem| Side {
                stem: stem.into(),
                link: target
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            })
        };
        let job = Job {
            source: source.source.as_path().into(),
            markdown: markdown.as_path().into(),
            layout: layout.as_deref().map(Into::into),
            images: side(&images, source.images(Path::new(""))),
            attachments: side(&attachments, source.attachments(Path::new(""))),
            known,
            reduced: trouble.is_some_and(|t| t.reduced),
            lean: trouble.is_some(),
            retry_limit: trouble.and_then(|t| t.retry_limit),
            // A normal reader retry still needs the visual search for
            // residual text. Skip it only when drawing itself was interrupted.
            look: trouble.is_none_or(|t| !t.lost_drawing && !t.reduced),
        };
        let mut line = serde_json::to_vec(&Order::Job(Box::new(job)))?;
        line.push(b'\n');
        let worker = &mut self.workers[at];
        worker.heard = Instant::now();
        worker.drawing = false;
        worker.missed_sample = false;
        worker.held = Some(Held {
            item,
            since: Instant::now(),
            markdown,
            layout,
            images,
            attachments,
        });
        let _ = worker.input.write_all(&line);
        Ok(())
    }

    fn watch(&mut self) -> Result<()> {
        let ids: Vec<u32> = self.workers.iter().map(|w| w.child.id()).collect();
        let sizes = memory::held(&ids);
        let patience = Duration::from_secs(self.request.patience);
        let drawing = Duration::from_secs(DRAWING);
        for worker in &mut self.workers {
            if worker.fault.is_some() || worker.held.is_none() {
                continue;
            }
            let sample = sizes.get(&worker.child.id());
            // One sample can race an exit notification. Never keep an
            // explicitly limited job running blind after repeated failures.
            if self.request.worker_memory.is_some() && sample.is_none() && worker.missed_sample {
                bail!(
                    "Cannot continue sampling reader memory for --worker-memory-mib. Stopping the active readers."
                );
            }
            worker.missed_sample = sample.is_none();
            worker.size = sample.copied().unwrap_or(0);
            if worker.size > worker.limit {
                worker.fault = Some(Fault::Memory(worker.limit));
            } else if worker.queued.load(Ordering::Acquire) != 0 {
                // The coordinator can be busy publishing another file or
                // waiting for stdout. Queued progress is reader activity.
                continue;
            } else if worker.drawing && worker.heard.elapsed() > patience.min(drawing) {
                worker.fault = Some(Fault::Reader(format!(
                    "a page took more than {} seconds to draw",
                    patience.min(drawing).as_secs()
                )));
            } else if worker.heard.elapsed() > patience {
                worker.fault = Some(Fault::Stalled(patience.as_secs()));
            }
            if worker.fault.is_some() {
                end(&mut worker.child);
            }
        }
        Ok(())
    }

    fn lost(&mut self, item: usize, fault: Fault) -> Result<bool, String> {
        let heavy = parse::drawn(&self.items[item].source)
            && (self.request.ocr.is_some()
                || self.request.structure.is_some()
                || self.request.options.linked);
        let memory = matches!(fault, Fault::Memory(_));
        let slow = matches!(fault, Fault::Stalled(_));
        let trouble = self.trouble.entry(item).or_default();
        let (fault, limit) = match fault {
            Fault::Memory(bytes) => {
                let limit = worker::RetryLimit::MemoryMib(bytes >> 20);
                (limit.to_string(), Some(limit))
            }
            Fault::Stalled(seconds) => {
                let limit = worker::RetryLimit::NoProgressSeconds(seconds);
                (limit.to_string(), Some(limit))
            }
            Fault::Reader(message) => (message, None),
        };
        trouble.retry_limit = limit;
        let repeated = trouble.losses.contains(&fault);
        trouble.losses.push(fault);
        if memory && !trouble.alone {
            trouble.alone = true;
            return Ok(true);
        }
        // A changing crash message cannot buy an unbounded number of retries.
        if !repeated && !slow && !memory && !trouble.reduced && !trouble.retried {
            trouble.retried = true;
            return Ok(trouble.alone);
        }
        if heavy && !trouble.reduced {
            trouble.reduced = true;
            trouble.alone = true;
            return Ok(true);
        }
        let mut reasons = trouble.losses.clone();
        reasons.dedup();
        Err(format!(
            "The reader was stopped {} time(s) on this file: {}",
            trouble.losses.len(),
            reasons.join("; ")
        ))
    }

    fn finish(&mut self, held: Held, mut record: Parsed) -> Finished {
        let item = &self.items[held.item];
        record.source.clone_from(&item.source);
        record.attempts = 1;
        if let Some(trouble) = self.trouble.get(&held.item) {
            record.attempts = trouble.losses.len() as u32 + 1;
            if record.degradation.is_some() {
                record.note = record.limitation(trouble.losses.last().map(String::as_str));
            }
        }
        let staged =
            self.request
                .output
                .zip(held.layout)
                .map(|(folder, layout)| {
                    let (markdown, json) = (item.markdown(folder), item.layout(folder));
                    let earlier = self.ledger.earlier(&item.source).filter(|old| {
                        record.note.is_none()
                            && old.note.is_some()
                            && old.source_blake3 == record.source_blake3
                    });
                    record.markdown = Some(markdown.clone());
                    record.json = Some(json.clone());
                    let sides = [
                        (
                            &held.images,
                            item.images(folder),
                            &record.images,
                            earlier.map(|old| &old.images),
                        ),
                        (
                            &held.attachments,
                            item.attachments(folder),
                            &record.attachments,
                            earlier.map(|old| &old.attachments),
                        ),
                    ];
                    let mut beside = Vec::new();
                    for (stem, target, saved, earlier) in sides {
                        let Some(stem) = stem else { continue };
                        let prior: HashMap<_, _> = earlier.into_iter().flatten().cloned().collect();
                        beside.extend(saved.iter().enumerate().map(|(at, (name, digest))| {
                            Artifact {
                                path: worker::staged(stem, at),
                                target: target.join(name),
                                digest: digest.clone(),
                                prior: prior.get(name).cloned(),
                            }
                        }));
                    }
                    Staged {
                        source: item.source.clone(),
                        source_digest: record.source_blake3.clone().unwrap_or_default(),
                        beside,
                        layout: Artifact {
                            path: layout,
                            target: json,
                            digest: record.layout_blake3.clone().unwrap_or_default(),
                            prior: earlier.and_then(|old| old.layout_blake3.clone()),
                        },
                        markdown: Artifact {
                            path: held.markdown,
                            target: markdown,
                            digest: record.markdown_blake3.clone().unwrap_or_default(),
                            prior: earlier.and_then(|old| old.markdown_blake3.clone()),
                        },
                        replace: self.request.replace,
                    }
                });
        Finished {
            item: held.item,
            record,
            staged,
            since: held.since,
        }
    }

    fn publish(
        &mut self,
        batch: Vec<Finished>,
        outcome: &mut Vec<(usize, Result<Parsed, String>)>,
        each: &mut impl FnMut(&Result<Parsed, (PathBuf, String)>),
    ) -> Result<()> {
        let mut results = Vec::new();
        let mut staged = Vec::new();
        for mut finished in batch {
            staged.extend(finished.staged.take());
            results.push(finished);
        }
        self.ledger.verify()?;
        let published = match &self.outputs {
            Some(outputs) => outputs.publish(staged)?,
            None => results.iter().map(|_| Ok(String::new())).collect(),
        };
        anyhow::ensure!(results.len() == published.len(), "Missing parse result");
        let mut done = Vec::new();
        for (mut finished, status) in results.into_iter().zip(published) {
            done.push((
                finished.item,
                match status {
                    Ok(digest) => {
                        if finished.record.json.is_some() {
                            finished.record.layout_blake3 = Some(digest);
                        }
                        finished.record.total_ms = finished.since.elapsed().as_secs_f64() * 1e3;
                        Ok(finished.record)
                    }
                    Err(error) => Err(format!("{error:#}")),
                },
            ));
        }
        self.settle(done, outcome, each)
    }

    fn settle(
        &mut self,
        done: Vec<(usize, Result<Parsed, String>)>,
        outcome: &mut Vec<(usize, Result<Parsed, String>)>,
        each: &mut impl FnMut(&Result<Parsed, (PathBuf, String)>),
    ) -> Result<()> {
        let items = self.items;
        self.ledger.write(done.iter().filter_map(|(item, result)| {
            let result = match result {
                Ok(record) if record.kept => return None,
                Ok(record) => Ok(record),
                Err(error) => Err(error.as_str()),
            };
            Some((&items[*item], result))
        }))?;
        for (item, result) in done {
            each(
                &result
                    .clone()
                    .map_err(|error| (items[item].source.clone(), error)),
            );
            outcome.push((item, result));
        }
        Ok(())
    }

    fn flush(
        &mut self,
        heard: &mut Heard,
        force: bool,
        outcome: &mut Vec<(usize, Result<Parsed, String>)>,
        each: &mut impl FnMut(&Result<Parsed, (PathBuf, String)>),
    ) -> Result<()> {
        if !heard.done.is_empty() {
            self.settle(std::mem::take(&mut heard.done), outcome, each)?;
        }
        if let Some(batch) = heard.ready.take() {
            self.publish(batch, outcome, each)?;
        }
        if !heard.pending.batch.is_empty() && (force || heard.pending.due()) {
            self.publish(heard.pending.take(), outcome, each)?;
        }
        Ok(())
    }

    pub fn run(
        mut self,
        progress: &mut impl FnMut(&str),
        each: &mut impl FnMut(&Result<Parsed, (PathBuf, String)>),
    ) -> Result<Outcome> {
        let mut queue = Queue::new(self.items);
        let mut outcome = Vec::new();
        let pause = Duration::from_millis(
            if cfg!(target_os = "linux") || self.request.worker_memory.is_some() {
                250
            } else {
                1500
            },
        );
        let mut looked = Instant::now();
        let mut heard = Heard::default();
        let status = 'run: loop {
            if let Err(error) = self.give(&mut queue, progress) {
                break Err(error);
            }
            if self.workers.iter().all(|worker| worker.held.is_none()) {
                break Ok(());
            }
            self.widen(&mut queue);
            let until_watch = pause.saturating_sub(looked.elapsed());
            let wait = heard.pending.wait().min(until_watch);
            let mut event = self.events.recv_timeout(wait).ok();
            while let Some(now) = event {
                let received = match now {
                    Event::Reply(id, reply) => self.hear(id, reply, &queue, &mut heard, progress),
                    Event::Gone(id) => self.bury(id, &mut queue, &mut heard),
                };
                if let Err(error) = received {
                    break 'run Err(error);
                }
                // A busy reply channel must not starve publication or the watchdog.
                if heard.ready.is_some() || heard.pending.due() || looked.elapsed() >= pause {
                    break;
                }
                event = self.events.try_recv().ok();
            }
            if looked.elapsed() >= pause {
                looked = Instant::now();
                if let Err(error) = self.watch() {
                    break Err(error);
                }
            }
            self.flush(&mut heard, self.request.stopping(), &mut outcome, each)?;
            queue.lane = queue.lane.filter(|item| {
                let mut held = self.workers.iter().filter_map(|w| w.held.as_ref());
                held.any(|held| held.item == *item)
            });
        };
        // Drain accepted replies on normal exit, graceful stop and worker errors.
        // Publication and ledger errors propagate immediately and are never retried here.
        let flushed = self.flush(&mut heard, true, &mut outcome, each);
        for mut worker in std::mem::take(&mut self.workers) {
            let held = worker.held.take();
            drop(worker);
            if let Some(held) = held {
                self.discard(&held);
            }
        }
        flushed?;
        status?;
        outcome.sort_by_key(|(item, _)| *item);
        let mut whole = Outcome {
            skipped: self.items.len() - outcome.len(),
            ..Outcome::default()
        };
        for (item, result) in outcome {
            match result {
                Ok(record) => whole.files.push(record),
                Err(error) => whole
                    .failures
                    .push((self.items[item].source.clone(), error)),
            }
        }
        Ok(whole)
    }

    fn give(&mut self, queue: &mut Queue, progress: &mut impl FnMut(&str)) -> Result<()> {
        let workers = self.crowd;
        let limit = self.reader_limit();
        loop {
            if self.request.stopping() {
                return Ok(());
            }
            let busy = self.workers.iter().filter(|w| w.held.is_some()).count();
            let single = queue.last();
            if busy >= if single { 1 } else { workers } {
                return Ok(());
            }
            let Some(item) = queue.next(workers) else {
                return Ok(());
            };
            let wanted = if single {
                // All normal jobs are finished. Release their model pools
                // before retrying, even if a warm worker had the same limit.
                self.workers.clear();
                self.request.ceiling(self.room.max(limit))
            } else {
                limit
            };
            if !std::mem::replace(&mut queue.given[item], true) {
                queue.started += 1;
                progress(&self.told(queue, item));
            }
            let free = |w: &Worker| {
                !w.isolated && w.held.is_none() && w.fault.is_none() && w.limit == wanted
            };
            let at = match self.workers.iter().position(free) {
                Some(at) => at,
                None => {
                    self.hire(wanted, single)?;
                    self.workers.len() - 1
                }
            };
            if self.request.stopping() {
                return Ok(());
            }
            self.assign(at, item)?;
        }
    }

    fn told(&self, queue: &Queue, item: usize) -> String {
        let name = self.items[item].source.file_name().unwrap_or_default();
        format!(
            "Parsing {} of {}: {}",
            queue.started,
            self.items.len(),
            name.to_string_lossy()
        )
    }

    fn hear(
        &mut self,
        id: usize,
        reply: Reply,
        queue: &Queue,
        heard: &mut Heard,
        progress: &mut impl FnMut(&str),
    ) -> Result<()> {
        self.heard = true;
        let Some(at) = self.workers.iter().position(|worker| worker.id == id) else {
            return Ok(());
        };
        self.workers[at].queued.fetch_sub(1, Ordering::AcqRel);
        if self.workers[at].fault.is_some() {
            return Ok(());
        }
        self.workers[at].heard = Instant::now();
        self.workers[at].drawing = matches!(reply, Reply::Drawing);
        match reply {
            Reply::Ready | Reply::Busy | Reply::Drawing => {}
            Reply::Page(page, pages) => {
                if self.shown.elapsed() >= Duration::from_secs(1)
                    && let Some(held) = &self.workers[at].held
                {
                    progress(&format!(
                        "{} (page {} of {pages})",
                        self.told(queue, held.item),
                        page + 1
                    ));
                    self.shown = Instant::now();
                }
            }
            Reply::Unable(error) => bail!("{error}"),
            Reply::Broken(error) => self.workers[at].fault = Some(Fault::Reader(error)),
            Reply::Failed(error) => {
                if let Some(held) = self.workers[at].held.take() {
                    self.discard(&held);
                    heard.done.push((held.item, Err(error)));
                }
            }
            Reply::Kept => {
                if let Some(held) = self.workers[at].held.take() {
                    heard.done.push((held.item, self.kept(held.item)));
                }
            }
            Reply::Done(record) => {
                if let Some(held) = self.workers[at].held.take() {
                    let arrived = self.workers[at].heard;
                    heard.ready = heard.pending.push(self.finish(held, *record), arrived);
                }
                if self.workers[at].size > self.workers[at].limit / 2 {
                    self.workers.swap_remove(at);
                }
            }
        }
        Ok(())
    }

    // Pictures and attachments are staged while a document is read. Call this
    // only when the worker of the attempt has answered or ended.
    fn discard(&self, held: &Held) {
        let stem = held.markdown.file_name().and_then(|name| name.to_str());
        if let (Some(outputs), Some(stem)) = (&self.outputs, stem) {
            outputs.discard(stem.strip_suffix("md").unwrap_or(stem));
        }
    }

    fn kept(&self, item: usize) -> Result<Parsed, String> {
        let item = &self.items[item];
        let record = self.ledger.settled(&item.source);
        let mut record = record.cloned().ok_or("The earlier result is missing")?;
        record.kept = true;
        record.source.clone_from(&item.source);
        record.markdown = self.request.output.map(|folder| item.markdown(folder));
        record.json = self.request.output.map(|folder| item.layout(folder));
        Ok(record)
    }

    fn bury(&mut self, id: usize, queue: &mut Queue, heard: &mut Heard) -> Result<()> {
        let Some(at) = self.workers.iter().position(|worker| worker.id == id) else {
            return Ok(());
        };
        let mut worker = self.workers.swap_remove(at);
        end(&mut worker.child);
        let status = worker.child.wait()?;
        let fault = worker
            .fault
            .take()
            .unwrap_or_else(|| Fault::Reader(format!("it ended with {status}")));
        if !self.heard
            && let Fault::Reader(message) = &fault
        {
            self.early += 1;
            if self.early >= 3 {
                bail!("The parse worker cannot run on this computer: {message}");
            }
        }
        if let Some(held) = worker.held.take() {
            self.discard(&held);
            if worker.drawing {
                self.trouble.entry(held.item).or_default().lost_drawing = true;
            }
            match self.lost(held.item, fault) {
                Ok(true) => queue.alone.push_back(held.item),
                Ok(false) => queue.again.push_back(held.item),
                Err(error) => heard.done.push((held.item, Err(error))),
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Heard {
    pending: Pending,
    ready: Option<Vec<Finished>>,
    done: Vec<(usize, Result<Parsed, String>)>,
}

struct Queue {
    waiting: VecDeque<usize>,
    again: VecDeque<usize>,
    alone: VecDeque<usize>,
    large: Vec<usize>,
    lane: Option<usize>,
    given: Vec<bool>,
    started: usize,
}

impl Queue {
    fn new(items: &[Item]) -> Self {
        let mut large: Vec<usize> = (0..items.len()).collect();
        large.sort_by_key(|item| items[*item].bytes);
        Self {
            waiting: (0..items.len()).collect(),
            again: VecDeque::new(),
            alone: VecDeque::new(),
            large,
            lane: None,
            given: vec![false; items.len()],
            started: 0,
        }
    }

    fn last(&mut self) -> bool {
        while self.waiting.front().is_some_and(|item| self.given[*item]) {
            self.waiting.pop_front();
        }
        while self.large.last().is_some_and(|item| self.given[*item]) {
            self.large.pop();
        }
        self.waiting.is_empty() && self.again.is_empty()
    }

    fn next(&mut self, workers: usize) -> Option<usize> {
        if let Some(item) = self.again.pop_front() {
            return Some(item);
        }
        if self.waiting.is_empty() {
            return self.alone.pop_front();
        }
        if self.lane.is_none() && workers > 1 {
            self.lane = self.large.pop();
            return self.lane;
        }
        self.waiting.pop_front()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Degradation, ledger::NAME};
    use super::*;

    #[test]
    fn a_scan_read_without_ocr_after_its_reader_was_stopped_is_degraded() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let (output, source) = (folder.path().join("out"), folder.path().join("scan.pdf"));
        std::fs::create_dir(&output)?;
        let request = Request {
            root: folder.path(),
            source: &source,
            output: Some(&output),
            create_output: false,
            recursive: false,
            options: Default::default(),
            words: false,
            pdfium: None,
            ocr: Some("en"),
            selective: false,
            automatic: true,
            multilingual: false,
            server: None,
            careful: Default::default(),
            structure: None,
            attachments: false,
            redlines: false,
            json: true,
            jobs: Some(1),
            worker_memory: None,
            patience: 300,
            replace: false,
            stop: None,
        };
        let items = [Item {
            source: source.clone(),
            name: "scan.pdf".into(),
            bytes: 1,
        }];
        let digest = || Some("0".repeat(64));
        let read = Parsed {
            source_blake3: digest(),
            markdown_blake3: digest(),
            layout_blake3: digest(),
            unread_pages: vec![1, 2, 3, 7],
            ..Parsed::default()
        };
        let held = || Held {
            item: 0,
            since: Instant::now(),
            markdown: output.join("0.md"),
            layout: None,
            images: None,
            attachments: None,
        };
        let ledger = Ledger::open(Some(&output), "settings".into())?;
        let mut crew = Crew::new(&request, &items, ledger, None, output.clone(), 1, GIB);
        let first = crew.finish(held(), read.clone()).record;
        assert_eq!((first.status(), first.warning()), ("parsed", None));

        let killed = || Fault::Reader("it ended with signal: 9 (SIGKILL)".to_owned());
        assert_eq!(crew.lost(0, killed()), Ok(false));
        // The last try without OCR and models runs alone.
        assert_eq!(crew.lost(0, killed()), Ok(true));
        let less = Parsed {
            degradation: Some(Degradation::ReducedRetry),
            ..read
        };
        let last = crew.finish(held(), less).record;
        let line = last.line();
        assert_eq!(
            (&line["status"], &line["attempts"]),
            (&"degraded".into(), &3.into())
        );
        let both = |text: String| text.contains("signal: 9") && text.contains("1-3, 7");
        assert!(last.warning().is_some_and(both));

        let (mut outcome, mut told) = (Vec::new(), 0);
        crew.settle(vec![(0, Ok(last.clone()))], &mut outcome, &mut |_| {
            told += 1
        })?;
        assert_eq!(told, 1);
        let mut whole = Outcome {
            files: vec![last],
            ..Outcome::default()
        };
        assert!(!whole.whole(true), "the exit status is not 0");
        // `auto` asks for OCR only where an engine is installed.
        whole.files[0].degradation = Some(Degradation::OcrUnavailable);
        assert_eq!((whole.whole(true), whole.whole(false)), (true, false));
        assert_eq!(whole.files[0].status(), "degraded");
        drop(crew);
        let ledger = Ledger::open(Some(&output), "settings".into())?;
        let reduced = |ledger: &Ledger| {
            let old = ledger.earlier(&source);
            old.is_some_and(|old| old.degradation == Some(Degradation::ReducedRetry))
        };
        assert!(reduced(&ledger));
        assert!(
            ledger.settled(&source).is_none(),
            "the next run reads it again"
        );
        drop(ledger);
        // Folders written before the causes had their present names stay in use.
        let records = output.join(NAME);
        let text = std::fs::read_to_string(&records)?;
        let old = text.replace(
            r#""degradation":"reduced_retry""#,
            r#""degraded":"stopped""#,
        );
        assert_ne!(old, text);
        std::fs::write(&records, old)?;
        assert!(reduced(&Ledger::open(Some(&output), "settings".into())?));
        Ok(())
    }
}
