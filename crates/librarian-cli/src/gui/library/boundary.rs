use super::{Config, Location, Mode};
use anyhow::{Context, Result, ensure};
use librarian_native::profile;
use serde::{Deserialize, Serialize};
use std::{fs, io::ErrorKind, path::Path};

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Identity {
    #[cfg(unix)]
    entries: Vec<(u64, u64)>,
    #[cfg(not(unix))]
    entries: Vec<Option<std::time::SystemTime>>,
}

fn checked(path: &Path, directory: bool) -> Result<Option<fs::Metadata>> {
    let info = match path.symlink_metadata() {
        Ok(info) => info,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context("Cannot inspect a workspace file"),
    };
    ensure!(
        if directory {
            info.is_dir()
        } else {
            info.is_file()
        },
        "Unexpected file or link in the workspace. Choose an ordinary workspace folder."
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            directory || info.nlink() == 1,
            "The workspace contains a linked file"
        );
    }
    Ok(Some(info))
}

pub(super) fn inspect(location: &Location) -> Result<()> {
    checked(&location.config, false)?;
    for name in [
        "library.sqlite3",
        "library.sqlite3-wal",
        "library.sqlite3-shm",
        "library.sqlite3-journal",
        "worker.lock",
        "edition-export.lock",
        "verification.json",
        "setup-complete.json",
        "parse-history.json",
    ] {
        checked(&location.root.join(name), false)?;
    }
    for name in ["assets", "engines", "originals", ".librarian-work"] {
        checked(&location.root.join(name), true)?;
    }
    Ok(())
}

impl Identity {
    pub(super) fn capture(location: &Location) -> Result<Self> {
        inspect(location)?;
        let root = &location.root;
        ensure!(
            root.is_absolute() && root.canonicalize()? == *root,
            "The workspace folder has changed"
        );
        let mut entries = Vec::new();
        for path in [
            root.clone(),
            root.join("library.sqlite3"),
            root.join("assets"),
            root.join("originals"),
            root.join("engines"),
        ] {
            let info = path
                .symlink_metadata()
                .context("The workspace has moved or is incomplete")?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                entries.push((info.dev(), info.ino()));
            }
            #[cfg(not(unix))]
            entries.push(info.created().ok());
        }
        Ok(Self { entries })
    }

    pub(super) fn verify(&self, location: &Location) -> Result<()> {
        ensure!(
            Self::capture(location)? == *self,
            "Workspace files changed. Reopen the workspace to continue."
        );
        Ok(())
    }
}

pub(super) fn provider_matches(location: &Location, trusted: bool, config: &Config) -> bool {
    trusted
        && Config::load(&location.config).is_ok_and(|active| {
            profile::provider_fingerprint(&active) == profile::provider_fingerprint(config)
                && serde_json::json!(active.provider.credential)
                    == serde_json::json!(config.provider.credential)
        })
}

pub(super) fn environment_permitted(
    location: &Location,
    trusted: bool,
    provider: &librarian_native::config::Provider,
) -> bool {
    trusted
        && !provider.key_env.is_empty()
        && Config::load(&location.config).is_ok_and(|installed| {
            installed.provider.key_env == provider.key_env
                && installed.provider.base_url.trim_end_matches('/')
                    == provider.base_url.trim_end_matches('/')
        })
}

pub(super) fn check_mode(
    location: &Location,
    trusted: bool,
    mode: Mode,
    config: &Config,
) -> Result<()> {
    if mode == Mode::Clean {
        ensure!(
            provider_matches(location, trusted, config),
            "AI cleaning needs the verified provider in the launch or active profile. Check Librarian Setup before continuing."
        );
    }
    ensure!(
        config.processing.office_renderer.is_none()
            || trusted
                && Config::load(&location.config)?.processing.office_renderer
                    == config.processing.office_renderer,
        "A saved custom Office renderer is unavailable for this selection."
    );
    mode.check(location, config)
}
