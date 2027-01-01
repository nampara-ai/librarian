use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
    time::SystemTime,
};

// A file accepted under a previous manifest must also meet the digest
// recorded by the current one. Include replacement identity on Unix.
#[derive(Eq, PartialEq, Hash)]
struct Seen {
    path: PathBuf,
    bytes: u64,
    modified: Option<SystemTime>,
    expected: String,
    #[cfg(unix)]
    change: (u64, u64, i64, i64),
}

impl Seen {
    fn new(path: &Path, state: &std::fs::Metadata, expected: &str) -> Self {
        Self {
            path: path.to_path_buf(),
            bytes: state.len(),
            modified: state.modified().ok(),
            expected: expected.to_owned(),
            #[cfg(unix)]
            change: {
                use std::os::unix::fs::MetadataExt;
                (state.dev(), state.ino(), state.ctime(), state.ctime_nsec())
            },
        }
    }
}
static VERIFIED: LazyLock<Mutex<HashSet<Seen>>> = LazyLock::new(Mutex::default);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetSpec {
    pub name: String,
    pub url: String,
    pub sha256: String,
    pub archive: String,
    pub folder: String,
    /// When not empty, only these entries of the archive are installed, each at
    /// the path given. Every entry named must be present.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub members: std::collections::BTreeMap<String, String>,
    /// SHA-256 values of earlier archives that held the same files. An engine
    /// installed from one of them is accepted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaces: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub upgrades: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Part {
    pub url: String,
    pub sha256: String,
    pub path: String,
}

impl AssetSpec {
    fn accepts(&self, installed: &str) -> bool {
        installed == self.sha256
            || self.replaces.iter().any(|old| old == installed)
            || self.upgrades.iter().any(|old| old == installed)
    }

    /// Where an archive entry is installed, or `None` when it is not installed.
    fn target(&self, entry: &Path) -> Option<PathBuf> {
        if self.members.is_empty() {
            return Some(entry.to_owned());
        }
        let name = entry.to_string_lossy().replace('\\', "/");
        self.members.get(&name).map(PathBuf::from)
    }
}

pub fn defaults() -> Result<Vec<AssetSpec>> {
    #[derive(Deserialize)]
    struct Manifest {
        platforms: std::collections::BTreeMap<String, Vec<AssetSpec>>,
        common: Vec<AssetSpec>,
        structure: Vec<AssetSpec>,
    }
    let mut manifest: Manifest = serde_json::from_str(include_str!("engine-assets.json"))?;
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let mut specs = manifest
        .platforms
        .remove(&platform)
        .context("Engine bundle unavailable for this OS/architecture")?;
    specs.extend(manifest.common);
    specs.extend(manifest.structure);
    Ok(specs)
}

/// Engine folders, of those named, that are neither installed in the
/// workspace nor supplied beside the program. Presence only; `locate`
/// verifies checksums when an engine is used.
pub fn missing(root: &Path, folders: &[&str]) -> Vec<String> {
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("engines")));
    folders
        .iter()
        .filter(|folder| {
            (crate::config::preview_runtime().is_some()
                || !root.join(folder).join("manifest.json").is_file())
                && !bundled
                    .as_ref()
                    .is_some_and(|dir| dir.join(folder).join("manifest.json").is_file())
        })
        .map(|folder| (*folder).to_owned())
        .collect()
}

const LARGEST: u64 = 2 << 30;
pub const PDF: &[&str] = &["pdfium"];
pub const ALL: &[&str] = &["pdfium", "onnxruntime", "det", "rec"];
pub const LANGUAGES: &[&str] = &[
    "rec-quick",
    "rec-cyrillic",
    "rec-arabic",
    "rec-devanagari",
    "rec-korean",
    "rec-thai",
    "rec-tamil",
    "rec-telugu",
    "rec-greek",
];
pub const STRUCTURE: &[&str] = &[
    "onnxruntime",
    "layout",
    "table-encoder",
    "table-decoder",
    "table-boxes",
];

pub const CAREFUL: &[&str] = &["vision"];

pub async fn install(root: &Path, progress: impl Fn(&str, u64, Option<u64>)) -> Result<()> {
    install_selected(root, &[ALL, LANGUAGES].concat(), progress).await
}

/// A direct installer command permits upgrades. Onboarding may only
/// supply the folders that the user saw missing and approved.
#[derive(Clone, Copy)]
enum Delivery<'a> {
    Explicit,
    Missing(&'a std::sync::atomic::AtomicBool),
}

