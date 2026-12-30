//! One optional PDFium process. It receives a sealed PDF and returns pixels,
//! never words, a verdict or a filename from which to load project data.
use super::{Request, host};
use crate::parse;
use anyhow::{Context, Result, bail, ensure};
use image::{DynamicImage, GrayImage, RgbaImage};
use std::{
    io::{self, Read, Write},
    path::Path,
    process::{Child, Command, ExitCode, Stdio},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const ARG: &str = "--studio-ink-worker-v1";
const IMAGE_ARG: &str = "--studio-image-worker-v1";

#[derive(Clone, Copy)]
enum Mode {
    Ink,
    Image,
}

impl Mode {
    fn flag(self) -> &'static str {
        match self {
            Self::Ink => ARG,
            Self::Image => IMAGE_ARG,
        }
    }
    fn failure(self) -> &'static str {
        match self {
            Self::Ink => "Second ink renderer failed. Retry with --audit-workers 1",
            Self::Image => "Second image renderer failed. Retry with --image-workers 1",
        }
    }
}
pub(super) const LIMIT: u64 = 32 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(120);

fn integer(reader: &mut impl Read) -> io::Result<u32> {
    let mut buf = [0; 4];
    reader.read_exact(&mut buf)?;
    Ok(u32::from_le_bytes(buf))
}

/// Dispatch before the CLI runtime, with exactly the executable's normal
/// engine discovery policy. No model, config, workspace, or credential access.
#[doc(hidden)]
pub fn ink_worker_if_requested() -> Option<ExitCode> {
    let mut args = std::env::args_os().skip(1);
    let arg = args.next()?;
    let mode = if arg == ARG {
        Mode::Ink
    } else if arg == IMAGE_ARG {
        Mode::Image
    } else {
        return None;
    };
    Some(match (args.next(), args.next()) {
        (Some(root), None) if serve(Path::new(&root), mode).is_ok() => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    })
}

// An abrupt owner exit cannot run its Drop handler. Keep reading the private
// control pipe even while PDFium is inside a render. Only a zero page is an
// orderly shutdown. The isolated helper owns no project files or output.
fn commands() -> Result<mpsc::Receiver<Option<Request>>> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("ink-owner".into())
        .spawn(move || {
            let mut input = io::stdin().lock();
            let mut read = || integer(&mut input).unwrap_or_else(|_| std::process::exit(1));
            loop {
                let page = read();
                if page == 0 {
                    if tx.send(None).is_ok() {
                        // Keep watching during PDFium teardown. The parent
                        // retains the write end until the child closes stdout.
                        // EOF here means the parent itself has gone away.
                        let _ = read();
                        std::process::exit(1);
                    }
                    break;
                }
                if tx
                    .send(Some(Request {
                        page,
                        target: read(),
                        edge: read(),
                    }))
                    .is_err()
                {
                    break;
                }
            }
        })?;
    Ok(rx)
}

fn serve(root: &Path, mode: Mode) -> Result<()> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let len = integer(&mut input)?;
    ensure!(
        (1..=LIMIT).contains(&u64::from(len)),
        "Invalid snapshot length"
    );
    let mut hash = [0; 32];
    input.read_exact(&mut hash)?;
    let mut bytes = Zeroizing::new(vec![0; len as usize]);
    input.read_exact(&mut bytes)?;
    ensure!(blake3::hash(&bytes).as_bytes() == &hash, "Snapshot changed");
    drop(input);
    let requests = commands()?;
    let engine = crate::parse::pdfium(root, None)?;
    let pdf = engine.load_pdf_from_byte_slice(&bytes, None)?;
    loop {
        let Some(request) = requests.recv()? else {
            return Ok(());
        };
        let pixels = match mode {
            Mode::Ink => DynamicImage::ImageLuma8(request.render(&pdf)?),
            Mode::Image => {
                ensure!(
                    request.edge == parse::IMAGE_HEIGHT as u32,
                    "Invalid image height"
                );
                let page = pdf.pages().get((request.page - 1).try_into()?)?;
                let image = parse::render_target(&page, request.target.try_into()?)?;
                ensure!(
                    image.as_rgba8().is_some(),
                    "Expected full color publication page"
                );
                image
            }
        };
        for n in [
            request.page,
            request.target,
            request.edge,
            pixels.width(),
            pixels.height(),
        ] {
            output.write_all(&n.to_le_bytes())?;
        }
        output.write_all(pixels.as_bytes())?;
        output.flush()?;
    }
}

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        // Covers errors, host disconnect, cancelled audit and early return.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Pipe(Option<std::thread::JoinHandle<()>>);

