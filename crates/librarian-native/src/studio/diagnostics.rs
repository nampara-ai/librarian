//! Offline Studio inventory. Only PDFium is loaded. Do not use Reader::find:
//! it starts Tesseract or constructs ONNX sessions.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

use crate::{assets, parse};

static RESTRICTED: AtomicBool = AtomicBool::new(false);

/// Call before starting workers or resolving any engines. There is no reset.
pub fn restrict_discovery() {
    RESTRICTED.store(true, Ordering::Release);
}

pub fn restricted() -> bool {
    RESTRICTED.load(Ordering::Acquire)
}

pub(crate) fn engines_path(root: &Path) -> Result<PathBuf> {
    if !restricted() {
        return Ok(root.join("engines"));
    }
    let exe = std::env::current_exe()?;
    ensure!(
        exe.is_absolute(),
        "Expected an absolute Studio executable path"
    );
    Ok(exe.with_file_name("engines"))
}

fn checked_asset(
    engines: &Path,
    folder: &str,
    locate: impl FnOnce() -> Result<PathBuf>,
) -> Result<PathBuf> {
    if !restricted() {
        return locate();
    }
    let base = engines.join(folder);
    ensure!(
        engines.symlink_metadata()?.is_dir()
            && base.symlink_metadata()?.is_dir()
            && base.join("manifest.json").symlink_metadata()?.is_file(),
        "Expected a staged {folder} directory and manifest, not links"
    );
    let path = locate()?;
    ensure!(
        path.symlink_metadata()?.is_file()
            && path.canonicalize()?.starts_with(base.canonicalize()?),
        "Expected a regular file inside the staged {folder} directory"
    );
    Ok(path)
}

pub(crate) fn bundled_asset(engines: &Path, folder: &str, file: &str) -> Result<PathBuf> {
    let result = checked_asset(engines, folder, || assets::locate(engines, folder, file));
    if folder == "pdfium"
        && restricted()
        && let Err(error) = &result
        && error
            .downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        return result.with_context(|| {
            format!(
                "The staged PDFium bundle is missing or incomplete. Restore engines/pdfium \
                 beside the Studio executable, including manifest.json and {file}"
            )
        });
    }
    result
}

fn structure_files() -> impl Iterator<Item = (&'static str, &'static str)> {
    assets::STRUCTURE.iter().map(|&folder| {
        let file = match folder {
            "onnxruntime" => assets::runtime_name(),
            _ => "model.onnx",
        };
        (folder, file)
    })
}

/// Resolve the library root to the engines directory for `Structure::load`.
/// Check the whole set before allowing the runtime to open any session.
pub(crate) fn structure_assets(root: &Path) -> Result<PathBuf> {
    let engines = engines_path(root)?;
    for (folder, file) in structure_files() {
        bundled_asset(&engines, folder, file)
            .with_context(|| format!("Cannot locate the {folder} structure asset {file}"))?;
    }
    Ok(engines)
}

/// Paddle and structure share ONNX Runtime. Keep even a failed checksum
/// lookup for this report only, so a damaged library is read just once.
struct Inventory<'a> {
    engines: &'a Path,
    files: std::collections::BTreeMap<(&'static str, &'static str), Result<PathBuf>>,
}

impl Inventory<'_> {
    fn locate(&mut self, folder: &'static str, file: &'static str) -> &Result<PathBuf> {
        self.files
            .entry((folder, file))
            .or_insert_with(|| bundled_asset(self.engines, folder, file))
    }
}

