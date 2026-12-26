//! Internal Unix entry point. Only the host holds the write end of stdin.

use std::io::{self, IsTerminal, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{ExitCode, Stdio};

use anyhow::{Context, Result, ensure};
use tokio::process::Command;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::oneshot;

pub(super) const MODE: &str = "__serve-model";
pub(super) const VERSION: &str = "librarian-supervisor/1 ";

/// Dispatch before building the host runtime, parsing options or opening a profile.
pub fn supervise_if_requested() -> Option<ExitCode> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != MODE {
        return None;
    }
    let result = (|| -> Result<()> {
        ensure!(
            !cfg!(feature = "rank-only"),
            "Model serving is disabled in rank-only builds"
        );
        ensure!(!io::stdin().is_terminal(), "Expected a host pipe");
        let executable = PathBuf::from(args.next().context("Missing executable")?);
        let model = PathBuf::from(args.next().context("Missing model")?);
        let threads = args
            .next()
            .and_then(|arg| arg.to_str()?.parse::<u8>().ok())
            .context("Missing thread count")?;
        let projector = args.next().map(PathBuf::from);
        ensure!(
            executable.is_absolute()
                && model.is_absolute()
                && projector.as_ref().is_none_or(|path| path.is_absolute())
                && threads > 0
                && args.next().is_none(),
            "Invalid supervisor arguments"
        );
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(serve(executable, model, projector, threads))
    })();
    Some(match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stdout(), "{VERSION}error {error}");
            ExitCode::FAILURE
        }
    })
}

async fn serve(
    executable: PathBuf,
    model: PathBuf,
    projector: Option<PathBuf>,
    threads: u8,
) -> Result<()> {
    let mut term = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut hangup = signal(SignalKind::hangup())?;
    let (tx, host_gone) = oneshot::channel::<()>();
    // Never join this reader: the server can exit while the host is still alive.
    std::thread::Builder::new().spawn(move || {
        // No payload is expected. EOF, an error or unexpected data all stop us.
        let _ = io::stdin().read_exact(&mut [0]);
        drop(tx);
    })?;

    // Keep sockaddr_un short even on macOS with a long TMPDIR. Never remove a
    // directory supplied by the caller.
    let directory = tempfile::Builder::new()
        .prefix("librarian-")
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp")
        .context("Cannot create the private standalone directory")?;
    let home = directory.path();
    let socket = home.join("server.sock");
    let mut server = Command::new(executable)
        .env_clear()
        .env("HOME", home)
        .env("TMPDIR", home)
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .arg("--model")
        .arg(model)
        .args(
            projector
                .into_iter()
                .flat_map(|path| ["--mmproj".into(), path]),
        )
        .args(["--alias", "librarian", "--host"])
        .arg(&socket)
        .args(["--offline", "--no-ui", "--no-slots", "--no-agent"])
        .args(["--parallel", "1", "--threads"])
        .arg(threads.to_string())
        .args([
            "--ctx-size",
            "4096",
            "--reasoning",
            "off",
            "--cache-ram",
            "0",
        ])
        .kill_on_drop(true)
        .spawn()
        .context("Cannot launch the local llama-server")?;

    let mut exited = None;
    if writeln!(io::stdout(), "{VERSION}{}", socket.display()).is_ok() {
        tokio::select! {
            _ = host_gone => {}
            _ = term.recv() => {}
            _ = interrupt.recv() => {}
            _ = hangup.recv() => {}
            status = server.wait() => exited = status.ok(),
        }
    }
    if exited.is_none() {
        let _ = server.start_kill();
        server.wait().await?;
    }
    directory.close()?;
    if let Some(status) = exited {
        anyhow::bail!("Local llama-server exited before readiness ({status})");
    }
    Ok(())
}
