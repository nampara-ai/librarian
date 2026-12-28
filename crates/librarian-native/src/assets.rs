use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
    time::SystemTime,
};

type Seen = (PathBuf, u64, Option<SystemTime>);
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
    "page-layout",
    "table-encoder",
    "table-decoder",
    "table-boxes",
];

pub const CAREFUL: &[&str] = &["vision"];

pub async fn install(root: &Path, progress: impl Fn(&str, u64, Option<u64>)) -> Result<()> {
    install_selected(root, &[ALL, LANGUAGES].concat(), progress).await
}

/// Download, verify and install the named engines that the workspace lacks.
pub async fn install_selected(
    root: &Path,
    folders: &[&str],
    progress: impl Fn(&str, u64, Option<u64>),
) -> Result<()> {
    if crate::config::preview_runtime().is_some() {
        bail!(
            "This preview uses the engines in the app. Reinstall the complete preview to replace missing or damaged engines."
        );
    }
    std::fs::create_dir_all(root)?;
    let http = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(60))
        .read_timeout(std::time::Duration::from_secs(120))
        .build()?;
    for spec in defaults()? {
        if !folders.contains(&spec.folder.as_str()) {
            continue;
        }
        let destination = root.join(&spec.folder);
        let current = installed(&destination)?;
        if let Some(sha256) = &current {
            if !spec.accepts(sha256) {
                bail!(
                    "Cannot identify the installed {} engine. Keep its folder and move it aside before reinstalling: {}",
                    spec.name,
                    destination.display()
                );
            }
            if !spec.upgrades.contains(sha256) {
                progress(&format!("{} already installed", spec.name), 1, Some(1));
                continue;
            }
        }
        let archive = fetch(&http, &spec, &spec.url, &spec.sha256, root, &progress).await?;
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
            )?;
        } else if spec.archive == "zip" {
            let mut zip = zip::ZipArchive::new(File::open(archive.path())?)?;
            for i in 0..zip.len() {
                let mut entry = zip.by_index(i)?;
                if !entry.is_file() {
                    continue;
                }
                let Some(path) = entry.enclosed_name() else {
                    bail!("Unsafe archive entry");
                };
                if let Some(path) = spec.target(&path) {
                    copy_entry(&mut entry, &path, staging.path(), &mut files)?;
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
                let mut entry = entry?;
                if !entry.header().entry_type().is_file() {
                    continue;
                }
                let path = entry.path()?.into_owned();
                if let Some(path) = spec.target(&path) {
                    copy_entry(&mut entry, &path, staging.path(), &mut files)?;
                }
            }
        }
        for part in &spec.parts {
            let file = fetch(&http, &spec, &part.url, &part.sha256, root, &progress).await?;
            copy_entry(
                &mut File::open(file.path())?,
                Path::new(&part.path),
                staging.path(),
                &mut files,
            )?;
        }
        if files.len() < spec.members.len() + spec.parts.len() {
            bail!(
                "{} lacks files that its pin names; no files installed",
                spec.name
            );
        }
        let manifest = serde_json::json!({"asset":spec,"files":files});
        std::fs::write(
            staging.path().join("manifest.json"),
            serde_json::to_vec_pretty(&manifest)?,
        )?;
        if current.is_some() {
            let earlier = tempfile::tempdir_in(root)?;
            let kept = earlier.path().join(&spec.folder);
            std::fs::rename(&destination, &kept)?;
            if let Err(error) = std::fs::rename(staging.path(), &destination) {
                std::fs::rename(&kept, &destination)?;
                return Err(error.into());
            }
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
) -> Result<tempfile::NamedTempFile> {
    let mut response = http.get(url).send().await?.error_for_status()?;
    let total = response.content_length();
    let mut received = 0u64;
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    let mut hash = Sha256::new();
    while let Some(chunk) = response.chunk().await? {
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
) -> Result<()> {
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

/// The pinned asset that an installed engine comes from. The files themselves
/// are verified when `locate` hands them out.
pub fn pinned(root: &Path, folder: &str) -> Result<String> {
    let (_, manifest) = manifest(root, folder)?;
    let asset = manifest["asset"]["sha256"].as_str();
    Ok(asset.unwrap_or_default().to_owned())
}

/// The name and the checksum of an installed engine.
pub fn identity(root: &Path, folder: &str) -> Result<(String, String)> {
    let (_, manifest) = manifest(root, folder)?;
    let part = |key: &str| manifest["asset"][key].as_str().map(str::to_owned);
    part("name")
        .zip(part("sha256"))
        .with_context(|| format!("The manifest of {folder} names no engine"))
}

fn manifest(root: &Path, folder: &str) -> Result<(PathBuf, serde_json::Value)> {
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

pub fn locate(root: &Path, folder: &str, filename: &str) -> Result<PathBuf> {
    let (base, manifest) = manifest(root, folder)?;
    let files = manifest["files"]
        .as_array()
        .context("Invalid engine manifest")?;
    let entry = files
        .iter()
        .find(|entry| {
            Path::new(entry["path"].as_str().unwrap_or(""))
                .file_name()
                .is_some_and(|s| s == filename)
        })
        .with_context(|| format!("Engine file {filename} missing from manifest"))?;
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
    let seen = (path.clone(), state.len(), state.modified().ok());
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
    if format!("{:x}", hash.finalize()) != entry["sha256"].as_str().unwrap_or("") {
        bail!(
            "Installed engine file checksum mismatch: {}",
            path.display()
        );
    }
    VERIFIED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(seen);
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