/// `root` is the service data root, not its engines subdirectory. A missing
/// component is a report item, not a reason to discard the other checks.
pub fn readiness(root: &Path) -> Result<Value> {
    let engines = engines_path(root)?;
    let exe = std::env::current_exe().ok();
    let auto_order = match (restricted(), cfg!(target_os = "macos")) {
        (true, true) => vec!["vision"],
        (true, false) => vec!["paddle"],
        (false, true) => vec!["vision", "paddle", "tesseract"],
        (false, false) => vec!["paddle", "tesseract"],
    };
    let pdfium_path = parse::pdfium_engine(root);
    let (rip_ready, pdfium) = match pdfium_path {
        Err(error) => (
            false,
            json!({
                "status": "locator_failed", "path": null, "loadable": false,
                "detail": error.to_string(),
            }),
        ),
        Ok(path) => {
            // Reuse the located file rather than hashing it a second time.
            let load = parse::pdfium(root, Some(&path));
            let ready = load.is_ok();
            (
                ready,
                json!({
                    "status": if ready { "bound" } else { "load_failed" },
                    "path": path.to_string_lossy(), "loadable": ready,
                    "detail": load.err().map(|error| format!("{error:#}")),
                }),
            )
        }
    };
    let mut inventory = Inventory {
        engines: &engines,
        files: Default::default(),
    };
    Ok(json!({
        "rank_only": cfg!(feature = "rank-only"),
        "scorer_protocol": super::proof::RANK_PROTOCOL,
        "rip_ready": rip_ready,
        "engines_path": engines.to_string_lossy(),
        "pdfium": pdfium,
        "structure": structure(&mut inventory),
        "ocr": {
            "default": "off",
            "auto_order": auto_order,
            "paddle": paddle(&mut inventory),
            "tesseract": tesseract(),
            "apple": apple(exe.as_deref()),
        },
        "llama_server": llama_server(exe.as_deref()),
        "ranker": ranker(exe.as_deref()),
    }))
}

fn structure(inventory: &mut Inventory<'_>) -> Value {
    let mut files = serde_json::Map::new();
    let mut missing = false;
    let mut invalid = false;
    for (folder, file) in structure_files() {
        let result = match inventory.locate(folder, file) {
            Ok(path) => json!({"status": "located", "path": path.to_string_lossy()}),
            Err(error) => {
                let status = if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                {
                    missing = true;
                    "missing"
                } else {
                    invalid = true;
                    "invalid"
                };
                // The locator's generic install hint omits the optional models.
                json!({
                    "status": status, "path": null, "file": file,
                    "detail": error.root_cause().to_string(),
                })
            }
        };
        files.insert(folder.into(), result);
    }
    let status = if invalid {
        "invalid"
    } else if missing {
        "missing"
    } else {
        "present_not_run"
    };
    json!({
        "installed": !missing && !invalid, "status": status,
        "files": files, "loadable": null,
    })
}

pub(super) fn paddle_files() -> [(&'static str, &'static str, &'static str); 5] {
    [
        ("runtime", "onnxruntime", assets::runtime_name()),
        ("detector", "det", "inference.onnx"),
        ("detector_config", "det", "inference.yml"),
        ("recognizer", "rec", "inference.onnx"),
        ("config", "rec", "inference.yml"),
    ]
}

pub(super) const RECOGNIZER_FILES: [&str; 2] = ["inference.onnx", "inference.yml"];

// A copy can lose a whole directory. Presence checks alone would turn
// that into a different, seemingly valid reader. Consult the packaging
// receipt without ever turning its keys into paths. An external inventory
// check is still necessary before accepting a transferred kit.
fn declared_readers(engines: &Path) -> Result<Option<Vec<&'static str>>> {
    use std::io::Read;

    let root = engines.parent().context("Missing Studio directory")?;
    let path = root.join("build.json");
    let absent = |p: &Path| {
        p.symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    };
    if absent(&path) && absent(&root.join("SHA256SUMS")) {
        // doctor also runs on an unpackaged executable, including during
        // preparation before the build receipt and inventory are sealed.
        return Ok(None);
    }

    const LIMIT: u64 = 64 * 1024;
    let mut bytes = Vec::new();
    super::storage::regular(&path)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= LIMIT as usize,
        "Studio build receipt is too large"
    );
    let build: Value = serde_json::from_slice(&bytes)?;
    ensure!(build.is_object(), "Invalid Studio build receipt");
    let mut expected = Vec::new();
    if let Some(readers) = build.get("paddle") {
        let readers = readers.as_object().context("Invalid Paddle OCR receipt")?;
        for name in readers.keys().filter(|key| key.starts_with("rec-")) {
            let &folder = assets::LANGUAGES
                .iter()
                .find(|&&id| id == name.as_str())
                .context("Unknown staged Paddle OCR reader")?;
            expected.push(folder);
        }
    }
    Ok(Some(expected))
}

