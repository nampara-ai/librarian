use super::{Element, Layout, Outcome, Parsed, output_paths, reader};
use anyhow::{Context, Result, ensure};
use librarian_core::layout::PageSummary;
use librarian_native::export::{FileVersion, file_version};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom, Write},
};

const RESIDENT: usize = 12 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Page {
    #[serde(flatten)]
    summary: PageSummary,
    reasons: Vec<String>,
    elements: Vec<Element>,
}

enum Pages {
    Resident(BTreeMap<u32, Page>),
    File(File, BTreeMap<u32, (u64, u64)>),
}

impl Pages {
    fn build(layout: Layout, record: &Parsed) -> Result<Self> {
        let doc = layout.document;
        ensure!(
            layout.summary.source == record.source
                && layout.summary.pages == record.pages
                && doc.pages.len() == record.pages as usize,
            "The PDF layout has changed"
        );
        let mut pages = BTreeMap::new();
        for summary in doc.pages {
            let number = summary.number;
            ensure!(
                (1..=record.pages).contains(&number)
                    && pages
                        .insert(
                            number,
                            Page {
                                summary,
                                reasons: Vec::new(),
                                elements: Vec::new(),
                            }
                        )
                        .is_none(),
                "Invalid or repeated PDF page"
            );
        }
        let mut bytes = pages.len() * std::mem::size_of::<Page>();
        for route in doc.routing {
            let page = pages.get_mut(&route.page).context("Unknown routing page")?;
            for reason in route.reasons {
                bytes += reason.capacity() + std::mem::size_of::<String>();
                page.reasons.push(reason);
            }
        }
        for el in doc.elements {
            bytes += std::mem::size_of::<Element>()
                + el.id.capacity()
                + el.role.capacity()
                + el.text.capacity();
            pages
                .get_mut(&el.page)
                .context("Unknown element page")?
                .elements
                .push(el);
        }
        if bytes <= RESIDENT {
            return Ok(Self::Resident(pages));
        }
        let mut file = tempfile::tempfile()?;
        let mut offsets = BTreeMap::new();
        let mut start = 0;
        for (number, page) in pages {
            let bytes = serde_json::to_vec(&page)?;
            file.write_all(&bytes)?;
            offsets.insert(number, (start, bytes.len() as u64));
            start += bytes.len() as u64;
        }
        Ok(Self::File(file, offsets))
    }

    fn page(&mut self, number: u32) -> Result<Value> {
        let mut result = match self {
            Self::Resident(pages) => {
                let page = pages.get(&number).context("Choose a valid PDF page")?;
                serde_json::to_value(page)?
            }
            Self::File(file, offsets) => {
                let &(start, len) = offsets.get(&number).context("Choose a valid PDF page")?;
                ensure!(
                    len <= super::super::PAGE_BYTES as u64,
                    "This layout page is too large to display."
                );
                file.seek(SeekFrom::Start(start))?;
                serde_json::from_reader(BufReader::new(file.take(len)))?
            }
        };
        let obj = result.as_object_mut().context("Invalid page data")?;
        obj.remove("number");
        obj.insert("page".into(), number.into());
        Ok(result)
    }
}

#[derive(Default)]
pub(crate) struct Layouts {
    current: Option<Index>,
    opened: BTreeMap<(String, usize), blake3::Hash>,
}

pub(super) struct Index {
    key: String,
    file: usize,
    versions: (FileVersion, FileVersion),
    pages: Pages,
}

impl Layouts {
    pub(super) fn open(
        &mut self,
        outcome: &Outcome,
        key: &str,
        file: usize,
    ) -> Result<(&mut Index, File)> {
        let slot = &mut self.current;
        let record = outcome
            .files
            .get(file)
            .context("Choose a successful PDF result")?;
        let (markdown, json) = output_paths(record, outcome.destination.as_deref())?;
        let mut source = reader::regular_file(&json)?;
        let mut text = reader::regular_file(&markdown)?;
        ensure!(
            source.metadata()?.len() <= 512 * 1024 * 1024,
            "Open the large layout file directly"
        );
        let versions = (file_version(&mut source)?, file_version(&mut text)?);
        if !slot
            .as_ref()
            .is_some_and(|i| i.key == key && i.file == file && i.versions == versions)
        {
            *slot = None;
            let (layout, digest): (Layout, _) =
                librarian_native::export::read_hashed_json(&mut source)
                    .context("Cannot read the recorded PDF layout")?;
            if let Some(expected) = &record.layout_blake3 {
                ensure!(
                    digest.to_hex().as_str() == expected,
                    "The recorded PDF layout has changed. Parse the original PDF again."
                );
            }
            reader::verify_digest(&mut text, &layout.markdown_blake3)?;
            let pages = Pages::build(layout, record)?;
            ensure!(
                versions == (file_version(&mut source)?, file_version(&mut text)?),
                "The PDF results changed while opening them"
            );
            if record.layout_blake3.is_none() {
                let initial = self.opened.entry((key.into(), file)).or_insert(digest);
                ensure!(
                    *initial == digest,
                    "The earlier layout changed since first opening. Parse the PDF again."
                );
            }
            *slot = Some(Index {
                key: key.into(),
                file,
                versions,
                pages,
            });
        }
        Ok((slot.as_mut().context("No open layout")?, text))
    }
}

impl Index {
    pub(super) fn chunk(&self, mut file: File, offset: u64) -> Result<Value> {
        let chunk = reader::chunk(file.try_clone()?, offset)?;
        ensure!(
            file_version(&mut file)? == self.versions.1,
            "The Markdown changed during the read."
        );
        Ok(chunk)
    }

    pub(super) fn page(&mut self, n: u32, total: u32) -> Result<Value> {
        let mut result = self.pages.page(n)?;
        result["pages"] = total.into();
        Ok(result)
    }
}