impl Delivery<'_> {
    fn check(self) -> Result<()> {
        if let Self::Missing(cancel) = self
            && cancel.load(std::sync::atomic::Ordering::Relaxed)
        {
            bail!("Engine installation cancelled");
        }
        Ok(())
    }
}

/// Install exactly the approved missing folders. Files that appeared
/// after the prompt are for local verification, never replacement.
pub async fn install_missing(
    root: &Path,
    approved: &[String],
    cancel: &std::sync::atomic::AtomicBool,
    progress: impl Fn(&str, u64, Option<u64>),
) -> Result<()> {
    let folders = approved.iter().map(String::as_str).collect::<Vec<_>>();
    deliver(root, &folders, Delivery::Missing(cancel), progress).await
}

/// Explicit installation permits pinned upgrades to the selected engines.
pub async fn install_selected(
    root: &Path,
    folders: &[&str],
    progress: impl Fn(&str, u64, Option<u64>),
) -> Result<()> {
    deliver(root, folders, Delivery::Explicit, progress).await
}

async fn deliver(
    root: &Path,
    folders: &[&str],
    delivery: Delivery<'_>,
    progress: impl Fn(&str, u64, Option<u64>),
) -> Result<()> {
    delivery.check()?;
    if folders.is_empty() {
        return Ok(());
    }
    if crate::config::preview_runtime().is_some() {
        bail!(
            "This preview uses the engines in the app. Reinstall the complete preview to replace missing or damaged engines."
        );
    }
    crate::studio::check_output_folder(root)?;
    std::fs::create_dir_all(root)?;
    let specs = defaults()?;
    for &folder in folders {
        if !specs.iter().any(|s| s.folder == folder) {
            bail!("No engine pin for {folder} on this platform");
        }
    }
    let http = reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(std::time::Duration::from_secs(60))
        .read_timeout(std::time::Duration::from_secs(120))
        .build()?;
    for spec in specs {
        if !folders.contains(&spec.folder.as_str()) {
            continue;
        }
        delivery.check()?;
        if matches!(delivery, Delivery::Missing(_)) && missing(root, &[&spec.folder]).is_empty() {
            continue;
        }
        let destination = root.join(&spec.folder);
        let current = installed(&destination)?;
        if current.is_none() {
            match std::fs::symlink_metadata(&destination) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
                Ok(_) => bail!(
                    "Incomplete engine directory exists: {}. Rename it before reinstalling",
                    destination.display()
                ),
            }
        }
        if let Some(sha256) = &current {
            if !spec.accepts(sha256) {
                bail!(
                    "Cannot identify the installed {} engine. Keep its folder and move it aside before reinstalling: {}",
                    spec.name,
                    destination.display()
                );
            }
            if matches!(delivery, Delivery::Missing(_)) || !spec.upgrades.contains(sha256) {
                // A managed manifest alone is not a successful installation.
                // Inspect this precise folder, never a bundled fallback.
                let recorded =
                    serde_json::from_slice(&std::fs::read(destination.join("manifest.json"))?)?;
                verify_payload(&destination,&recorded,&spec).with_context(||format!(
                    "The installed {} engine is incomplete or damaged. Preserve {} by moving it aside before reimporting a verified bundle or reinstalling.",
                    spec.name,destination.display()))?;
                progress(&format!("{} already installed", spec.name), 1, Some(1));
                continue;
            }
        }
        let archive = fetch(
            &http,
            &spec,
            &spec.url,
            &spec.sha256,
            root,
            &progress,
            delivery,
        )
        .await?;
        let staging = tempfile::tempdir_in(root)?;
        let mut files = Vec::new();
        if spec.archive == "file" {
            let name = spec.url.rsplit('/').next().unwrap_or_default();
            let path = spec
                .target(Path::new(name))
                .with_context(|| format!("{} does not name its file", spec.name))?;
            copy_entry(
                &mut File::open(archive.path())?,
                &path,
                staging.path(),
                &mut files,
                delivery,
            )?;
        } else if spec.archive == "zip" {
            let mut zip = zip::ZipArchive::new(File::open(archive.path())?)?;
            for i in 0..zip.len() {
                delivery.check()?;
                let mut entry = zip.by_index(i)?;
                if !entry.is_file() {
                    continue;
                }
                let Some(path) = entry.enclosed_name() else {
                    bail!("Unsafe archive entry");
                };
                if let Some(path) = spec.target(&path) {
                    copy_entry(&mut entry, &path, staging.path(), &mut files, delivery)?;
                }
            }
        } else {
            let file = File::open(archive.path())?;
            let reader: Box<dyn Read> = if spec.archive == "tgz" {
                Box::new(flate2::read::GzDecoder::new(file))
            } else {
                Box::new(file)
            };
            let mut tar = tar::Archive::new(reader);
            for entry in tar.entries()? {
                delivery.check()?;
                let mut entry = entry?;
                if !entry.header().entry_type().is_file() {
                    continue;
                }
                let path = entry.path()?.into_owned();
                if let Some(path) = spec.target(&path) {
                    copy_entry(&mut entry, &path, staging.path(), &mut files, delivery)?;
                }
            }
        }
        for part in &spec.parts {
            let file = fetch(
                &http,
                &spec,
                &part.url,
                &part.sha256,
                root,
                &progress,
                delivery,
            )
            .await?;
            copy_entry(
                &mut File::open(file.path())?,
                Path::new(&part.path),
                staging.path(),
                &mut files,
                delivery,
            )?;
        }
        if files.len() < spec.members.len() + spec.parts.len() {
            bail!(
                "{} lacks files that its pin names; no files installed",
                spec.name
            );
        }
        let manifest = serde_json::json!({"asset":spec,"files":files});
        verify_payload(staging.path(), &manifest, &spec)?;
        std::fs::write(
            staging.path().join("manifest.json"),
            serde_json::to_vec_pretty(&manifest)?,
        )?;
        delivery.check()?;
        if let Some(expected) = current {
            replace_engine(root, &spec.folder, &expected, staging.path())?;
            continue;
        }
        if destination.exists() {
            bail!(
                "Incomplete engine directory exists: {}; rename it before reinstalling",
                destination.display()
            );
        }
        std::fs::rename(staging.path(), destination)?;
    }
    Ok(())
}

