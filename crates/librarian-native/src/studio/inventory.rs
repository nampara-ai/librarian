//! Compare an offline Studio copy with a separately approved inventory.
//! Only observed directory entries become filesystem arguments. Nothing
//! inside the candidate is executed or loaded as a library.
use anyhow::{Context, Result, ensure};
use rustix::fs::{Access, AtFlags, Dir, FileType, Mode, OFlags, accessat, open, openat, statat};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{File, Metadata};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const SUMS: &str = "SHA256SUMS";
const BUILD: &str = "build.json";
const BUILD_LIMIT: u64 = 64 * 1024;
const PDFIUM: &str = "engines/pdfium/lib/libpdfium.dylib";
const MANIFEST_LIMIT: u64 = 256 * 1024;
const PAYLOAD_LIMIT: u64 = 512 * 1024 * 1024;

fn flags() -> OFlags {
    OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK
}

fn unchanged(before: &Metadata, file: &File) -> Result<()> {
    let after = file.metadata()?;
    ensure!(
        before.len() == after.len()
            && before.nlink() == after.nlink()
            && before.ctime() == after.ctime()
            && before.ctime_nsec() == after.ctime_nsec()
            && before.mtime() == after.mtime()
            && before.mtime_nsec() == after.mtime_nsec(),
        "Studio copy changed during verification"
    );
    Ok(())
}

fn regular(dir: &File, name: &str, limit: u64) -> Result<(File, Metadata)> {
    let file = File::from(openat(dir, name, flags(), Mode::empty())?);
    let info = file.metadata()?;
    ensure!(
        info.is_file() && info.nlink() == 1 && info.len() <= limit,
        "Expected a single regular file within the Studio size limit"
    );
    Ok((file, info))
}

#[derive(Default)]
struct Inventory {
    entries: usize,
    bytes: u64,
    build_bytes: u64,
    files: BTreeMap<PathBuf, String>,
    manifest_seen: bool,
}

impl Inventory {
    fn visit(&mut self, dir: &File, prefix: &Path, depth: usize) -> Result<()> {
        let before = dir.metadata()?;
        let count = self.entries;
        for entry in Dir::read_from(dir)? {
            let entry = entry?;
            let name = entry
                .file_name()
                .to_str()
                .context("Expected UTF-8 file names")?;
            if matches!(name, "." | "..") {
                continue;
            }
            self.entries += 1;
            let path = prefix.join(name);
            let key = path.to_str().context("Expected a UTF-8 path")?;
            ensure!(
                depth <= 16
                    && self.entries <= 4096
                    && key.len() <= 1024
                    && !key.starts_with(' ')
                    && !key.contains(['\\', ':'])
                    && !key.chars().any(char::is_control),
                "Invalid Studio entry or inventory limit exceeded"
            );
            let info = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
            match FileType::from_raw_mode(info.st_mode) {
                FileType::Directory => {
                    let sub = File::from(openat(
                        dir,
                        name,
                        flags() | OFlags::DIRECTORY,
                        Mode::empty(),
                    )?);
                    self.visit(&sub, &path, depth + 1)?;
                }
                FileType::RegularFile if key == SUMS => {
                    ensure!(!self.manifest_seen, "Duplicate Studio inventory");
                    self.manifest_seen = true;
                }
                FileType::RegularFile => {
                    // build.json has a separate budget in package_studio.py and RuntimeInventory.swift.
                    let limit = if key == BUILD {
                        BUILD_LIMIT
                    } else {
                        PAYLOAD_LIMIT - self.bytes
                    };
                    let (mut file, state) = regular(dir, name, limit)
                        .with_context(|| format!("Cannot verify {key}"))?;
                    if matches!(
                        key,
                        "librarian" | "librarian-rank" | "librarian-vision" | "llama-server"
                    ) {
                        ensure!(
                            state.len() > 0 && state.mode() & 0o111 != 0,
                            "Not an executable: {key}"
                        );
                        accessat(dir, name, Access::EXEC_OK, AtFlags::empty())
                            .with_context(|| format!("Cannot execute {key} from this copy"))?;
                    } else if key == PDFIUM || key == BUILD {
                        ensure!(state.len() > 0, "Empty Studio file: {key}");
                    }
                    let mut hash = Sha256::new();
                    let size = std::io::copy(&mut (&mut file).take(state.len() + 1), &mut hash)?;
                    ensure!(size == state.len(), "File size changed: {key}");
                    unchanged(&state, &file)?;
                    if key == BUILD {
                        self.build_bytes = size;
                    } else {
                        self.bytes += size;
                    }
                    ensure!(
                        self.files
                            .insert(path, format!("{:x}", hash.finalize()))
                            .is_none(),
                        "Duplicate Studio entry"
                    );
                }
                _ => anyhow::bail!("Link or special file in Studio copy: {key}"),
            }
        }
        ensure!(
            self.entries != count,
            "Unexpected empty directory in Studio copy"
        );
        unchanged(&before, dir)
    }
}

