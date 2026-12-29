//! The readers and models that worked on a document, with the pages.
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{Mutex, PoisonError},
};

pub const PDFIUM: &str = "pdfium";
pub const TESSERACT: &str = "tesseract";

type Pages = BTreeMap<String, BTreeSet<u32>>;

static USED: Mutex<Pages> = Mutex::new(BTreeMap::new());

thread_local! {
    static PAGE: Cell<u32> = const { Cell::new(0) };
}

/// One engine as the summary of a document names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Used {
    pub name: String,
    /// The first characters of the checksum of the installed engine. An engine
    /// that Librarian did not install has none.
    pub sha256: Option<String>,
    pub pages: u32,
}

/// The page that this thread works on.
pub(crate) fn page(number: u32) {
    PAGE.set(number);
}

/// The engine of this folder works on the page of this thread.
pub(crate) fn mark(folder: &str) {
    let page = PAGE.get();
    if page > 0 {
        let mut used = USED.lock().unwrap_or_else(PoisonError::into_inner);
        if !used.get(folder).is_some_and(|pages| pages.contains(&page)) {
            used.entry(folder.to_owned()).or_default().insert(page);
        }
    }
}

/// What was noted since the last call. A process reads one document at a time.
fn take() -> Pages {
    std::mem::take(&mut *USED.lock().unwrap_or_else(PoisonError::into_inner))
}

pub fn begin() {
    take();
}

/// The engines used since `begin`. `own` is a PDFium library that the caller
/// named, which is not the installed one.
pub fn engines(root: &Path, own: Option<&Path>) -> Vec<Used> {
    let entry = |(folder, pages): (String, BTreeSet<u32>)| {
        let managed = folder != TESSERACT && !(folder == PDFIUM && own.is_some());
        let known = managed.then(|| crate::assets::identity(root, &folder).ok());
        let (name, sha256) = match known.flatten() {
            Some((name, digest)) => (name, Some(digest.chars().take(12).collect())),
            None if folder == TESSERACT => ("Tesseract".to_owned(), None),
            None if folder == PDFIUM => ("PDFium".to_owned(), None),
            None => (folder, None),
        };
        let pages = pages.len() as u32;
        Used {
            name,
            sha256,
            pages,
        }
    };
    take().into_iter().map(entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_read_without_ocr_names_pdfium_only() {
        begin();
        for number in [1, 2, 2] {
            page(number);
            mark(PDFIUM);
        }
        // A model that is loaded or tried outside a page has read nothing.
        std::thread::spawn(|| mark("rec")).join().unwrap();
        let folder = Path::new("no engines here");
        let found = engines(folder, Some(Path::new("libpdfium.so")));
        let pdfium = Used {
            name: "PDFium".into(),
            sha256: None,
            pages: 2,
        };
        assert_eq!(found, [pdfium]);
        assert_eq!(engines(folder, None), []);
        page(0);
    }
}
