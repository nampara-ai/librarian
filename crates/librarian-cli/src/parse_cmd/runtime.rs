//! A resumable run may hire more than one generation of file readers.
//! Across runs only the bytes matter. Within a batch, reuse their hashes
//! on filesystems with precise change stamps and check again on replacement.
use super::Request;
use anyhow::{Context, Result, ensure};
use librarian_native::{assets, export, parse};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp(u64, u64, u64, i64, i64, i64, i64);

fn stamp(path: &Path) -> Result<Option<Stamp>> {
    let m = path.metadata()?;
    ensure!(m.is_file(), "Expected a runtime file at {}", path.display());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if m.mtime_nsec() != 0 || m.ctime_nsec() != 0 {
            return Ok(Some(Stamp(
                m.dev(),
                m.ino(),
                m.len(),
                m.mtime(),
                m.mtime_nsec(),
                m.ctime(),
                m.ctime_nsec(),
            )));
        }
    }
    #[cfg(windows)]
    {
        use std::{fs::File, os::windows::io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, FILE_BASIC_INFO, FileBasicInfo, GetFileInformationByHandle,
            GetFileInformationByHandleEx,
        };
        let file = File::open(path)?;
        let handle = file.as_raw_handle();
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        let mut basic = FILE_BASIC_INFO::default();
        // SAFETY: the open handle outlives both calls. The output buffers
        // match the requested structures and have exclusive access.
        let known = unsafe {
            GetFileInformationByHandle(handle, &mut info) != 0
                && GetFileInformationByHandleEx(
                    handle,
                    FileBasicInfo,
                    (&raw mut basic).cast(),
                    size_of::<FILE_BASIC_INFO>() as u32,
                ) != 0
        };
        // FAT and network volumes can omit precise change times. Rehash
        // on those volumes instead of treating a coarse mtime as identity.
        let id = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
        if known && id != 0 && basic.ChangeTime % 10_000_000 != 0 {
            return Ok(Some(Stamp(
                u64::from(info.dwVolumeSerialNumber),
                id,
                (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow),
                basic.CreationTime,
                basic.LastWriteTime,
                basic.ChangeTime,
                0,
            )));
        }
    }
    Ok(None)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Inputs {
    pub(super) digests: BTreeMap<String, String>,
    // Keep the names of unavailable candidates too. Installing an engine
    // partway through a run can change selection just as removing it can.
    checks: BTreeMap<String, Option<Stamp>>,
    pub(super) invalid: BTreeSet<String>,
    #[serde(skip)]
    vision: Option<VisionFiles>,
}

enum Candidate {
    Absent,
    Invalid,
    File(PathBuf),
}

fn locate(
    key: &str,
    root: &Path,
    pdfium: Option<&Path>,
    optional: &assets::OptionalReaders,
) -> Result<Candidate> {
    let engines = root.join("engines");
    let managed = |folder, result: Result<PathBuf>| match result {
        Ok(path) => Candidate::File(path),
        Err(_) if assets::missing(&engines, &[folder]).is_empty() => Candidate::Invalid,
        Err(_) => Candidate::Absent,
    };
    Ok(match key {
        "librarian" => Candidate::File(std::env::current_exe()?),
        "pdfium" => match pdfium {
            Some(path) if path.is_file() => Candidate::File(path.to_owned()),
            Some(_) => Candidate::Invalid,
            None => managed("pdfium", parse::pdfium_engine(root)),
        },
        _ => {
            let (folder, file) = key.split_once('/').context("Invalid engine key")?;
            if assets::LANGUAGES.contains(&folder) {
                let index = match file {
                    "inference.onnx" => 0,
                    "inference.yml" => 1,
                    _ => anyhow::bail!("Invalid reader key"),
                };
                match optional.ready.get(folder) {
                    Some(pair) => Candidate::File(pair[index].clone()),
                    None if optional.invalid.contains(&folder) => Candidate::Invalid,
                    None => Candidate::Absent,
                }
            } else {
                managed(folder, assets::locate(&engines, folder, file))
            }
        }
    })
}

// Only the coordinator runs the local vision server. Workers receive its
// digests for attribution, never its executable path or a second copy of
// the model to hash at each restart.
#[derive(Clone, Debug)]
struct VisionFiles {
    program: PathBuf,
    versions: [Option<Stamp>; 3],
}