// A missing file shifts every later record. The next path observed
// on disk might be completely intact. Read an approved name only to
// explain a failed byte comparison. Never open a path from this text.
fn inventory_mismatch(
    files: &BTreeMap<PathBuf, String>,
    remaining: &[u8],
    found: Option<&Path>,
) -> String {
    let expected = remaining
        .split(|&b| b == b'\n')
        .next()
        .filter(|line| {
            (67..=1090).contains(&line.len())
                && line[..64].iter().all(u8::is_ascii_hexdigit)
                && &line[64..66] == b"  "
        })
        .and_then(|line| std::str::from_utf8(&line[66..]).ok())
        .filter(|s| !s.chars().any(char::is_control));
    match (expected, found) {
        (Some(name), _) if !files.contains_key(Path::new(name)) => {
            format!("Missing Studio file: {name:?}")
        }
        (Some(name), Some(actual)) if actual.to_str() == Some(name) => {
            format!("Studio bytes or inventory record differ at {name:?}")
        }
        (Some(name), Some(actual)) => {
            format!("Studio inventory expected {name:?}, found {actual:?}")
        }
        (None, Some(actual)) if remaining.is_empty() => {
            format!("Unexpected Studio file: {actual:?}")
        }
        _ => "Studio inventory records differ from the package".to_owned(),
    }
}

/// The caller obtains the expected digest independently. A successful
/// comparison describes this read, not future use or publisher identity.
pub fn verify_kit(path: &Path, expected: &str) -> Result<Value> {
    ensure!(
        expected.len() == 64 && expected.bytes().all(|c| c.is_ascii_hexdigit()),
        "Supply the approved SHA-256 of SHA256SUMS (64 hexadecimal characters)"
    );
    let root = File::from(open(
        path.components().as_path(),
        flags() | OFlags::DIRECTORY,
        Mode::empty(),
    )?);
    let start = root.metadata()?;
    let (mut file, state) =
        regular(&root, SUMS, MANIFEST_LIMIT).context("Cannot read Studio SHA256SUMS")?;
    let mut approved = Vec::new();
    (&mut file)
        .take(MANIFEST_LIMIT + 1)
        .read_to_end(&mut approved)?;
    let pin = format!("{:x}", Sha256::digest(&approved));
    ensure!(
        pin.eq_ignore_ascii_case(expected) && approved.len() as u64 == state.len(),
        "Studio inventory differs from the approved SHA-256"
    );
    let mut actual = Inventory::default();
    actual.visit(&root, Path::new(""), 0)?;
    unchanged(&state, &file)?;
    unchanged(&start, &root)?;
    ensure!(actual.manifest_seen, "Missing Studio inventory");
    for required in ["librarian", "librarian-vision", PDFIUM, BUILD] {
        ensure!(
            actual.files.contains_key(Path::new(required)),
            "Missing Studio file: {required}"
        );
    }
    // Match package_studio.py's component order, spaces and final LF.
    let mut remaining = approved.as_slice();
    for (name, hash) in &actual.files {
        let line = format!("{hash}  {}\n", name.display());
        remaining = remaining
            .strip_prefix(line.as_bytes())
            .with_context(|| inventory_mismatch(&actual.files, remaining, Some(name)))?;
    }
    if !remaining.is_empty() {
        anyhow::bail!(inventory_mismatch(&actual.files, remaining, None));
    }
    Ok(
        json!({"schema":"librarian.kit_check.v1","inventory_sha256":pin,
              "payload_files":actual.files.len(),"payload_bytes":actual.bytes + actual.build_bytes}),
    )
}
