//! One trusted offline scorer per batch. Eligibility belongs to the caller.

use std::fs::File;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdout, Command};
use tokio::time::timeout;

#[cfg(not(windows))]
use super::storage::regular as open_input;

const MAX_INPUT: usize = 4096;
const COMPARE_LIMIT: Duration = Duration::from_secs(180);
const EXIT_LIMIT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Score {
    pub(super) delta: f64,
    pub(super) token_delta: f64,
    pub(super) a: u32,
    pub(super) b: u32,
}

impl Score {
    pub(super) fn valid(&self) -> bool {
        // Generous numerical sanity bound, not a preference threshold.
        let limit = 100.0 * f64::from(self.a.max(self.b));
        (1..=256).contains(&self.a)
            && (1..=256).contains(&self.b)
            && self.delta.is_finite()
            && self.token_delta.is_finite()
            && self.delta.abs() <= limit
            && self.token_delta.abs() <= limit
            && (self.delta - self.token_delta).abs() <= 700.0
    }
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Reply {
    Scored {
        v: u8,
        delta: f64,
        token_delta: f64,
        a: u32,
        b: u32,
    },
    Skip {
        v: u8,
        skip: bool,
    },
}

#[cfg(windows)]
fn open_input(path: &Path) -> Result<File> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    const FILE_SHARE_READ: u32 = 1;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

    let check = |meta: std::fs::Metadata| -> Result<()> {
        ensure!(
            meta.is_file() && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Local scorer and model must be regular files, not links"
        );
        Ok(())
    };
    check(path.symlink_metadata()?)?;
    // Open the leaf itself and deny writes and deletion while the helper runs.
    let file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    check(file.metadata()?)?;
    Ok(file)
}

fn launch_path(path: &Path, held: &File) -> Result<PathBuf> {
    #[cfg(unix)]
    let expected = super::render::file_stamp(held).context("Cannot identify scorer or model")?;
    // Resolve relative paths before changing the helper's working directory.
    // Resolving the leaf would hide a replacement symlink from open_input.
    let name = path.file_name().context("Missing local file name")?;
    let absolute = super::storage::parent(path).canonicalize()?.join(name);
    let current = open_input(&absolute)?;
    #[cfg(unix)]
    let matches = super::render::file_stamp(&current) == Some(expected);
    #[cfg(windows)]
    let matches =
        same_file::Handle::from_file(held.try_clone()?)? == same_file::Handle::from_file(current)?;
    #[cfg(not(any(unix, windows)))]
    let matches = {
        let held = held.metadata()?;
        let current = current.metadata()?;
        held.len() == current.len()
            && held.modified()? == current.modified()?
            && held.created().ok() == current.created().ok()
    };
    ensure!(matches, "Local scorer or model changed before launch");
    Ok(absolute)
}

pub(super) fn render(left: &str, candidate: &str, right: &str) -> Result<String> {
    let mut text = String::new();
    for part in [left, candidate, right] {
        ensure!(
            part.len() <= MAX_INPUT - text.len(),
            "Scorer input too long"
        );
        for ch in part.chars() {
            match ch {
                '\n' | '\r' | '\t' => text.push(' '),
                c if c.is_control() => bail!("Control character in scorer input"),
                c => text.push(c),
            }
        }
    }
    let body = text.trim();
    ensure!(
        !body.is_empty() && body.len() + "Text: ".len() <= MAX_INPUT,
        "Invalid scorer input length"
    );
    Ok(format!("Text: {body}"))
}

pub(super) fn helper_directory() -> Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("librarian-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let root = std::env::temp_dir().canonicalize()?;
    builder
        .tempdir_in(root)
        .context("Cannot create private helper directory")
}

struct Scorer {
    child: Child,
    directory: tempfile::TempDir,
    #[cfg(windows)]
    _inputs: [File; 2],
}

impl Drop for Scorer {
    fn drop(&mut self) {
        // Cancellation can drop an exchange outside a running Tokio runtime.
        // kill_on_drop alone does not wait for exit before removing the home.
        if matches!(self.child.try_wait(), Ok(Some(_))) {
            return;
        }
        drop(self.child.stdin.take());
        let _ = self.child.start_kill();
        let deadline = std::time::Instant::now() + EXIT_LIMIT;
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                _ => {
                    // Never remove a directory a possibly live helper still uses.
                    self.directory.disable_cleanup(true);
                    return;
                }
            }
        }
    }
}

#[must_use]
pub(super) struct Ranker {
    scorer: Option<Scorer>,
}