fn vision_files(root: &Path, program: &Path) -> Result<[(&'static str, PathBuf); 3]> {
    let engines = root.join("engines");
    Ok([
        ("vision/server", program.to_owned()),
        (
            "vision/model.gguf",
            assets::locate(&engines, "vision", "model.gguf")?,
        ),
        (
            "vision/projector.gguf",
            assets::locate(&engines, "vision", "projector.gguf")?,
        ),
    ])
}

fn measure_file(key: &str, path: &Path) -> Result<(Option<Stamp>, String)> {
    let version = stamp(path)?;
    let digest = super::runtime_digest(path)?;
    ensure!(
        version == stamp(path)?,
        "Runtime {key} changed while measuring it. Restart the parse."
    );
    Ok((version, digest))
}

fn matches_file(path: &Path, before: Option<Stamp>, digest: &str) -> Result<bool> {
    let current = stamp(path)?;
    Ok((before.is_some() && before == current)
        || (digest == export::file_digest(path)? && current == stamp(path)?))
}

impl Inputs {
    pub(super) fn attach_vision(&mut self, root: &Path, program: &Path) -> Result<()> {
        let mut versions = [None; 3];
        let mut measurements = BTreeMap::new();
        for (slot, (key, path)) in versions.iter_mut().zip(vision_files(root, program)?) {
            let (version, digest) = measure_file(key, &path)?;
            *slot = version;
            measurements.insert(key.to_owned(), digest);
        }
        // Commit the set together. A missing projector in a mixed run must
        // leave Office work eligible without publishing partial identities.
        self.vision = Some(VisionFiles {
            program: program.to_owned(),
            versions,
        });
        self.digests.extend(measurements);
        Ok(())
    }

    pub(super) fn verify_vision(&self, root: &Path) -> Result<()> {
        if let Some(vision) = &self.vision {
            for (before, (key, path)) in vision
                .versions
                .into_iter()
                .zip(vision_files(root, &vision.program)?)
            {
                ensure!(
                    matches_file(
                        &path,
                        before,
                        self.digests.get(key).context("Missing vision digest")?
                    )?,
                    "Runtime {key} changed during this batch. Restart the parse."
                );
            }
        }
        Ok(())
    }

    pub(super) fn measure(
        request: &Request<'_>,
        visual: bool,
        optional: &assets::OptionalReaders,
    ) -> Result<Self> {
        let mut inputs = Self::default();
        if request.output.is_none() {
            return Ok(inputs);
        }
        let mut add = |key: String| -> Result<()> {
            let mut version = None;
            match locate(&key, request.root, request.pdfium, optional)? {
                Candidate::Absent => {}
                Candidate::Invalid => {
                    inputs.invalid.insert(key.clone());
                }
                Candidate::File(path) => {
                    let (identity, digest) = measure_file(&key, &path)?;
                    version = identity;
                    inputs.digests.insert(key.clone(), digest);
                }
            }
            inputs.checks.insert(key, version);
            Ok(())
        };
        add("librarian".into())?;
        if visual {
            add("pdfium".into())?;
            let bundled = request.ocr.is_some() && !request.tesseract;
            if request.structure.is_some() || bundled {
                add(format!("onnxruntime/{}", assets::runtime_name()))?;
            }
            if bundled {
                for folder in ["det", "rec"].iter().chain(assets::LANGUAGES) {
                    add(format!("{folder}/inference.onnx"))?;
                    add(format!("{folder}/inference.yml"))?;
                }
            }
            if request.structure.is_some() {
                for folder in assets::STRUCTURE {
                    if *folder != "onnxruntime" {
                        add(format!("{folder}/model.onnx"))?;
                    }
                }
            }
        }
        Ok(inputs)
    }

    pub(super) fn verify(&self, root: &Path, pdfium: Option<&Path>) -> Result<()> {
        self.verify_vision(root)?;
        let optional = if self.checks.contains_key("rec/inference.onnx") {
            assets::optional_readers(&root.join("engines"))
        } else {
            assets::OptionalReaders::default()
        };
        for (key, before) in &self.checks {
            let matches = match (self.digests.get(key), locate(key, root, pdfium, &optional)?) {
                (None, Candidate::Absent) => !self.invalid.contains(key),
                (None, Candidate::Invalid) => self.invalid.contains(key),
                (Some(digest), Candidate::File(path)) => matches_file(&path, *before, digest)?,
                _ => false,
            };
            ensure!(
                matches,
                "Runtime {key} changed during this batch. Restart the parse."
            );
        }
        Ok(())
    }
}