fn replace_engine(root: &Path, folder: &str, expected: &str, staging: &Path) -> Result<()> {
    // Downloads can take minutes. Check the directory we actually moved
    // aside before letting the temporary backup be discarded.
    let destination = root.join(folder);
    let earlier = tempfile::Builder::new()
        .prefix(".librarian-previous-")
        .tempdir_in(root)?;
    let kept = earlier.path().join(folder);
    std::fs::rename(&destination, &kept)?;
    let publish = || -> Result<()> {
        anyhow::ensure!(
            installed(&kept)?.as_deref() == Some(expected),
            "The installed {folder} engine changed during setup"
        );
        std::fs::rename(staging, &destination)?;
        Ok(())
    };
    if let Err(error) = publish() {
        if let Err(rollback) = std::fs::rename(&kept, &destination) {
            // Never let TempDir delete the old installation on a second
            // filesystem failure (including a competing installation).
            let _ = earlier.keep();
            return Err(error.context(format!(
                "Could not restore {folder} ({rollback}). Previous engine retained at {}",
                kept.display()
            )));
        }
        return Err(error);
    }
    Ok(())
}

fn installed(folder: &Path) -> Result<Option<String>> {
    let manifest = folder.join("manifest.json");
    if !manifest.exists() {
        return Ok(None);
    }
    let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(manifest)?)?;
    Ok(Some(
        manifest["asset"]["sha256"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    ))
}

async fn fetch(
    http: &reqwest::Client,
    spec: &AssetSpec,
    url: &str,
    sha256: &str,
    root: &Path,
    progress: &impl Fn(&str, u64, Option<u64>),
    delivery: Delivery<'_>,
) -> Result<tempfile::NamedTempFile> {
    delivery.check()?;
    let mut response = http.get(url).send().await?.error_for_status()?;
    let total = response.content_length();
    let mut received = 0u64;
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    let mut hash = Sha256::new();
    while let Some(chunk) = response.chunk().await? {
        delivery.check()?;
        received += chunk.len() as u64;
        if received > LARGEST {
            bail!("Engine archive exceeds the limit of 2 GiB");
        }
        hash.update(&chunk);
        file.write_all(&chunk)?;
        progress(&spec.name, received, total);
    }
    if format!("{:x}", hash.finalize()) != sha256 {
        bail!(
            "Engine checksum mismatch for {}; no files installed",
            spec.name
        );
    }
    Ok(file)
}

fn copy_entry(
    input: &mut impl Read,
    path: &Path,
    root: &Path,
    files: &mut Vec<serde_json::Value>,
    delivery: Delivery<'_>,
) -> Result<()> {
    delivery.check()?;
    if path.components().any(|c| {
        matches!(
            c,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        )
    }) {
        bail!("Unsafe archive entry");
    }
    let target = root.join(path);
    if let Some(p) = target.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut out = File::create(&target)?;
    let mut hash = Sha256::new();
    let mut bytes = 0u64;
    let mut buffer = [0u8; 65536];
    loop {
        delivery.check()?;
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > LARGEST {
            bail!("Engine file exceeds size limit");
        }
        hash.update(&buffer[..n]);
        out.write_all(&buffer[..n])?;
    }
    out.sync_all()?;
    files.push(serde_json::json!({"path":path.to_string_lossy(),"sha256":format!("{:x}",hash.finalize()),"bytes":bytes}));
    Ok(())
}

