use super::{Workspace, boundary, clipped, decode};
use anyhow::{Context, Result, bail, ensure};
use librarian_native::{
    credentials,
    pipeline::selected::{Mode, Selection},
    profile::Location,
    store::Library,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    process::{Command, Stdio},
    time::Duration,
};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

const MAX_LAUNCH: usize = 256 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Launch {
    location: Location,
    identity: boundary::Identity,
    trusted: bool,
    selection: Selection,
}

pub(super) async fn start(workspace: &mut Workspace, mut params: Value) -> Result<Value> {
    let authorize_paths: bool = params
        .as_object_mut()
        .and_then(|p| p.remove("authorize_paths"))
        .map(decode)
        .transpose()?
        .unwrap_or(false);
    let mut selection: Selection = decode(params)?;
    selection.validate()?;
    for requested in &mut selection.jobs {
        let approved = workspace
            .approved
            .get(&requested.id)
            .filter(|job| {
                job.revision == requested.revision && authorize_paths == job.source().is_some()
            })
            .context(
                "Review and confirm each saved source and destination before starting these jobs.",
            )?;
        *requested = approved.clone();
    }
    let mut reviewed = Vec::new();
    let mut command = Command::new(std::env::current_exe()?);
    command
        .arg("gui-worker")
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
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    for reference in &selection.jobs {
        let job = workspace
            .library
            .job(reference.id)
            .context("Selected job was not found")?;
        let config = workspace.library.config(reference.id)?;
        reference.verify(&workspace.library, &job, &config)?;
        boundary::check_mode(
            &workspace.location,
            workspace.trusted,
            selection.mode,
            &config,
        )?;
        reviewed.push((reference.id, std::path::PathBuf::from(job.destination)));
        if selection.mode == Mode::Clean {
            credentials::attach_session(&mut command, &config.provider)?;
        }
    }
    let descriptor = serde_json::to_vec(&Launch {
        location: workspace.location.clone(),
        identity: workspace.identity.clone(),
        trusted: workspace.trusted,
        selection,
    })?;
    ensure!(descriptor.len() <= MAX_LAUNCH, "Select a smaller batch");
    let mut child = tokio::process::Command::from(command)
        .spawn()
        .context("Cannot launch the selected worker. Queued jobs have been kept.")?;
    let mut input = child.stdin.take().context("Cannot reach the worker")?;
    let output = child
        .stdout
        .take()
        .context("Cannot read the worker reply")?;
    tokio::spawn(async move {
        let _ = child.wait().await;
    });
    input
        .write_all(&descriptor)
        .await
        .context("The worker closed before accepting the batch")?;
    drop(input);
    let mut response = String::new();
    let mut reply = BufReader::new(output.take(65536));
    tokio::time::timeout(Duration::from_secs(45), reply.read_line(&mut response))
        .await
        .context("Worker status is unknown. Refresh jobs before trying again.")??;
    let result: Value = serde_json::from_str(&response)
        .context("No worker receipt. Refresh jobs before trying again.")?;
    if let Some(error) = result["error"].as_str() {
        bail!("{error}");
    }
    ensure!(
        result["started"].is_array(),
        "Invalid launch receipt. Refresh jobs."
    );
    for (id, destination) in reviewed {
        workspace.approved.remove(&id);
        workspace.destinations.insert(id, destination);
    }
    Ok(result)
}

fn acknowledge(value: Value) -> Result<()> {
    let mut output = io::stdout().lock();
    writeln!(output, "{value}")?;
    output.flush()?;
    Ok(())
}

fn read_launch() -> Result<(Launch, Library)> {
    let mut data = Vec::new();
    io::stdin()
        .lock()
        .take((MAX_LAUNCH + 1) as u64)
        .read_to_end(&mut data)?;
    ensure!(data.len() <= MAX_LAUNCH, "Invalid launch size");
    let launch: Launch =
        serde_json::from_slice(&data).context("Invalid selected worker request")?;
    launch.selection.validate()?;
    launch.identity.verify(&launch.location)?;
    let library = Library::open_for_gui(&launch.location.root, launch.trusted)
        .context("Cannot reopen the selected workspace")?;
    launch.identity.verify(&launch.location)?;
    for job in &launch.selection.jobs {
        let config = library.config(job.id)?;
        job.verify(&library, &library.job(job.id)?, &config)?;
        boundary::check_mode(
            &launch.location,
            launch.trusted,
            launch.selection.mode,
            &config,
        )?;
    }
    Ok((launch, library))
}

pub async fn worker() -> Result<()> {
    let (launch, library) = match read_launch() {
        Ok(data) => data,
        Err(error) => return acknowledge(json!({"error":clipped(&error.to_string(),4096)})),
    };
    let mode = launch.selection.mode;
    let batch = match launch.selection.reserve(&library, &launch.location) {
        Ok(batch) => batch,
        Err(error) => return acknowledge(json!({"error":clipped(&error.to_string(),4096)})),
    };
    acknowledge(json!({"started":batch.ids(),"mode":mode,"continues_after_close":true}))?;
    batch.run().await
}
