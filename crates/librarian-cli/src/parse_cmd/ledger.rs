use super::{Parsed, plan::Item};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::File,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
};

pub const NAME: &str = "librarian-parse.jsonl";

#[derive(Clone, Serialize, Deserialize)]
struct Line {
    source: String,
    status: String,
    program: String,
    settings: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    result: Option<Parsed>,
}

pub struct Ledger {
    file: Option<File>,
    settings: String,
    known: HashMap<String, Line>,
}

fn key(source: &Path) -> String {
    std::path::absolute(source)
        .unwrap_or_else(|_| source.to_owned())
        .display()
        .to_string()
}

impl Ledger {
    pub fn open(folder: Option<&Path>, settings: String) -> Result<Self> {
        let mut known = HashMap::new();
        let mut file = None;
        if let Some(folder) = folder {
            let path = folder.join(NAME);
            let mut options = File::options();
            options.read(true).append(true).create(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let opened = options
                .open(&path)
                .with_context(|| format!("Cannot write {}", path.display()))?;
            let mut whole = true;
            for line in BufReader::new(&opened).split(b'\n') {
                let line = line?;
                whole = false;
                if let Ok(line) = serde_json::from_slice::<Line>(&line) {
                    whole = true;
                    if line.status == "parsed" {
                        known.insert(line.source.clone(), line);
                    }
                }
            }
            if !whole {
                (&opened).write_all(b"\n")?;
            }
            file = Some(opened);
        }
        Ok(Self {
            file,
            settings,
            known,
        })
    }

    pub fn name(&self, source: &Path) -> Option<PathBuf> {
        let name = &self.known.get(&key(source))?.name;
        (!name.is_empty()).then(|| PathBuf::from(name))
    }

    pub fn earlier(&self, source: &Path) -> Option<&Parsed> {
        self.known.get(&key(source))?.result.as_ref()
    }

    pub fn settled(&self, source: &Path) -> Option<&Parsed> {
        let line = self.known.get(&key(source))?;
        line.result
            .as_ref()
            .filter(|result| line.settings == self.settings && result.note.is_none())
    }

    pub fn write<'a>(
        &mut self,
        lines: impl IntoIterator<Item = (&'a Item, Result<&'a Parsed, &'a str>)>,
    ) -> Result<()> {
        let Some(file) = &mut self.file else {
            return Ok(());
        };
        let mut bytes = Vec::new();
        for (item, result) in lines {
            let line = Line {
                source: key(&item.source),
                status: if result.is_ok() { "parsed" } else { "failed" }.into(),
                program: env!("CARGO_PKG_VERSION").into(),
                settings: self.settings.clone(),
                name: item.name.to_string_lossy().into_owned(),
                error: result.err().map(str::to_owned),
                result: result.ok().cloned(),
            };
            serde_json::to_writer(&mut bytes, &line)?;
            bytes.push(b'\n');
        }
        if !bytes.is_empty() {
            file.write_all(&bytes)?;
            file.sync_data()?;
        }
        Ok(())
    }
}
