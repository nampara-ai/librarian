use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail, ensure};
use image::{DynamicImage, metadata::Cicp};
use serde::Deserialize;

use super::Engine;
use crate::ocr::OcrWord;

const MAX_REPLY: usize = 8 * 1024 * 1024;
const FRAME_TIMEOUT: Duration = Duration::from_secs(120);

pub(crate) struct Vision {
    engine: Engine,
    session: Option<Session>,
}

struct Session {
    child: Child,
    stream: UnixStream,
    directory: tempfile::TempDir,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
        let _ = self.child.kill();
        if self.child.wait().is_err() {
            // Exit is unconfirmed; the helper may still need its home.
            self.directory.disable_cleanup(true);
        }
    }
}

impl Vision {
    pub(crate) fn engine(&self) -> Engine {
        self.engine
    }

    pub(crate) fn accurate(&self) -> bool {
        self.session.is_some() && self.engine != Engine::VisionFast
    }

    pub(crate) fn start(choice: Engine) -> Result<Self> {
        let (engine, mode) = match choice {
            Engine::Auto | Engine::Vision => (Engine::Vision, "accurate"),
            Engine::VisionFast => (Engine::VisionFast, "fast"),
            Engine::VisionDetect => (Engine::VisionDetect, "detect"),
            Engine::Paddle | Engine::Tesseract | Engine::TesseractWith(_) => {
                bail!("Expected an Apple Vision reader")
            }
        };
        let path = std::env::current_exe()?.with_file_name("librarian-vision");
        ensure!(
            path.is_absolute() && path.symlink_metadata()?.is_file(),
            "Expected a sibling Vision executable"
        );
        let path = path.canonicalize()?;
        let directory = super::rank::helper_directory()?;
        let home = directory.path();
        // A local socket gives both directions deadlines without a blocking pipe thread.
        let (stream, peer) = UnixStream::pair()?;
        let child = Command::new(path)
            .env_clear()
            .env("HOME", home)
            .env("TMPDIR", home)
            .current_dir(home)
            .arg(mode)
            .stdin(Stdio::from(OwnedFd::from(peer.try_clone()?)))
            .stdout(Stdio::from(OwnedFd::from(peer)))
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Self {
            engine,
            session: Some(Session {
                child,
                stream,
                directory,
            }),
        })
    }

    pub(crate) fn read(&mut self, image: &DynamicImage) -> Result<Vec<OcrWord>> {
        let (width, height) = (image.width(), image.height());
        ensure!(
            (1..=16384).contains(&width)
                && (1..=16384).contains(&height)
                && width * height <= 12_000_000,
            "Invalid Vision frame dimensions"
        );
        // Only put a synchronized session back. Early returns and unwinding reap it.
        let mut session = self
            .session
            .take()
            .ok_or_else(|| anyhow!("Vision stopped"))?;
        let pixels = opaque_srgb(image)?;
        let detect = self.engine == Engine::VisionDetect;
        let reply = session.exchange(width, height, &pixels).with_context(|| {
            if detect {
                "Language detection requires the matching librarian-vision helper and macOS 13 or later"
            } else {
                "Reading a Vision frame"
            }
        })?;
        // A legacy worker can produce valid English words for an unknown mode.
        // Require the detector to identify its mode before accepting even an empty page.
        ensure!(
            matches!(reply, Reply::Error(_)) || matches!(reply, Reply::Detected(_)) == detect,
            "Unexpected Vision reader mode. Restore the matching librarian-vision helper"
        );
        let result = match reply {
            Reply::Words(words) | Reply::Detected(words) => Ok(words
                .into_iter()
                .map(|word| word.validate(width, height))
                .collect::<Result<Vec<_>>>()?),
            Reply::Error(code) => {
                ensure!(!code.is_empty(), "Invalid Vision error reply");
                // Never forward arbitrary child output into diagnostics.
                Err(anyhow!("Vision could not recognize the frame"))
            }
        };
        self.session = Some(session);
        result
    }
}

fn opaque_srgb(image: &DynamicImage) -> Result<Vec<u8>> {
    let converted;
    let image = if image.color_space() == Cicp::SRGB {
        image
    } else {
        let mut copy = image.clone();
        copy.apply_color_space(Cicp::SRGB, Default::default())?;
        converted = copy;
        &converted
    };
    let mut rgba = image.to_rgba8().into_raw();
    if image.color().has_alpha() {
        for pixel in rgba.chunks_exact_mut(4) {
            let alpha = u32::from(pixel[3]);
            if alpha != 255 {
                // Composite straight alpha onto white paper.
                for channel in &mut pixel[..3] {
                    *channel = (255 - ((255 - u32::from(*channel)) * alpha + 127) / 255) as u8;
                }
                pixel[3] = 255;
            }
        }
    }
    Ok(rgba)
}

impl Session {
    fn exchange(&mut self, width: u32, height: u32, pixels: &[u8]) -> Result<Reply> {
        let deadline = Instant::now() + FRAME_TIMEOUT;
        let header = [width.to_be_bytes(), height.to_be_bytes()].concat();
        for mut bytes in [header.as_slice(), pixels] {
            while !bytes.is_empty() {
                self.stream.set_write_timeout(Some(remaining(deadline)?))?;
                // Recheck the shared deadline even if the reader drains a large frame slowly.
                match self.stream.write(&bytes[..bytes.len().min(8192)]) {
                    Ok(0) => bail!("Vision input closed"),
                    Ok(n) => bytes = &bytes[n..],
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e.into()),
                }
            }
        }

        let mut line = Vec::new();
        let mut chunk = [0; 8192];
        while line.len() < MAX_REPLY {
            self.stream.set_read_timeout(Some(remaining(deadline)?))?;
            let limit = chunk.len().min(MAX_REPLY - line.len());
            let n = match self.stream.read(&mut chunk[..limit]) {
                Ok(0) => bail!("Vision reply truncated"),
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            };
            line.extend_from_slice(&chunk[..n]);
            if let Some(end) = chunk[..n].iter().position(|&b| b == b'\n') {
                ensure!(end + 1 == n, "Unexpected data after Vision reply");
                return serde_json::from_slice(&line).map_err(|_| anyhow!("Invalid Vision reply"));
            }
        }
        bail!("Vision reply exceeds 8 MiB")
    }
}

fn remaining(deadline: Instant) -> Result<Duration> {
    let left = deadline.saturating_duration_since(Instant::now());
    ensure!(!left.is_zero(), "Vision frame timed out");
    Ok(left)
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Reply {
    Words(Vec<Word>),
    #[serde(rename = "detected_v1")]
    Detected(Vec<Word>),
    Error(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Word {
    text: String,
    rect: [f32; 4],
    line: u32,
    score: f32,
}

impl Word {
    fn validate(self, width: u32, height: u32) -> Result<OcrWord> {
        let [x, y, w, h] = self.rect;
        ensure!(
            !self.text.trim().is_empty()
                && !self.text.chars().any(char::is_control)
                && (0.0..=1.0).contains(&self.score)
                && x >= 0.0
                && y >= 0.0
                && w > 0.0
                && h > 0.0
                && x + w <= width as f32
                && y + h <= height as f32,
            "Invalid Vision word"
        );
        Ok(OcrWord {
            text: self.text,
            rect: self.rect,
            line: self.line,
            score: self.score,
            ink: None,
            turn: 0,
            reread: false,
        })
    }
}