impl Ranker {
    /// Return the model and executable in fingerprint order, both at offset zero.
    pub(super) fn open_inputs(executable: &Path, model: &Path, threads: u8) -> Result<[File; 2]> {
        ensure!(threads > 0, "Standalone cleaning needs at least one thread");
        if cfg!(feature = "rank-only") {
            let bundled = super::diagnostics::bundled_ranker()?;
            ensure!(
                executable.as_os_str() == bundled.as_os_str(),
                "This build requires the bundled librarian-rank executable"
            );
        }
        let binary = open_input(executable)
            .context("Cannot resolve local scorer")
            .context(super::JobIssue::Runtime)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            ensure!(
                binary.metadata()?.permissions().mode() & 0o111 != 0,
                "The selected scorer file is not executable"
            );
        }
        #[cfg(windows)]
        ensure!(
            executable
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe")),
            "The local scorer must be an executable binary"
        );
        let mut weights = open_input(model)
            .context("Cannot resolve local GGUF model")
            .context(super::JobIssue::Model)?;
        let mut magic = [0; 4];
        weights
            .read_exact(&mut magic)
            .context("Cannot read the local GGUF header")?;
        ensure!(&magic == b"GGUF", "The selected model is not a GGUF file");
        weights.rewind()?;
        Ok([weights, binary])
    }

    pub(super) fn start(executable: &Path, model: &Path, threads: u8) -> Result<Self> {
        let files = Self::open_inputs(executable, model, threads)?;
        let directory = helper_directory()?;
        let home = directory.path();
        let executable = launch_path(executable, &files[1])?;
        let model = launch_path(model, &files[0])?;
        let mut command = Command::new(&executable);
        command
            .env_clear()
            .env("HOME", home)
            .env("TMPDIR", home)
            .current_dir(home);
        #[cfg(windows)]
        command
            .env("TEMP", home)
            .env("TMP", home)
            .env("USERPROFILE", home);
        // The interactive CLI owns the interrupt. Keep the scorer alive long
        // enough to finish a response and close its own pipes under our control.
        #[cfg(unix)]
        command.process_group(0);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let child = command
            .arg("--model")
            .arg(model)
            .arg("--threads")
            .arg(threads.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context("Cannot launch local scorer")?;
        Ok(Self {
            scorer: Some(Scorer {
                child,
                directory,
                #[cfg(windows)]
                _inputs: files,
            }),
        })
    }

    pub(super) async fn compare(
        &mut self,
        left: &str,
        current: &str,
        alternative: &str,
        right: &str,
    ) -> Result<Option<Score>> {
        let pair = [
            render(left, current, right)?,
            render(left, alternative, right)?,
        ];
        // Cancellation must drop the process, never reuse a partial exchange.
        let mut scorer = self.scorer.take().context("Local scorer unavailable")?;
        let child = &mut scorer.child;
        let result = timeout(COMPARE_LIMIT, async {
            let input = child.stdin.as_mut().context("Missing scorer input pipe")?;
            for text in pair {
                input.write_all(&(text.len() as u32).to_be_bytes()).await?;
                input.write_all(text.as_bytes()).await?;
            }
            input.flush().await?;
            reply(
                child
                    .stdout
                    .as_mut()
                    .context("Missing scorer output pipe")?,
            )
            .await
        })
        .await
        .context("Local scorer comparison timed out")
        .and_then(|response| response);
        if result.is_ok() {
            self.scorer = Some(scorer);
        } else {
            terminate(child).await;
        }
        // CLI consumers sometimes close stdout early. A private transport
        // failure must never be interpreted as a successful short read.
        result.map_err(|error| anyhow::anyhow!("Local scorer comparison failed ({error:#})"))
    }

    pub(super) async fn shutdown(mut self) -> Result<()> {
        let Some(mut scorer) = self.scorer.take() else {
            return Ok(());
        };
        let child = &mut scorer.child;
        drop(child.stdin.take());
        let result = timeout(EXIT_LIMIT, async {
            let output = child
                .stdout
                .as_mut()
                .context("Missing scorer output pipe")?;
            ensure!(output.read(&mut [0]).await? == 0, "Extra scorer output");
            ensure!(child.wait().await?.success(), "Local scorer failed on exit");
            Ok(())
        })
        .await
        .context("Local scorer did not exit after EOF")
        .and_then(|status| status);
        if result.is_err() {
            terminate(child).await;
        }
        result
    }
}

async fn terminate(child: &mut Child) {
    drop(child.stdin.take());
    let _ = child.start_kill();
    let _ = timeout(EXIT_LIMIT, child.wait()).await;
}

async fn reply(output: &mut ChildStdout) -> Result<Option<Score>> {
    let mut frame = [0; 512];
    let mut used = 0;
    loop {
        ensure!(used < frame.len(), "Oversized scorer response");
        let n = output.read(&mut frame[used..]).await?;
        ensure!(n != 0, "Incomplete scorer response");
        used += n;
        if frame[used - 1] == b'\n' {
            break;
        }
        ensure!(!frame[..used].contains(&b'\n'), "Extra scorer output");
    }
    let line = &frame[..used - 1];
    ensure!(
        line.iter().all(|b| (b' '..=b'~').contains(b))
            && line.iter().find(|&&b| b != b' ') == Some(&b'{'),
        "Invalid scorer frame"
    );
    // Never propagate deserializer diagnostics containing child-controlled text.
    match serde_json::from_slice::<Reply>(line) {
        Ok(Reply::Skip { v: 1, skip: true }) => Ok(None),
        Ok(Reply::Scored {
            v: 1,
            delta,
            token_delta,
            a,
            b,
        }) => {
            let score = Score {
                delta,
                token_delta,
                a,
                b,
            };
            ensure!(score.valid(), "Invalid local scorer values");
            Ok(Some(score))
        }
        _ => bail!("Invalid or incompatible local scorer response"),
    }
}
