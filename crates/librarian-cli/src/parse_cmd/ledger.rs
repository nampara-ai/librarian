use super::{
    Parsed, PreservedRead, ReadError,
    plan::{self, Item},
    worker::Spot,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{File, Metadata},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

pub const NAME: &str = "librarian-parse.jsonl";
// Bound buffering even if a damaged file contains no line breaks.
const MAX_RECORD: u64 = 16 * 1024 * 1024;

// Check each component before descending. A dangling link is an existing
// entry, and inspection errors other than a missing entry must stop the run.
fn inspect(path: &Path) -> Result<Option<Metadata>> {
    let info = match path.symlink_metadata() {
        Ok(info) => info,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| format!("Cannot inspect {}", path.display()));
        }
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        ensure!(
            info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Refusing a redirected parse path at {}",
            path.display()
        );
    }
    Ok(Some(info))
}

pub(super) fn directory(path: &Path) -> Result<bool> {
    let Some(info) = inspect(path)? else {
        return Ok(false);
    };
    ensure!(
        info.is_dir(),
        "Expected an ordinary folder at {}",
        path.display()
    );
    Ok(true)
}

#[cfg(unix)]
type Identity = (u64, u64);
#[cfg(windows)]
type Identity = (u32, u32, u32);

#[cfg(unix)]
fn identity(info: &Metadata, path: &Path) -> Result<Identity> {
    use std::os::unix::fs::MetadataExt;
    ensure!(
        info.is_file() && info.nlink() == 1,
        "Refusing a linked or special file at {}",
        path.display()
    );
    Ok((info.dev(), info.ino()))
}

#[cfg(windows)]
fn identity(file: &File, path: &Path) -> Result<Identity> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_TYPE_DISK, GetFileInformationByHandle, GetFileType,
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    let handle = file.as_raw_handle();
    // SAFETY: the borrowed file keeps the handle live and info is writable.
    let disk = unsafe { GetFileType(handle) == FILE_TYPE_DISK };
    ensure!(disk, "Expected a disk file at {}", path.display());
    // SAFETY: the handle and output buffer remain valid for this call.
    if unsafe { GetFileInformationByHandle(handle, &mut info) } == 0 {
        return Err(io::Error::last_os_error())
            .with_context(|| format!("Cannot inspect {}", path.display()));
    }
    ensure!(
        info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY) == 0
            && info.nNumberOfLinks == 1,
        "Refusing a linked parse file at {}",
        path.display()
    );
    Ok((
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ))
}

pub(super) fn regular(path: &Path) -> Result<Option<Identity>> {
    let Some(info) = inspect(path)? else {
        return Ok(None);
    };
    #[cfg(unix)]
    {
        identity(&info, path).map(Some)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        };
        ensure!(
            info.is_file(),
            "Expected an ordinary file at {}",
            path.display()
        );
        let file = File::options()
            .access_mode(FILE_READ_ATTRIBUTES)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        identity(&file, path).map(Some)
    }
}

// The same handle owns the lock, reads the history and appends the next batch.
// Never remove the lock target on exit: a waiter could already have it open.
struct Destination {
    folder: PathBuf,
    file: File,
    // A Unix name can be unlinked even while its file is locked. Keep
    // ownership of the directory if someone moves the ledger mid-run.
    #[cfg(unix)]
    _directory: File,
}

fn lock(file: &File, path: &Path) -> Result<()> {
    file.try_lock().with_context(|| {
        format!(
            "Cannot lock {} for parsing. Another parse may be using this output folder",
            path.display()
        )
    })
}

impl Destination {
    fn open(folder: &Path) -> Result<Self> {
        let folder: PathBuf = folder.components().collect();
        ensure!(
            directory(&folder)?,
            "Missing output folder {}",
            folder.display()
        );
        let path = folder.join(NAME);
        #[cfg(unix)]
        let (root, file) = {
            use rustix::fs::{Mode, OFlags, open, openat};
            let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
            let root = File::from(
                open(
                    folder.as_path(),
                    flags | OFlags::DIRECTORY | OFlags::RDONLY,
                    Mode::empty(),
                )
                .with_context(|| format!("Cannot open {}", folder.display()))?,
            );
            lock(&root, &folder)?;
            regular(&path)?;
            let ledger = openat(
                &root,
                NAME,
                flags | OFlags::RDWR | OFlags::CREATE,
                Mode::RUSR | Mode::WUSR,
            )
            .with_context(|| format!("Cannot open {}", path.display()))?;
            (root, File::from(ledger))
        };
        #[cfg(windows)]
        let file = {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::{
                FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE,
            };
            regular(&path)?;
            // Deny deletion and renaming for the lifetime of the lock.
            File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .open(&path)
                .with_context(|| format!("Cannot open {}", path.display()))?
        };
        lock(&file, &path)?;
        let destination = Self {
            folder,
            file,
            #[cfg(unix)]
            _directory: root,
        };
        destination.verify()?;
        Ok(destination)
    }

