//! One private, offline llama-server per standalone clean.
//! On Unix, a separate supervisor owns the server and its directory. Dropping
//! the guard or losing the entire host closes its lifetime pipe. Simultaneous
//! loss of both processes can still leave a server behind.

#[cfg(not(unix))]
use std::path::Path;

#[cfg(not(unix))]
use anyhow::Result;

/// Keep this guard alive until all requests to its endpoint have finished.
#[must_use]
pub struct Standalone {
    endpoint: String,
    #[cfg(unix)]
    child: std::process::Child,
}

impl Standalone {
    pub fn endpoint(&self) -> String {
        self.endpoint.clone()
    }

    #[cfg(not(unix))]
    pub async fn start(
        _executable: &Path,
        _model: &Path,
        _threads: u8,
        _mode: super::ChatMode,
    ) -> Result<Self> {
        anyhow::bail!("Standalone cleaning requires Unix. Use a private server on this platform.")
    }

    #[cfg(not(unix))]
    pub async fn seeing(
        _executable: &Path,
        _model: &Path,
        _projector: &Path,
        _threads: u8,
    ) -> Result<Self> {
        anyhow::bail!("Careful reading of scans runs on macOS and Linux only")
    }

    pub async fn shutdown(self) {
        #[cfg(unix)]
        {
            // Keep ownership inside the blocking task even if the caller cancels.
            let _ = tokio::task::spawn_blocking(move || drop(self)).await;
        }
    }
}

#[cfg(unix)]
mod unix {
    use std::fs::File;
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::Duration;

    use anyhow::{Context, Result, bail, ensure};
    use reqwest::{Client, StatusCode, redirect};
    use tokio::io::AsyncReadExt;
    use tokio::process::ChildStdout;
    use tokio::time::{sleep, timeout};

    use super::super::ChatMode;
    use super::Standalone;
    use crate::studio::supervisor::{LOW_MEMORY, MODE, VERSION};

    const STARTUP_LIMIT: Duration = Duration::from_secs(180);
    const PROBE_LIMIT: Duration = Duration::from_secs(1);
    const POLL_INTERVAL: Duration = Duration::from_millis(200);

    fn regular_file(path: &Path, label: &str) -> Result<PathBuf> {
        let absolute = path
            .canonicalize()
            .with_context(|| format!("Cannot resolve the local {label}"))?;
        ensure!(
            absolute.is_file(),
            "The local {label} must be a regular file"
        );
        Ok(absolute)
    }

    fn weights(path: &Path) -> Result<PathBuf> {
        let path = regular_file(path, "GGUF model")?;
        let mut magic = [0; 4];
        File::open(&path)
            .and_then(|mut file| file.read_exact(&mut magic))
            .context("Cannot read the local GGUF header")?;
        ensure!(&magic == b"GGUF", "The selected model is not a GGUF file");
        Ok(path)
    }

    impl Standalone {
        /// Launch the explicitly selected, trusted executable. Offline flags and
        /// a Unix socket configure llama-server; they are not an OS sandbox.
        pub async fn start(
            executable: &Path,
            model: &Path,
            threads: u8,
            mode: ChatMode,
        ) -> Result<Self> {
            Self::launch(executable, model, None, threads, mode).await
        }

        pub async fn seeing(
            executable: &Path,
            model: &Path,
            projector: &Path,
            threads: u8,
        ) -> Result<Self> {
            Self::launch(
                executable,
                model,
                Some(projector),
                threads,
                ChatMode::Automatic,
            )
            .await
        }

