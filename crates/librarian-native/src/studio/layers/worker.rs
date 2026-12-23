//! One optional PDFium process. It receives a sealed PDF and returns pixels,
//! never words, a verdict or a filename from which to load project data.
use super::{Request, host};
use anyhow::{Context, Result, bail, ensure};
use image::GrayImage;
use std::{
    io::{self, Read, Write},
    path::Path,
    process::{Child, Command, ExitCode, Stdio},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const ARG: &str = "--studio-ink-worker-v1";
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
    if args.next()?.as_os_str() != ARG {
        return None;
    }
    Some(match (args.next(), args.next()) {
        (Some(root), None) if serve(Path::new(&root)).is_ok() => ExitCode::SUCCESS,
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
                    let _ = tx.send(None);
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

fn serve(root: &Path) -> Result<()> {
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
        let pixels = request.render(&pdf)?;
        for n in [
            request.page,
            request.target,
            request.edge,
            pixels.width(),
            pixels.height(),
        ] {
            output.write_all(&n.to_le_bytes())?;
        }
        output.write_all(pixels.as_raw())?;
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

pub(super) struct Worker {
    process: Process,
    commands: mpsc::SyncSender<Option<Request>>,
    replies: mpsc::Receiver<(Instant, Result<Option<GrayImage>>)>,
    pending: Option<(Request, Instant)>,
}

impl Worker {
    pub(super) fn start(root: &Path, bytes: Arc<Zeroizing<Vec<u8>>>) -> Result<Self> {
        host::check()?;
        let mut process = Process(
            Command::new(std::env::current_exe()?)
                .env_clear()
                .arg(ARG)
                .arg(root)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .context("Cannot start the second ink renderer. Retry with --audit-workers 1")?,
        );
        host::check()?;
        let mut input = process.0.stdin.take().context("Missing worker input")?;
        let mut output = process.0.stdout.take().context("Missing worker output")?;
        let (commands, incoming) = mpsc::sync_channel::<Option<Request>>(1);
        let (send, replies) = mpsc::sync_channel(1);
        // Only this thread does blocking pipe I/O. It owns no PDFium objects.
        // One command at a time bounds both the queue and the image storage.
        std::thread::Builder::new()
            .name("ink-pipe".into())
            .spawn(move || {
                let run = || -> Result<Option<GrayImage>> {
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
                            ensure!(integer(&mut output)? == n, "Mismatched ink response");
                        }
                        let (w, h) = (integer(&mut output)?, integer(&mut output)?);
                        ensure!(
                            (1..=request.target).contains(&w) && (1..=request.edge).contains(&h),
                            "Invalid ink raster dimensions"
                        );
                        let mut pixels = GrayImage::new(w, h);
                        output.read_exact(pixels.as_mut())?;
                        if send.send((Instant::now(), Ok(Some(pixels)))).is_err() {
                            return Ok(None);
                        }
                    }
                    input.write_all(&0u32.to_le_bytes())?;
                    drop(input);
                    ensure!(output.read(&mut [0])? == 0, "Extra ink response");
                    Ok(None)
                };
                let done = run();
                let _ = send.send((Instant::now(), done));
            })?;
        Ok(Self {
            process,
            commands,
            replies,
            pending: None,
        })
    }

    pub(super) fn request(&mut self, request: Request) -> Result<()> {
        ensure!(self.pending.is_none(), "Overlapping ink requests");
        host::check()?;
        let issued = Instant::now();
        self.commands
            .try_send(Some(request))
            .map_err(|_| anyhow::anyhow!("Ink worker unavailable"))?;
        self.pending = Some((request, issued));
        Ok(())
    }

    fn receive(
        &self,
        start: Instant,
        mut poll: impl FnMut() -> Result<()>,
    ) -> Result<Option<GrayImage>> {
        loop {
            host::check()?;
            match self.replies.recv_timeout(Duration::from_millis(100)) {
                Ok((finished, result)) => {
                    // The local page may take longer than its neighbor. Time the
                    // helper's reply, not how long it sits ready in the queue.
                    ensure!(
                        finished.saturating_duration_since(start) < TIMEOUT,
                        "Ink renderer timed out"
                    );
                    return result
                        .context("Second ink renderer failed. Retry with --audit-workers 1");
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => bail!("Lost the ink renderer"),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    ensure!(start.elapsed() < TIMEOUT, "Ink renderer timed out");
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
        self.receive(issued, poll)?.context("Missing ink page")
    }

    pub(super) fn finish(mut self) -> Result<()> {
        ensure!(self.pending.is_none(), "Incomplete ink response");
        let issued = Instant::now();
        self.commands
            .try_send(None)
            .map_err(|_| anyhow::anyhow!("Lost the ink renderer"))?;
        ensure!(self.receive(issued, || Ok(()))?.is_none(), "Extra ink page");
        loop {
            host::check()?;
            if let Some(status) = self.process.0.try_wait()? {
                ensure!(status.success(), "Ink renderer exited unsuccessfully");
                return Ok(());
            }
            ensure!(issued.elapsed() < TIMEOUT, "Ink renderer did not exit");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
