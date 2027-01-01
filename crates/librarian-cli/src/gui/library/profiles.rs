use super::{
    Config, Location, Workspace, boundary::Identity, decode, empty, profile, reader, token,
};
use anyhow::{Context, Result, ensure};
use librarian_native::config::default_library;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    location: Location,
    identity: Identity,
    config: String,
}

fn config_digest(location: &Location) -> Result<String> {
    let mut file = reader::regular_file(&location.config)?;
    ensure!(
        file.metadata()?.len() <= 4 * 1024 * 1024,
        "The profile configuration is too large"
    );
    Ok(blake3::Hasher::new()
        .update_reader(&mut file)?
        .finalize()
        .to_hex()
        .to_string())
}

impl Entry {
    fn verify(&self) -> Result<()> {
        self.identity.verify(&self.location)?;
        ensure!(
            config_digest(&self.location)? == self.config,
            "Settings changed outside this app. Open the folder for local reading or start Librarian with its current profile."
        );
        Ok(())
    }
}

fn directory() -> Result<PathBuf> {
    let home = default_library();
    ensure!(
        home.is_absolute(),
        "Cannot locate the system profile directory"
    );
    Ok(home.with_file_name("ai.nampara.librarian-desk"))
}

fn load() -> Result<Vec<Entry>> {
    let path = directory()?.join("profiles.json");
    if !path.try_exists()? {
        return Ok(vec![]);
    }
    let file = reader::regular_file(&path)?;
    ensure!(
        file.metadata()?.len() <= 1024 * 1024,
        "The profile list is too large"
    );
    serde_json::from_reader(std::io::BufReader::new(file))
        .context("Cannot read the remembered profiles")
}

fn change(f: impl FnOnce(&mut Vec<Entry>) -> Result<()>) -> Result<()> {
    let root = directory()?;
    librarian_native::studio::check_output_folder(&root)?;
    fs::create_dir_all(&root)?;
    ensure!(
        root.symlink_metadata()?.is_dir(),
        "Choose an ordinary profile directory"
    );
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("profiles.lock"))?;
    lock.try_lock()
        .context("Profiles are changing in another window. Try again.")?;
    let mut entries = load()?;
    f(&mut entries)?;
    ensure!(
        entries.len() <= 64,
        "Forget an unused profile before adding another."
    );
    profile::write_json(&root.join("profiles.json"), &entries)
}

fn remember(entries: &mut Vec<Entry>, location: &Location, identity: &Identity) -> Result<()> {
    identity.verify(location)?;
    entries.retain(|entry| &entry.location != location);
    entries.insert(
        0,
        Entry {
            id: token(),
            location: location.clone(),
            identity: identity.clone(),
            config: config_digest(location)?,
        },
    );
    Ok(())
}

pub(super) fn prepare(root: &Path) -> Result<Workspace> {
    if !root.try_exists()? {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(root)?;
    }
    ensure!(
        root.canonicalize()? == root
            && root.is_dir()
            && fs::read_dir(root)?
                .all(|item| item.is_ok_and(|e| e.file_name() == ".DS_Store" && e.path().is_file())),
        "Choose an empty folder for a new profile. Use Open to read an existing library."
    );
    let location = Location::for_root(root.to_owned());
    let config = toml::to_string_pretty(&Config::default())?;
    let db = root.join("library.sqlite3");
    for name in ["assets", "originals", "engines"] {
        fs::create_dir(root.join(name))?;
    }
    fs::File::create_new(&db)?;
    librarian_native::write_new_file(&location.config, config.as_bytes())?;
    let identity = Identity::capture(&location)?;
    {
        let _safe = Workspace::open(location.clone(), false, false)?;
    }
    identity.verify(&location)?;
    ensure!(
        fs::read_to_string(&location.config)? == config
            && fs::read_dir(root.join("engines"))?.next().is_none(),
        "The new profile changed during setup. Open it for local reading."
    );
    let w = Workspace::open(location, false, true)?;
    identity.verify(&w.location)?;
    Ok(w)
}

pub(super) fn open(id: &str, root: &Path) -> Result<Workspace> {
    let entry = load()?
        .into_iter()
        .find(|e| e.id == id && e.location.root == root)
        .context("This profile changed. Reopen the profile list.")?;
    entry.verify()?;
    let w = Workspace::open(entry.location.clone(), false, true)?;
    entry.verify()?;
    Ok(w)
}

pub(super) fn remember_current(w: &Workspace) -> Result<()> {
    ensure!(w.trusted, "Choose a known profile before remembering it.");
    change(|entries| remember(entries, &w.location, &w.identity))
}

pub(super) fn refresh(w: &Workspace) -> Result<()> {
    if w.trusted
        && load()?
            .iter()
            .any(|e| e.location == w.location && e.identity == w.identity)
    {
        change(|entries| {
            if let Some(e) = entries
                .iter_mut()
                .find(|e| e.location == w.location && e.identity == w.identity)
            {
                e.config = config_digest(&w.location)?;
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Forget {
    id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Activate {
    previous: Location,
}

pub(super) fn list(current: Option<&Workspace>) -> Result<Value> {
    let active = Location::active()?;
    let entries=load()?.into_iter().map(|e|{
        let selected=current.is_some_and(|w|w.trusted && w.location==e.location && e.identity==w.identity);
        json!({"id":e.id,"root":e.location.root,"active":active==e.location,"selected":selected})
    }).collect::<Vec<_>>();
    Ok(
        json!({"active":active,"current":current.is_some_and(|w|w.trusted && w.location==active),"saved":entries}),
    )
}

pub(super) fn request(current: Option<&Workspace>, action: &str, params: Value) -> Result<Value> {
    match action {
        "profiles" => empty(&params)?,
        "profile_forget" => {
            let forget: Forget = decode(params)?;
            change(|entries| {
                let pos = entries
                    .iter()
                    .position(|e| e.id == forget.id)
                    .context("This profile is no longer saved.")?;
                ensure!(
                    entries[pos].location != Location::active()?,
                    "Choose a different default before forgetting this one."
                );
                entries.remove(pos);
                Ok(())
            })?;
        }
        "profile_remember" => {
            empty(&params)?;
            remember_current(current.context("Open the profile first")?)?;
        }
        "profile_activate" => {
            let a: Activate = decode(params)?;
            let w = current
                .filter(|w| w.trusted)
                .context("Open a launch or remembered profile first.")?;
            w.identity.verify(&w.location)?;
            change(|entries| {
                let previous = Location::active()?;
                ensure!(
                    previous == a.previous,
                    "The active profile changed. Check again before switching."
                );
                if previous != w.location && previous.established() {
                    let identity = Identity::capture(&previous).context(
                        "Cannot preserve the previous active profile. Reopen it before switching.",
                    )?;
                    remember(entries, &previous, &identity)?;
                }
                remember(entries, &w.location, &w.identity)
            })?;
            ensure!(
                Location::active()? == a.previous,
                "The active profile changed. Check again before switching."
            );
            w.location.activate()?;
        }
        _ => anyhow::bail!("Unknown profile action"),
    }
    list(current)
}