fn optional_paddle(engines: &Path) -> Result<assets::OptionalReaders> {
    if !restricted() {
        return Ok(assets::optional_readers(engines));
    }
    // Inspect only the staged installation. An incomplete staged pair is
    // a fault even if this particular image would not trigger its use.
    let declared = declared_readers(engines)
        .context("Cannot check the staged Paddle OCR readers in build.json")?;
    let mut result = assets::OptionalReaders::default();
    for &folder in assets::LANGUAGES {
        let present = !engines
            .join(folder)
            .symlink_metadata()
            .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound);
        if declared
            .as_ref()
            .is_some_and(|set| set.contains(&folder) != present)
        {
            result.invalid.push(folder);
            continue;
        }
        if !present {
            continue;
        }
        match RECOGNIZER_FILES.map(|name| bundled_asset(engines, folder, name)) {
            [Ok(weights), Ok(dictionary)] => {
                result.ready.insert(folder, [weights, dictionary]);
            }
            _ => result.invalid.push(folder),
        }
    }
    Ok(result)
}

pub(super) fn check_staged_paddle(engines: &Path) -> Result<()> {
    for (_, folder, name) in paddle_files() {
        bundled_asset(engines, folder, name)
            .context("Studio requires staged Paddle OCR assets beside the executable. Restore the bundle or use --ocr off")?;
    }
    let invalid = optional_paddle(engines)?.invalid;
    ensure!(
        invalid.is_empty(),
        "Incomplete staged Paddle OCR readers ({}). Restore the bundle or use --ocr off",
        invalid.join(", ")
    );
    Ok(())
}

fn paddle(inventory: &mut Inventory<'_>) -> Value {
    let mut files = serde_json::Map::new();
    let mut complete = true;
    for (key, folder, file) in paddle_files() {
        let result = match inventory.locate(folder, file) {
            Ok(path) => json!({"status": "located", "path": path.to_string_lossy()}),
            Err(error) => {
                complete = false;
                json!({"status": "locator_failed", "detail": error.to_string()})
            }
        };
        files.insert(key.into(), result);
    }
    let optional = match optional_paddle(inventory.engines) {
        Ok(value) => value,
        Err(error) => {
            return json!({
                "assets_present": false, "files": files, "loadable": null,
                "optional_readers": {"ready": [], "invalid": [], "error": error.to_string()},
            });
        }
    };
    json!({
        "assets_present": complete && (!restricted() || optional.invalid.is_empty()),
        "files": files, "loadable": null,
        "optional_readers": {
            "ready": optional.ready.keys().collect::<Vec<_>>(),
            "invalid": optional.invalid,
        }
    })
}

fn executable_bit(metadata: &std::fs::Metadata) -> Option<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        Some(metadata.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        None
    }
}

fn tesseract() -> Value {
    if restricted() {
        return json!({
            "status": "disabled_restricted",
            "detail": "Use the full librarian command for Tesseract.",
            "absolute_path_candidate": null,
            "required_language": "eng",
            "eng_traineddata_at_explicit_prefix": null,
            "installed_languages": null,
        });
    }
    // Only report metadata hints. Do not echo search paths or invoke --list-langs.
    let name = if cfg!(windows) {
        "tesseract.exe"
    } else {
        "tesseract"
    };
    let candidate = std::env::var_os("PATH").map(|paths| {
        std::env::split_paths(&paths).any(|dir| {
            dir.is_absolute()
                && dir
                    .join(name)
                    .metadata()
                    .is_ok_and(|m| m.is_file() && executable_bit(&m) != Some(false))
        })
    });
    let english = std::env::var_os("TESSDATA_PREFIX")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("eng.traineddata").is_file());
    json!({
        "absolute_path_candidate": candidate,
        "required_language": "eng",
        "eng_traineddata_at_explicit_prefix": english,
        "installed_languages": null,
        "status": "not_run",
    })
}

fn apple(exe: Option<&Path>) -> Value {
    if !cfg!(target_os = "macos") {
        return json!({"status": "macos_only", "choices": []});
    }
    let path = exe.map(|p| p.with_file_name("librarian-vision"));
    let status = match path.as_deref() {
        Some(p) if p.is_absolute() => match p.symlink_metadata() {
            Ok(m) if !m.is_file() => "not_regular_or_symlink",
            Ok(m) if executable_bit(&m) == Some(false) => "not_executable",
            Ok(_) => "present_not_run",
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => "missing",
            Err(_) => "metadata_failed",
        },
        _ => "sibling_path_unavailable",
    };
    json!({
        "status": status, "path": path.as_ref().map(|p| p.to_string_lossy()),
        "choices": ["vision", "vision-fast", "vision-detect"], "language": "en-US",
        "languages": {"vision": "en-US", "vision-fast": "en-US", "vision-detect": null},
        "language_detection": {"vision": false, "vision-fast": false, "vision-detect": true},
        "language_correction": {"vision": true, "vision-fast": false, "vision-detect": true},
        "max_side": 16384, "max_pixels": 12_000_000,
    })
}