pub fn locate(root: &Path, folder: &str, filename: &str) -> Result<PathBuf> {
    let (base, manifest) = engine_manifest(root, folder)?;
    checked_file(&base, &manifest, filename)
}

// Recognizer weights and their character dictionary are one candidate.
// Look them up in the same manifest, with no per-file fallback.
pub(crate) fn recognizer(root: &Path, folder: &str) -> Result<[PathBuf; 2]> {
    let (base, manifest) = engine_manifest(root, folder)?;
    Ok([
        checked_file(&base, &manifest, "inference.onnx")?,
        checked_file(&base, &manifest, "inference.yml")?,
    ])
}

#[derive(Default)]
pub struct OptionalReaders {
    pub ready: BTreeMap<&'static str, [PathBuf; 2]>,
    pub invalid: Vec<&'static str>,
}

pub fn optional_readers(root: &Path) -> OptionalReaders {
    let mut readers = OptionalReaders::default();
    for &folder in LANGUAGES {
        if !missing(root, &[folder]).is_empty() {
            continue;
        }
        match recognizer(root, folder) {
            Ok(files) => {
                readers.ready.insert(folder, files);
            }
            Err(_) => readers.invalid.push(folder),
        }
    }
    readers
}

fn engine_manifest(root: &Path, folder: &str) -> Result<(PathBuf, serde_json::Value)> {
    let managed = root.join(folder);
    let bundled = std::env::current_exe()?
        .parent()
        .context("Executable has no parent directory")?
        .join("engines")
        .join(folder);
    let base =
        if crate::config::preview_runtime().is_none() && managed.join("manifest.json").is_file() {
            managed
        } else {
            bundled
        };
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(base.join("manifest.json")).with_context(|| {
            if crate::config::preview_runtime().is_some() {
                format!("Cannot read the bundled {folder} engine. Reinstall this preview.")
            } else {
                format!("{folder} engine not installed; run librarian engines install")
            }
        })?)?;
    let expected = defaults()?
        .into_iter()
        .find(|spec| spec.folder == folder)
        .context("Unknown engine family")?;
    let installed = manifest["asset"]["sha256"].as_str().unwrap_or_default();
    if !expected.accepts(installed) {
        bail!(
            "Installed {folder} engine belongs to a different version; install this release's pinned engines"
        );
    }
    Ok((base, manifest))
}

/// Check the selected distribution without loading executable code or
/// opening a network connection. File archives have a shipped content
/// digest. For extracted archives the local inventory supplies each hash.
pub fn verify_installed(root: &Path, spec: &AssetSpec) -> Result<usize> {
    let (base, manifest) = engine_manifest(root, &spec.folder)?;
    verify_payload(&base, &manifest, spec)
}

fn verify_payload(base: &Path, manifest: &serde_json::Value, spec: &AssetSpec) -> Result<usize> {
    let archive = manifest["asset"]["sha256"]
        .as_str()
        .context("Missing engine archive identity")?;
    anyhow::ensure!(spec.accepts(archive), "Unexpected engine archive");
    let mut inventory = BTreeMap::new();
    let files = manifest["files"]
        .as_array()
        .context("Missing engine inventory")?;
    for entry in files {
        let name = Path::new(entry["path"].as_str().context("Invalid engine path")?);
        let digest = entry["sha256"]
            .as_str()
            .context("Missing engine checksum")?;
        anyhow::ensure!(
            inventory.insert(name, digest).is_none(),
            "Duplicate engine entry {}",
            name.display()
        );
        checked_entry(base, entry).with_context(|| format!("Check {}", name.display()))?;
    }
    anyhow::ensure!(!inventory.is_empty(), "Empty engine inventory");
    let check = |file: &str, pin: Option<&str>| -> Result<()> {
        let path = Path::new(file);
        let actual = inventory
            .get(path)
            .with_context(|| format!("Engine inventory lacks {file}"))?;
        if let Some(expected) = pin {
            anyhow::ensure!(
                *actual == expected,
                "Engine inventory disagrees with release pin for {file}"
            );
        }
        // The reader selects a payload by basename, so another file with
        // the same leaf name could shadow the one we just checked.
        anyhow::ensure!(
            inventory
                .keys()
                .filter(|p| p.file_name() == path.file_name())
                .count()
                == 1,
            "Ambiguous engine file {file}"
        );
        Ok(())
    };
    let current = archive == spec.sha256;
    for name in spec.members.values() {
        check(
            name,
            (current && spec.archive == "file").then_some(spec.sha256.as_str()),
        )?;
    }
    for part in &spec.parts {
        check(&part.path, current.then_some(part.sha256.as_str()))?;
    }
    if spec.folder == "pdfium" {
        let library = pdfium_render::prelude::Pdfium::pdfium_platform_library_name();
        anyhow::ensure!(
            inventory
                .keys()
                .filter(|p| p.file_name() == Some(library.as_os_str()))
                .count()
                == 1,
            "Expected one PDFium library in the inventory"
        );
    }
    Ok(inventory.len())
}