        async fn launch(
            executable: &Path,
            model: &Path,
            projector: Option<&Path>,
            threads: u8,
            mode: ChatMode,
        ) -> Result<Self> {
            ensure!(
                !cfg!(feature = "rank-only"),
                "Starting a model service is disabled in this build"
            );
            ensure!(threads > 0, "Standalone cleaning needs at least one thread");
            let executable = regular_file(executable, "llama-server executable")?;
            ensure!(
                executable.metadata()?.permissions().mode() & 0o111 != 0,
                "The selected llama-server file is not executable"
            );
            let model = weights(model)?;
            let projector = projector.map(weights).transpose()?;

            let child = Command::new(std::env::current_exe()?)
                .env_clear()
                .process_group(0)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .arg(MODE)
                .arg(executable)
                .arg(model)
                .arg(threads.to_string())
                .args((mode == ChatMode::LowMemory).then_some(LOW_MEMORY))
                .args(projector)
                .spawn()
                .context("Cannot launch the local llama-server supervisor")?;
            // Install the guard before any fallible pipe setup or suspension.
            let mut server = Self {
                endpoint: String::new(),
                child,
            };
            timeout(STARTUP_LIMIT, server.wait_ready())
                .await
                .context("Local llama-server was not ready within 180 seconds")??;
            Ok(server)
        }

        async fn wait_ready(&mut self) -> Result<()> {
            let stdout = self
                .child
                .stdout
                .take()
                .context("Missing supervisor pipe")?;
            let mut pipe = ChildStdout::from_std(stdout)?;
            let socket = message(&mut pipe).await?;
            let id = socket
                .strip_prefix("/tmp/librarian-")
                .and_then(|path| path.strip_suffix("/server.sock"))
                .context("Invalid supervisor socket")?;
            ensure!(
                !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()),
                "Invalid supervisor directory"
            );
            self.endpoint = format!("unix://{socket}");
            let client = Client::builder()
                .no_proxy()
                .redirect(redirect::Policy::none())
                .unix_socket(PathBuf::from(socket))
                .timeout(PROBE_LIMIT)
                .build()
                .context("Cannot prepare the standalone health check")?;

            // After announcement, a diagnostic or EOF means startup failed.
            tokio::select! {
                biased;
                result = message(&mut pipe) => {
                    result?;
                    bail!("Unexpected second supervisor announcement")
                }
                () = async {
                    loop {
                        // The URL supplies HTTP framing only, never a TCP destination.
                        let response = client.get("http://localhost/health").send().await;
                        if matches!(response, Ok(reply) if reply.status() == StatusCode::OK) {
                            break;
                        }
                        sleep(POLL_INTERVAL).await;
                    }
                } => Ok(()),
            }
        }
    }

    // Read only through the newline. Never consume a following exit diagnostic.
    async fn message(pipe: &mut ChildStdout) -> Result<String> {
        let mut bytes = [0; 256];
        for end in 0..bytes.len() {
            let byte = pipe
                .read_u8()
                .await
                .context("Local llama-server supervisor exited without a complete response")?;
            if byte == b'\n' {
                let value = std::str::from_utf8(&bytes[..end])?
                    .strip_prefix(VERSION)
                    .context("Incompatible local llama-server supervisor")?;
                if let Some(error) = value.strip_prefix("error ") {
                    bail!("{error}");
                }
                return Ok(value.to_owned());
            }
            bytes[end] = byte;
        }
        bail!("Oversized local llama-server supervisor response")
    }

    impl Drop for Standalone {
        fn drop(&mut self) {
            drop(self.child.stdin.take());
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            stop_group(&self.child);
            let _ = self.child.wait();
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn stop_group(child: &std::process::Child) {
        use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
        use std::time::Instant;

        // Only this guard waits for the leader. NOWAIT pins its ID even if it
        // died before cleaning up. Never signal after reaping or on lost ownership.
        let pid = Pid::from_child(child);
        let options = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT | WaitIdOptions::NOHANG;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match waitid(WaitId::Pid(pid), options) {
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Ok(_) => {
                    let _ = kill_process_group(pid, Signal::KILL);
                    return;
                }
                Err(rustix::io::Errno::INTR) => continue,
                Err(_) => return,
            }
        }
    }
}