impl Pipe {
    fn finish(&mut self) -> Result<()> {
        if let Some(thread) = self.0.take() {
            thread
                .join()
                .map_err(|_| anyhow::anyhow!("Page renderer pipe panicked"))?;
        }
        Ok(())
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

pub(super) struct Worker {
    process: Process,
    mode: Mode,
    commands: mpsc::SyncSender<Option<Request>>,
    replies: mpsc::Receiver<(Instant, Result<Option<DynamicImage>>)>,
    pending: Option<(Request, Instant)>,
    // Fields drop in declaration order. Kill and reap the renderer and
    // disconnect both channels before joining a blocked reader or writer.
    pipe: Pipe,
}

impl Worker {
    pub(super) fn start(root: &Path, bytes: Arc<Zeroizing<Vec<u8>>>) -> Result<Self> {
        Self::start_for(root, bytes, Mode::Ink)
    }

    fn start_for(root: &Path, bytes: Arc<Zeroizing<Vec<u8>>>, mode: Mode) -> Result<Self> {
        host::check()?;
        let mut process = Process(
            Command::new(std::env::current_exe()?)
                .env_clear()
                .arg(mode.flag())
                .arg(root)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .context(mode.failure())?,
        );
        host::check()?;
        let mut input = process.0.stdin.take().context("Missing worker input")?;
        let mut output = process.0.stdout.take().context("Missing worker output")?;
        let (commands, incoming) = mpsc::sync_channel::<Option<Request>>(1);
        let (send, replies) = mpsc::sync_channel(1);
        // Only this thread does blocking pipe I/O. It owns no PDFium objects.
        // One command at a time bounds both the queue and the image storage.
        let pipe = std::thread::Builder::new()
            .name("ink-pipe".into())
            .spawn(move || {
                let run = || -> Result<Option<DynamicImage>> {
                    input.write_all(&u32::try_from(bytes.len())?.to_le_bytes())?;
                    input.write_all(blake3::hash(&bytes).as_bytes())?;
                    input.write_all(&bytes)?;
                    drop(bytes);
                    while let Some(request) = incoming.recv()? {
                        let fields = [request.page, request.target, request.edge];
                        for n in fields {
                            input.write_all(&n.to_le_bytes())?;
                        }
                        for n in fields {
                            ensure!(integer(&mut output)? == n, "Mismatched raster response");
                        }
                        let (w, h) = (integer(&mut output)?, integer(&mut output)?);
                        ensure!(
                            (1..=request.target).contains(&w) && (1..=request.edge).contains(&h),
                            "Invalid page raster dimensions"
                        );
                        let pixels = match mode {
                            Mode::Ink => {
                                let mut raster = GrayImage::new(w, h);
                                output.read_exact(raster.as_mut())?;
                                DynamicImage::ImageLuma8(raster)
                            }
                            Mode::Image => {
                                let mut raster = RgbaImage::new(w, h);
                                output.read_exact(raster.as_mut())?;
                                DynamicImage::ImageRgba8(raster)
                            }
                        };
                        if send.send((Instant::now(), Ok(Some(pixels)))).is_err() {
                            return Ok(None);
                        }
                    }
                    input.write_all(&0u32.to_le_bytes())?;
                    // Only process exit closes the helper's stdout. Dropping
                    // stdin first would disarm owner monitoring too early.
                    ensure!(output.read(&mut [0])? == 0, "Extra raster response");
                    drop(input);
                    Ok(None)
                };
                let done = run();
                let _ = send.send((Instant::now(), done));
            })?;
        Ok(Self {
            process,
            mode,
            commands,
            replies,
            pending: None,
            pipe: Pipe(Some(pipe)),
        })
    }

    pub(super) fn request(&mut self, request: Request) -> Result<()> {
        ensure!(self.pending.is_none(), "Overlapping raster requests");
        host::check()?;
        let issued = Instant::now();
        self.commands
            .try_send(Some(request))
            .map_err(|_| anyhow::anyhow!("Page renderer unavailable"))?;
        self.pending = Some((request, issued));
        Ok(())
    }

    fn receive(
        &self,
        start: Instant,
        mut poll: impl FnMut() -> Result<()>,
    ) -> Result<Option<DynamicImage>> {
        loop {
            host::check()?;
            host::check_publication()?;
            match self.replies.recv_timeout(Duration::from_millis(100)) {
                Ok((finished, result)) => {
                    // The local page may take longer than its neighbor. Time the
                    // helper's reply, not how long it sits ready in the queue.
                    ensure!(
                        finished.saturating_duration_since(start) < TIMEOUT,
                        "Page renderer timed out. {}",
                        self.mode.failure()
                    );
                    return result.context(self.mode.failure());
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    bail!("Lost the page renderer. {}", self.mode.failure())
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    ensure!(
                        start.elapsed() < TIMEOUT,
                        "Page renderer timed out. {}",
                        self.mode.failure()
                    );
                    poll()?;
                }
            }
        }
    }

    pub(super) fn pixels(
        &mut self,
        request: Request,
        poll: impl FnMut() -> Result<()>,
    ) -> Result<GrayImage> {
        let (expected, issued) = self.pending.take().context("Missing ink request")?;
        ensure!(expected == request, "Unexpected ink page");
        match self.receive(issued, poll)? {
            Some(DynamicImage::ImageLuma8(pixels)) => Ok(pixels),
            _ => bail!("Missing ink page"),
        }
    }

    pub(super) fn finish(mut self) -> Result<()> {
        ensure!(self.pending.is_none(), "Incomplete raster response");
        let issued = Instant::now();
        self.commands
            .try_send(None)
            .map_err(|_| anyhow::anyhow!("Lost the page renderer"))?;
        ensure!(
            self.receive(issued, || Ok(()))?.is_none(),
            "Extra raster page"
        );
        loop {
            host::check()?;
            host::check_publication()?;
            if let Some(status) = self.process.0.try_wait()? {
                ensure!(
                    status.success(),
                    "Page renderer exited unsuccessfully. {}",
                    self.mode.failure()
                );
                return self.pipe.finish();
            }
            ensure!(
                issued.elapsed() < TIMEOUT,
                "Page renderer did not exit. {}",
                self.mode.failure()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

// Publication has a distinct process mode. It cannot accept ink probes or
// receive arbitrary rectangles, project paths, editing or output operations.
pub(in crate::studio) struct Images(Worker);
impl Images {
    pub(in crate::studio) fn start(root: &Path, bytes: Arc<Zeroizing<Vec<u8>>>) -> Result<Self> {
        Worker::start_for(root, bytes, Mode::Image).map(Self)
    }
    fn full(page: u32, width: f32) -> Request {
        Request {
            page,
            target: parse::image_width(width) as u32,
            edge: parse::IMAGE_HEIGHT as u32,
        }
    }
    pub(in crate::studio) fn prefetch(&mut self, page: u32, width: f32) -> Result<()> {
        self.0.request(Self::full(page, width))
    }
    pub(in crate::studio) fn take(
        &mut self,
        page: u32,
        width: f32,
    ) -> Result<Option<DynamicImage>> {
        let Some((expected, issued)) = self.0.pending.take() else {
            return Ok(None);
        };
        ensure!(
            expected == Self::full(page, width),
            "Unexpected publication page"
        );
        let raster = self
            .0
            .receive(issued, || Ok(()))?
            .context("Missing publication page")?;
        ensure!(raster.as_rgba8().is_some(), "Unexpected publication raster");
        Ok(Some(raster))
    }
    pub(in crate::studio) fn finish(self) -> Result<()> {
        self.0.finish()
    }
}