// Use the digest accepted for this entry. Reading the same large model
// a second time just to identify a cached observation is unnecessary.
pub(crate) fn verified_sha256(root: &Path, folder: &str, filename: &str) -> Result<String> {
    let (base, manifest) = engine_manifest(root, folder)?;
    let entry = file_entry(&manifest, filename)?;
    checked_entry(&base, entry)?;
    Ok(entry["sha256"]
        .as_str()
        .context("Missing engine file checksum")?
        .to_owned())
}

fn checked_file(base: &Path, manifest: &serde_json::Value, filename: &str) -> Result<PathBuf> {
    checked_entry(base, file_entry(manifest, filename)?)
}

fn file_entry<'a>(
    manifest: &'a serde_json::Value,
    filename: &str,
) -> Result<&'a serde_json::Value> {
    let files = manifest["files"]
        .as_array()
        .context("Invalid engine manifest")?;
    files
        .iter()
        .find(|entry| {
            Path::new(entry["path"].as_str().unwrap_or(""))
                .file_name()
                .is_some_and(|s| s == filename)
        })
        .with_context(|| format!("Engine file {filename} missing from manifest"))
}

fn checked_entry(base: &Path, entry: &serde_json::Value) -> Result<PathBuf> {
    let relative = Path::new(entry["path"].as_str().context("Invalid engine file path")?);
    if relative.is_absolute()
        || relative
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        bail!("Invalid engine file path");
    }
    let path = base.join(relative);
    let mut input = File::open(&path)?;
    let state = input.metadata()?;
    anyhow::ensure!(
        state.is_file(),
        "Expected an engine file at {}",
        path.display()
    );
    let expected = entry["sha256"]
        .as_str()
        .context("Missing engine file checksum")?;
    let seen = Seen::new(&path, &state, expected);
    if VERIFIED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(&seen)
    {
        return Ok(path);
    }
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    if format!("{:x}", hash.finalize()) != expected {
        bail!(
            "Installed engine file checksum mismatch: {}",
            path.display()
        );
    }
    anyhow::ensure!(
        seen == Seen::new(&path, &input.metadata()?, expected),
        "Engine file changed while reading {}",
        path.display()
    );
    if seen.modified.is_some() {
        VERIFIED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(seen);
    }
    Ok(path)
}

pub fn runtime_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.1.22.0.dylib"
    } else {
        "libonnxruntime.so.1.22.0"
    }
}

/// Exercise real dynamic loading and model-session construction, without importing
/// documents, running inference, or making a provider request.
pub fn load_engines(root: &Path) -> Result<()> {
    load_pdf(root)?;
    let _ocr = crate::ocr::Paddle::load(root)
        .context("Cannot initialize OCR runtime and model sessions")?;
    Ok(())
}

/// Load the PDF engine alone. Parsing needs nothing else.
pub fn load_pdf(root: &Path) -> Result<()> {
    use pdfium_render::prelude::Pdfium;
    let name = Pdfium::pdfium_platform_library_name();
    let library = locate(root, "pdfium", &name.to_string_lossy())?;
    bind_pdfium(&library).context("Cannot load PDFium ABI")?;
    Ok(())
}

/// Bind the PDF engine. The library can be bound once in a process; every
/// later request for it is given the binding already made. Without this, a
/// second use in one session of the terminal interface would be refused.
pub fn bind_pdfium(library: &Path) -> Result<pdfium_render::prelude::Pdfium> {
    use pdfium_render::prelude::{Pdfium, PdfiumError};
    match Pdfium::bind_to_library(library) {
        Ok(bindings) => Ok(Pdfium::new(bindings)),
        Err(PdfiumError::PdfiumLibraryBindingsAlreadyInitialized) => Ok(Pdfium::default()),
        Err(error) => Err(error).with_context(|| format!("Cannot load {}", library.display())),
    }
}