    fn verify(&self) -> Result<()> {
        let path = self.folder.join(NAME);
        ensure!(
            directory(&self.folder)?,
            "The parse output folder disappeared"
        );
        let current = regular(&path)?.context("The parse ledger disappeared")?;
        #[cfg(unix)]
        let held = identity(&self.file.metadata()?, &path)?;
        #[cfg(windows)]
        let held = identity(&self.file, &path)?;
        ensure!(
            current == held,
            "The parse ledger was replaced at {}",
            path.display()
        );
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Line {
    source: String,
    // Keep the display spelling for operators. Distinct local paths can
    // collapse to the same replacement characters in that spelling.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_units: Option<Vec<u16>>,
    status: String,
    program: String,
    settings: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    result: Option<Parsed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attempt: Option<Box<PreservedRead>>,
}

pub(super) struct Recipes {
    pub(super) drawn: String,
    pub(super) office: String,
}

impl Recipes {
    fn for_source(&self, source: &Path) -> &str {
        if super::parse::drawn(source) {
            &self.drawn
        } else {
            &self.office
        }
    }
}

pub struct Ledger {
    destination: Option<Destination>,
    recipes: Recipes,
    known: HashMap<Spot, Line>,
}

fn absolute(source: &Path) -> PathBuf {
    std::path::absolute(source).unwrap_or_else(|_| source.to_owned())
}

fn key(source: &Path) -> Spot {
    absolute(source).as_path().into()
}

impl Destination {
    fn load(&self) -> Result<HashMap<Spot, Line>> {
        enum Tail {
            Complete,
            MissingNewline,
            Interrupted(u64),
        }

        let length = self.file.metadata()?.len();
        let mut known: HashMap<Spot, Line> = HashMap::new();
        let mut owners = HashMap::new();
        let mut reader = BufReader::new(&self.file);
        let mut bytes = Vec::new();
        let mut offset = 0;
        let mut tail = Tail::Complete;
        for number in 1_u64.. {
            bytes.clear();
            let count = (&mut reader)
                .take(MAX_RECORD + 1)
                .read_until(b'\n', &mut bytes)?;
            if count == 0 {
                break;
            }
            let terminated = bytes.ends_with(b"\n");
            ensure!(
                terminated || count as u64 <= MAX_RECORD,
                "Record {number} in {NAME} is too large"
            );
            let line = match serde_json::from_slice::<Line>(&bytes) {
                Ok(line) => line,
                Err(error) if !terminated && error.is_eof() => {
                    tail = Tail::Interrupted(offset);
                    break;
                }
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("Invalid record {number} in {NAME}"));
                }
            };
            match line.status.as_str() {
                "parsed" | "degraded"
                    if line.error.is_none()
                        && line
                            .result
                            .as_ref()
                            .is_some_and(|v| v.status() == line.status) =>
                {
                    // Only the last successful writer of a pair can reuse it.
                    // A failure neither transfers ownership nor loses a retry.
                    let identity = match &line.source_units {
                        Some(units) => Spot::Units(units.clone()),
                        None => Spot::Text(line.source.clone()),
                    };
                    if let Some(old) = known.remove(&identity) {
                        owners.remove(&plan::folded(Path::new(&old.name)));
                    }
                    if !line.name.is_empty() {
                        let destination = plan::folded(Path::new(&line.name));
                        if let Some(other) = owners.insert(destination, identity.clone()) {
                            known.remove(&other);
                        }
                        known.insert(identity, line);
                    }
                }
                "failed" if line.result.is_none() => {}
                _ => bail!("Inconsistent record {number} in {NAME}"),
            }
            if !terminated {
                tail = Tail::MissingNewline;
                break;
            }
            offset += count as u64;
        }
        for line in known.values() {
            plan::check_output(&self.folder, Path::new(&line.name))?;
        }
        // Repair only after the history and its destinations have passed
        // validation. Keep a complete final value even without its delimiter.
        self.verify()?;
        ensure!(
            self.file.metadata()?.len() == length,
            "{NAME} changed while loading"
        );
        match tail {
            Tail::Complete => {}
            Tail::MissingNewline => self.append(b"\n")?,
            Tail::Interrupted(at) => {
                self.file.set_len(at)?;
                self.file.sync_data()?;
            }
        }
        Ok(known)
    }

    fn append(&self, bytes: &[u8]) -> Result<()> {
        self.verify()?;
        let mut file = &self.file;
        file.seek(SeekFrom::End(0))?;
        file.write_all(bytes)?;
        file.sync_data()?;
        Ok(())
    }
}

