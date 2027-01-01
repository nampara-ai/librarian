//! Restricted Studio entry point. No library or runtime profile is opened.
mod proof;
mod studio;
// The shared terminal modules also contain controls for the full application.
#[allow(dead_code)]
mod theme;
#[allow(dead_code)]
mod ui;

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use std::{
    env,
    io::{self, IsTerminal},
    process::ExitCode,
};

#[derive(Parser)]
#[command(
    name = "librarian",
    version,
    about = "Create and edit local PDF Studio projects"
)]
struct Cli {
    /// Print JSON in place of text where a command prints text.
    #[arg(long, global = true)]
    json: bool,
    /// Return a bounded failure code on stdout for a single JSON job.
    #[arg(long, requires = "json")]
    job_errors: bool,
    /// Stop a running job when its dedicated, otherwise idle stdin pipe closes.
    #[cfg(target_os = "macos")]
    #[arg(long)]
    watch_host: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a local editable PDF project with source, blocks, schemas and raw Markdown.
    ///
    /// Use --json for per-project wall times in stages_ms, from setup to publication.
    Rip(studio::Rip),
    /// Inspect, edit, undo, preview and publish an editable PDF project.
    Studio {
        #[command(subcommand)]
        action: studio::Action,
    },
}

// A private pipe is quiet while the host is alive. Any input, EOF, HUP
// or error revokes the job. Never consume a byte or change inherited flags.
#[cfg(target_os = "macos")]
fn host_disconnected() -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let input = io::stdin();
    let mut fds = [PollFd::new(&input, PollFlags::IN)];
    let now = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    loop {
        match poll(&mut fds, Some(&now)) {
            Err(rustix::io::Errno::INTR) => continue,
            Ok(0) => return false,
            _ => return true,
        }
    }
}

impl Cli {
    fn from_terminal() -> Self {
        if env::args_os().len() == 1 && io::stdin().is_terminal() && io::stdout().is_terminal() {
            return Self {
                json: false,
                job_errors: false,
                #[cfg(target_os = "macos")]
                watch_host: false,
                command: Command::Studio {
                    action: studio::Action::Desk { project: None },
                },
            };
        }
        Self::parse()
    }

    async fn run(self) -> Result<u8> {
        #[cfg(target_os = "macos")]
        if self.watch_host {
            use std::os::{fd::AsFd, unix::fs::FileTypeExt};
            use studio::Action;
            ensure!(
                matches!(
                    &self.command,
                    Command::Rip(_)
                        | Command::Studio {
                            action: Action::Reread(_)
                                | Action::Recover(_)
                                | Action::CheckHeld(_)
                                | Action::CheckNumbers(_)
                                | Action::Clean(_)
                                | Action::Export { .. }
                        }
                ),
                "--watch-host supports rip, studio recover, studio reread, studio check-held, studio check-numbers, studio clean and studio export only"
            );
            let input = std::fs::File::from(io::stdin().as_fd().try_clone_to_owned()?);
            ensure!(
                input.metadata()?.file_type().is_fifo(),
                "--watch-host needs a dedicated stdin pipe"
            );
            librarian_native::studio::host::watch(host_disconnected)?;
        }
        let executable = env::current_exe().context("Cannot locate the Studio executable")?;
        ensure!(
            executable.is_absolute(),
            "Studio executable path is not absolute"
        );
        let root = executable
            .parent()
            .context("Studio executable has no parent directory")?;
        match self.command {
            Command::Rip(args) => args.run(root, self.json, self.job_errors).await,
            Command::Studio { action } => action.run(root, self.json).await,
        }
    }
}

fn main() -> ExitCode {
    let code = dispatch();
    librarian_native::inference::shutdown();
    code
}

fn dispatch() -> ExitCode {
    librarian_native::studio::restrict_discovery();
    if let Some(code) = librarian_native::studio::ink_worker_if_requested() {
        return code;
    }
    #[cfg(unix)]
    if let Some(code) = librarian_native::studio::supervisor::supervise_if_requested() {
        return code;
    }
    cli_main()
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn cli_main() -> ExitCode {
    let cli = Cli::from_terminal();
    let job_errors = cli.job_errors;
    if job_errors && matches!(&cli.command, Command::Studio { action } if !action.is_job()) {
        studio::job::emit("unsupported_job");
        return ExitCode::FAILURE;
    }
    match cli.run().await {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            // Studio owns internal pipes as well as stdout. A worker can
            // disconnect while a frame is in flight, before any output exists.
            if error.is::<ui::SaveExit>() {
                return ExitCode::SUCCESS;
            }
            if job_errors {
                studio::job::emit_error(&error);
                return ExitCode::FAILURE;
            }
            if !studio::job::stderr_unavailable(&error) {
                use std::io::Write;
                let _ = writeln!(io::stderr().lock(), "error: {error:#}");
            }
            ExitCode::FAILURE
        }
    }
}
