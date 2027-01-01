use super::ledger::{self, Ledger};
use anyhow::{Context, Result, ensure};
use librarian_native::parse;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Component, Path, PathBuf},
};

const LONGEST: usize = 200;
const MARKDOWN: &str = ".md";
const LAYOUT: &str = ".layout.json";

#[derive(Clone, Debug)]
pub struct Item {
    pub source: PathBuf,
    pub name: PathBuf,
    pub bytes: u64,
}

impl Item {
    pub fn markdown(&self, folder: &Path) -> PathBuf {
        folder.join(extended(&self.name, MARKDOWN))
    }

    pub fn layout(&self, folder: &Path) -> PathBuf {
        folder.join(extended(&self.name, LAYOUT))
    }
}

fn extended(name: &Path, ending: &str) -> PathBuf {
    let mut name = name.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

#[cfg(windows)]
fn ordinary_component(part: &str) -> bool {
    // Windows resolves device names even with an extension. It also accepts
    // alternate streams and aliases with trailing dots or spaces.
    let base = part
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !part.ends_with([' ', '.'])
        && !part.contains(':')
        && !matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !base
            .strip_prefix("COM")
            .or_else(|| base.strip_prefix("LPT"))
            .is_some_and(|n| {
                matches!(
                    n,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
}

pub(super) fn check_output(folder: &Path, name: &Path) -> Result<()> {
    // Path::components drops a final slash or "/.". Appending the output
    // suffix to that spelling would put the file in a different directory.
    let text = name.to_string_lossy();
    ensure!(
        name.components()
            .all(|part| matches!(part, Component::Normal(_)))
            && !text.contains('\0')
            && text
                .split(['/', '\\'])
                .all(|part| !matches!(part, "" | "." | ".."))
            && text.as_bytes().get(1) != Some(&b':'),
        "Unsafe relative output name in {}: {text:?}",
        ledger::NAME
    );
    #[cfg(windows)]
    ensure!(
        text.split(['/', '\\']).all(ordinary_component),
        "Unsafe Windows output name in {}: {text:?}",
        ledger::NAME
    );
    let mut parent = folder.to_owned();
    if let Some(relative) = name.parent() {
        // A recursive run can mirror a source directory into a saved
        // edition below an otherwise valid output root.
        if !relative.as_os_str().is_empty() {
            librarian_native::studio::check_output_folder(&folder.join(relative))?;
        }
        for part in relative.components() {
            parent.push(part);
            if !ledger::directory(&parent)? {
                // The remaining components will be created at publication.
                return Ok(());
            }
        }
    }
    for suffix in [MARKDOWN, LAYOUT] {
        ledger::regular(&folder.join(extended(name, suffix)))?;
    }
    Ok(())
}

#[derive(Default)]
pub struct Found {
    pub files: Vec<PathBuf>,
    pub others: BTreeMap<String, usize>,
}

pub fn collect(
    folder: &Path,
    recursive: bool,
    output: Option<&Path>,
    stopping: impl Fn() -> bool,
) -> Result<Found> {
    let mut found = Found::default();
    let mut seen = HashSet::new();
    let output = output
        .map(Path::canonicalize)
        .transpose()
        .context("Cannot resolve the parse output folder")?;
    let mut waiting = vec![folder.to_owned()];
    while let Some(folder) = waiting.pop() {
        ensure!(!stopping(), "Stopped while listing the source folder");
        let real = folder
            .canonicalize()
            .with_context(|| format!("Cannot read {}", folder.display()))?;
        if librarian_native::studio::recover::is_private_folder(&real)? {
            continue;
        }
        if !seen.insert(real.clone()) {
            continue;
        }
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&folder)
            .with_context(|| format!("Cannot read {}", folder.display()))?
            .take_while(|_| !stopping())
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<Result<_, _>>()
            .with_context(|| format!("Cannot read {}", folder.display()))?;
        ensure!(!stopping(), "Stopped while listing the source folder");
        entries.sort();
        let mut inner = Vec::new();
        for path in entries {
            ensure!(!stopping(), "Stopped while listing the source folder");
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if name.starts_with('.') || name.starts_with("~$") {
                continue;
            }
            if output.as_deref() == Some(real.as_path()) && name.eq_ignore_ascii_case(ledger::NAME)
            {
                continue;
            }
            if path.is_dir() {
                let own = output.is_some() && path.canonicalize().ok() == output;
                if recursive && !own {
                    inner.push(path);
                }
            } else if parse::readable(&path) {
                found.files.push(path);
            } else if output.as_deref() != Some(real.as_path()) {
                let kind = path.extension().map_or("no extension".into(), |e| {
                    e.to_string_lossy().to_lowercase()
                });
                *found.others.entry(kind).or_default() += 1;
            }
        }
        waiting.extend(inner.into_iter().rev());
    }
    Ok(found)
}

fn shortened(name: &str) -> String {
    if name.len() <= LONGEST {
        return name.to_owned();
    }
    let mut end = LONGEST - 9;
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    let digest = blake3::hash(name.as_bytes()).to_hex();
    format!("{}-{}", &name[..end], &digest[..8])
}

pub(super) fn folded(name: &Path) -> String {
    let key = name.to_string_lossy().to_lowercase();
    if cfg!(windows) {
        key.replace('/', "\\")
    } else {
        key
    }
}

pub fn named(sources: Vec<PathBuf>, base: Option<&Path>, ledger: &Ledger) -> Vec<Item> {
    let place = |source: &Path, whole: bool| {
        let folder = base
            .and_then(|base| source.parent()?.strip_prefix(base).ok())
            .unwrap_or(Path::new(""));
        let name = if whole {
            source.file_name()
        } else {
            source.file_stem()
        };
        // Use the same destination spelling here and in the JSONL ledger.
        Path::new(folder.to_string_lossy().as_ref())
            .join(shortened(&name.unwrap_or_default().to_string_lossy()))
    };
    let mut taken: HashMap<String, usize> = HashMap::new();
    for source in &sources {
        *taken.entry(folded(&place(source, false))).or_default() += 1;
    }
    let mut used = HashSet::new();
    let mut items: Vec<Item> = sources
        .into_iter()
        .map(|source| Item {
            bytes: source.metadata().map_or(0, |metadata| metadata.len()),
            name: ledger.name(&source).unwrap_or_default(),
            source,
        })
        .collect();
    for item in &mut items {
        if !item.name.as_os_str().is_empty() && !used.insert(folded(&item.name)) {
            item.name = PathBuf::new();
        }
    }
    // A partial rerun must not claim a previous source's destination just
    // because that source was omitted from this selection.
    used.extend(ledger.names().map(folded));
    for item in items.iter_mut().filter(|i| i.name.as_os_str().is_empty()) {
        let short = place(&item.source, false);
        let key = folded(&short);
        let shared = used.contains(&key) || taken.get(&key).is_some_and(|count| *count > 1);
        let mut name = if shared {
            place(&item.source, true)
        } else {
            short
        };
        let first = name.clone();
        let mut copy = 2;
        while !used.insert(folded(&name)) {
            name = extended(&first, &format!("-{copy}"));
            copy += 1;
        }
        item.name = name;
    }
    items
}