impl Ledger {
    /// Name inputs against the locked journal when one exists. For a
    /// new batch, reject an unsafe mirrored destination before creating
    /// even an empty journal in the user's output directory.
    pub fn plan(
        folder: Option<&Path>,
        recipes: Recipes,
        sources: Vec<PathBuf>,
        base: Option<&Path>,
    ) -> Result<(Self, Vec<Item>)> {
        let fresh = match folder {
            Some(dir) => regular(&dir.join(NAME))?.is_none(),
            None => false,
        };
        let mut ledger = Self::open(if fresh { None } else { folder }, recipes)?;
        let items = plan::named(sources, base, &ledger);
        if let Some(dir) = folder {
            let check = || -> Result<()> {
                for item in &items {
                    plan::check_output(dir, &item.name)?;
                }
                Ok(())
            };
            check()?;
            if fresh {
                let destination = Destination::open(dir)?;
                // A competing run may have claimed names between discovery
                // and the lock. Never append a plan computed from stale data.
                ensure!(
                    destination.file.metadata()?.len() == 0,
                    "A parse started in {} during planning. Retry with the current journal.",
                    dir.display()
                );
                check()?;
                ledger.destination = Some(destination);
            }
        }
        Ok((ledger, items))
    }

    fn open(folder: Option<&Path>, recipes: Recipes) -> Result<Self> {
        let destination = folder.map(Destination::open).transpose()?;
        let known = match &destination {
            Some(destination) => destination.load()?,
            None => HashMap::new(),
        };
        Ok(Self {
            destination,
            recipes,
            known,
        })
    }

    pub(super) fn verify(&self) -> Result<()> {
        if let Some(destination) = &self.destination {
            destination.verify()?;
        }
        Ok(())
    }

    pub fn name(&self, source: &Path) -> Option<PathBuf> {
        Some(PathBuf::from(&self.known.get(&key(source))?.name))
    }

    pub(super) fn names(&self) -> impl Iterator<Item = &Path> {
        self.known.values().map(|line| Path::new(&line.name))
    }

    // Pair ownership survives a change of program, settings or installed
    // readers. Only the current recipe may reuse or upgrade its output.
    fn owner(&self, source: &Path) -> Option<(&Parsed, bool)> {
        let line = self.known.get(&key(source))?;
        let result = line.result.as_ref()?;
        result.source_blake3.as_ref()?;
        result.markdown_blake3.as_ref()?;
        result.layout_blake3.as_ref()?;
        Some((
            result,
            line.settings == self.recipes.for_source(source)
                && line.program == env!("CARGO_PKG_VERSION"),
        ))
    }

    pub fn earlier(&self, source: &Path) -> Option<&Parsed> {
        let (record, settings_match) = self.owner(source)?;
        settings_match.then_some(record)
    }

    pub fn complete(&self, source: &Path) -> Option<(&Parsed, bool)> {
        self.owner(source).filter(|(result, _)| {
            result.degradation.is_none()
                && result.note.is_none()
                && result.unread_pages.is_empty()
                && result.unavailable_source_pages.is_empty()
        })
    }

    pub fn settled(&self, source: &Path) -> Option<&Parsed> {
        let (record, settings_match) = self.complete(source)?;
        settings_match.then_some(record)
    }

    pub fn write<'a>(
        &mut self,
        lines: impl IntoIterator<Item = (&'a Item, Result<&'a Parsed, &'a ReadError>)>,
    ) -> Result<()> {
        let Some(destination) = &self.destination else {
            return Ok(());
        };
        let mut bytes = Vec::new();
        for (item, result) in lines {
            let path = absolute(&item.source);
            let (source, source_units) = match Spot::from(path.as_path()) {
                Spot::Text(text) => (text, None),
                Spot::Units(units) => (path.display().to_string(), Some(units)),
            };
            let line = Line {
                source,
                source_units,
                status: result.map_or("failed", Parsed::status).into(),
                program: env!("CARGO_PKG_VERSION").into(),
                settings: self.recipes.for_source(&item.source).to_owned(),
                name: item.name.to_string_lossy().into_owned(),
                error: result.err().map(|e| e.message.clone()),
                attempt: result.err().and_then(|e| e.attempt.clone()),
                result: result.ok().cloned(),
            };
            let start = bytes.len();
            serde_json::to_writer(&mut bytes, &line)?;
            ensure!(
                (bytes.len() - start) as u64 <= MAX_RECORD,
                "Parse record is too large for {NAME}"
            );
            bytes.push(b'\n');
        }
        if !bytes.is_empty() {
            destination.append(&bytes)?;
        }
        Ok(())
    }
}
