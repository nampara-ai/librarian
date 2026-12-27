use super::ledger::Ledger;
use anyhow::{Context, Result};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
};

const LONGEST: usize = 200;
const IMAGES: &str = ".images";
const ATTACHMENTS: &str = ".attachments";
const RESERVED: [&str; 4] = ["con", "prn", "aux", "nul"];

#[derive(Clone, Debug)]
pub struct Item {
    pub source: PathBuf,
    pub name: PathBuf,
    pub bytes: u64,
}

impl Item {
    pub fn markdown(&self, folder: &Path) -> PathBuf {
        folder.join(extended(&self.name, ".md"))
    }

    pub fn layout(&self, folder: &Path) -> PathBuf {
        folder.join(extended(&self.name, ".layout.json"))
    }

    pub fn images(&self, folder: &Path) -> PathBuf {
        folder.join(extended(&self.name, IMAGES))
    }

    pub fn attachments(&self, folder: &Path) -> PathBuf {
        folder.join(extended(&self.name, ATTACHMENTS))
    }
}

pub fn filed(name: &str, data: &[u8], taken: &HashSet<String>) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let safe: String = last
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if "<>:\"|?*".contains(c) { '_' } else { c })
        .collect();
    let safe = safe.trim_matches(['.', ' ']);
    let (stem, ending) = match safe.rsplit_once('.') {
        Some((stem, ending)) if !stem.is_empty() && ending.len() <= 12 => (stem, ending),
        _ if data.starts_with(b"%PDF") => (safe, "pdf"),
        _ => (safe, ""),
    };
    let device = stem.to_lowercase();
    let device = device.trim_end_matches(|c: char| c.is_ascii_digit());
    let stem = match stem {
        "" => "attachment".to_owned(),
        _ if RESERVED.contains(&device) || device == "com" || device == "lpt" => format!("_{stem}"),
        _ => shortened(stem),
    };
    let ending = match ending {
        "" => String::new(),
        ending => format!(".{ending}"),
    };
    let mut name = format!("{stem}{ending}");
    let mut copy = 2;
    while taken.contains(&name.to_lowercase()) {
        name = format!("{stem}-{copy}{ending}");
        copy += 1;
    }
    name
}

fn extended(name: &Path, ending: &str) -> PathBuf {
    let mut name = name.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

#[derive(Default)]
pub struct Found {
    pub files: Vec<PathBuf>,
    pub others: BTreeMap<String, usize>,
}

pub fn kind(path: &Path) -> String {
    path.extension().map_or("no extension".into(), |ending| {
        ending.to_string_lossy().to_lowercase()
    })
}

pub fn collect(
    folder: &Path,
    recursive: bool,
    output: Option<&Path>,
    reads: impl Fn(&Path) -> bool,
) -> Result<Found> {
    let mut found = Found::default();
    let mut seen = HashSet::new();
    let output = output.and_then(|path| path.canonicalize().ok());
    let mut waiting = vec![folder.to_owned()];
    while let Some(folder) = waiting.pop() {
        let real = folder
            .canonicalize()
            .with_context(|| format!("Cannot read {}", folder.display()))?;
        if !seen.insert(real.clone()) {
            continue;
        }
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&folder)
            .with_context(|| format!("Cannot read {}", folder.display()))?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<Result<_, _>>()
            .with_context(|| format!("Cannot read {}", folder.display()))?;
        entries.sort();
        let mut inner = Vec::new();
        for path in entries {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if name.starts_with('.') || name.starts_with("~$") {
                continue;
            }
            if path.is_dir() {
                let own = output.as_deref().is_some_and(|output| {
                    path.canonicalize().is_ok_and(|real| {
                        let side = name.ends_with(IMAGES) || name.ends_with(ATTACHMENTS);
                        real == output || (side && real.starts_with(output))
                    })
                });
                if recursive && !own {
                    inner.push(path);
                }
            } else if reads(&path) {
                found.files.push(path);
            } else if output.as_deref() != Some(real.as_path()) {
                *found.others.entry(kind(&path)).or_default() += 1;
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

pub fn named(
    sources: Vec<PathBuf>,
    base: Option<&Path>,
    whole: bool,
    ledger: &Ledger,
) -> Vec<Item> {
    let place = |source: &Path, whole: bool| {
        let folder = base
            .and_then(|base| source.parent()?.strip_prefix(base).ok())
            .unwrap_or(Path::new(""));
        let name = if whole {
            source.file_name()
        } else {
            source.file_stem()
        };
        folder.join(shortened(&name.unwrap_or_default().to_string_lossy()))
    };
    let folded = |name: &Path| name.to_string_lossy().to_lowercase();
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
    for item in items.iter_mut().filter(|i| i.name.as_os_str().is_empty()) {
        let short = place(&item.source, false);
        let shared = taken.get(&folded(&short)).is_some_and(|count| *count > 1);
        let mut name = if shared || whole {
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