fn server_sibling(exe: &Path) -> PathBuf {
    if restricted() {
        exe.with_file_name(format!("llama-server{}", std::env::consts::EXE_SUFFIX))
    } else {
        exe.with_file_name("llama-server")
    }
}

pub fn standalone_binary() -> Option<PathBuf> {
    if cfg!(feature = "rank-only") {
        return None;
    }
    let sibling = server_sibling(&std::env::current_exe().ok()?);
    if restricted() {
        return (sibling.is_absolute() && sibling.symlink_metadata().ok()?.is_file())
            .then_some(sibling);
    }
    [
        sibling,
        PathBuf::from("/opt/homebrew/bin/llama-server"),
        PathBuf::from("/usr/local/bin/llama-server"),
        PathBuf::from("/usr/bin/llama-server"),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

fn ranker_sibling(exe: &Path) -> PathBuf {
    exe.with_file_name(format!("librarian-rank{}", std::env::consts::EXE_SUFFIX))
}

pub fn bundled_ranker() -> Result<PathBuf> {
    let path = ranker_sibling(&std::env::current_exe()?);
    ensure!(path.is_absolute(), "Expected an absolute scorer path");
    let metadata = path.symlink_metadata().map_err(|e| {
        anyhow::anyhow!("Cannot locate the bundled librarian-rank beside Studio ({e})")
    })?;
    ensure!(
        metadata.is_file() && executable_bit(&metadata) != Some(false),
        "Expected a regular executable librarian-rank beside Studio. Links are unsupported."
    );
    Ok(path)
}

fn ranker(exe: Option<&Path>) -> Value {
    let path = if cfg!(feature = "rank-only") {
        bundled_ranker().ok()
    } else {
        exe.map(ranker_sibling)
    };
    let metadata = path.as_ref().and_then(|p| p.symlink_metadata().ok());
    let present = metadata.as_ref().is_some_and(|m| m.is_file());
    let execute = metadata.as_ref().and_then(executable_bit);
    json!({
        "sibling_path": path.as_ref().map(|p| p.to_string_lossy()),
        "sibling_present": present,
        "execute_bit": execute,
        "profile": "likelihood",
        "standalone_requires": if cfg!(feature = "rank-only") {
            ["bundled_executable", "gguf_model"]
        } else {
            ["executable", "gguf_model"]
        },
        "operator_endpoint_supported": false,
        "status": "not_run",
    })
}

fn llama_server(exe: Option<&Path>) -> Value {
    if cfg!(feature = "rank-only") {
        return json!({
            "sibling_path": null, "sibling_present": null, "default_candidate": null,
            "execute_bit": null, "standalone_supported": false,
            "operator_executable_supported": false, "standalone_requires": [],
            "operator_endpoint_supported": false, "status": "disabled_rank_only",
        });
    }
    // Match the CLI's standalone_binary order, including stopping at the first
    // regular file even if the runtime would reject its permissions.
    let sibling = exe.map(server_sibling);
    let selected = standalone_binary();
    let present = sibling.as_ref().map(|p| {
        if restricted() {
            p.symlink_metadata().is_ok_and(|m| m.is_file())
        } else {
            p.is_file()
        }
    });
    json!({
        "sibling_path": sibling.as_ref().map(|p| p.to_string_lossy()),
        "sibling_present": present,
        "default_candidate": selected.as_ref().map(|p| p.to_string_lossy()),
        "execute_bit": selected.and_then(|p| executable_bit(&p.metadata().ok()?)),
        "standalone_supported": cfg!(unix),
        "operator_executable_supported": cfg!(unix),
        "standalone_requires": ["executable", "gguf_model"],
        "operator_endpoint_supported": true,
        "status": "not_run",
    })
}
