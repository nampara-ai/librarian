//! A resumable run may hire more than one generation of file readers.
//! Across runs only the bytes matter. Within a batch, reuse their hashes
//! on filesystems with precise change stamps and check again on replacement.
use super::Request;
use anyhow::{Context, Result, ensure};
use librarian_native::{assets, export, parse};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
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
    Ok(None)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Inputs {
    pub(super) digests: BTreeMap<String, String>,
    // Keep the names of unavailable candidates too. Installing an engine
    // partway through a run can change selection just as removing it can.
    checks: BTreeMap<String, Option<Stamp>>,
}

fn locate(
    key: &str,
    root: &Path,
    pdfium: Option<&Path>,
    optional: &assets::OptionalReaders,
) -> Result<Option<PathBuf>> {
    match key {
        "librarian" => Ok(Some(std::env::current_exe()?)),
        "pdfium" => Ok(pdfium
            .map(Path::to_owned)
            .or_else(|| parse::pdfium_engine(root).ok())),
        _ => {
            let (folder, file) = key.split_once('/').context("Invalid engine key")?;
            if assets::LANGUAGES.contains(&folder) {
                let index = match file {
                    "inference.onnx" => 0,
                    "inference.yml" => 1,
                    _ => anyhow::bail!("Invalid reader key"),
                };
                return Ok(optional.ready.get(folder).map(|pair| pair[index].clone()));
            }
            Ok(assets::locate(&root.join("engines"), folder, file).ok())
        }
    }
}

impl Inputs {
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
            if let Some(path) = locate(&key, request.root, request.pdfium, optional)? {
                version = stamp(&path)?;
                let digest = export::file_digest(&path)?;
                ensure!(
                    version == stamp(&path)?,
                    "Runtime {key} changed while measuring it. Restart the parse."
                );
                inputs.digests.insert(key.clone(), digest);
            }
            inputs.checks.insert(key, version);
            Ok(())
        };
        add("librarian".into())?;
        if visual {
            add("pdfium".into())?;
            if request.structure.is_some() || request.ocr.is_some() {
                add(format!("onnxruntime/{}", assets::runtime_name()))?;
            }
            if request.ocr.is_some() {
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
        let optional = if self.checks.contains_key("rec/inference.onnx") {
            assets::optional_readers(&root.join("engines"))
        } else {
            assets::OptionalReaders::default()
        };
        for (key, before) in &self.checks {
            let matches = match (self.digests.get(key), locate(key, root, pdfium, &optional)?) {
                (None, None) => true,
                (Some(digest), Some(path)) => {
                    (before.is_some() && *before == stamp(&path)?)
                        || *digest == export::file_digest(&path)?
                }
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
