//! Engine calls belong to a single document. Collect identifiers during a
//! page operation on the thread doing the work, then merge once per page.
//! Threads can be reused and OCR, font checks and layout can revisit a page.
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    sync::{Mutex, PoisonError},
};

type Calls = BTreeSet<&'static str>;

thread_local! {
    static CALLS: RefCell<Option<Calls>> = const { RefCell::new(None) };
}

pub(crate) fn record(engine: &'static str) {
    CALLS.with_borrow_mut(|calls| {
        if let Some(set) = calls {
            set.insert(engine);
        }
    });
}

struct Restore(Option<Calls>);

impl Drop for Restore {
    fn drop(&mut self) {
        CALLS.replace(self.0.take());
    }
}

#[derive(Default)]
pub(super) struct Usage(Mutex<BTreeMap<&'static str, BTreeSet<u32>>>);

impl Usage {
    pub(super) fn on_page<T>(&self, number: u32, read: impl FnOnce() -> T) -> T {
        // Restore nested scopes even if an optional reader unwinds.
        let previous = Restore(CALLS.replace(Some(Calls::new())));
        let value = read();
        let calls = CALLS.take().unwrap_or_default();
        drop(previous);
        if !calls.is_empty() {
            let mut pages = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            for engine in calls {
                pages.entry(engine).or_default().insert(number);
            }
        }
        value
    }

    pub(super) fn counts(self, pages: u32) -> BTreeMap<String, u32> {
        let mut counts: BTreeMap<_, _> = self
            .0
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
            .into_iter()
            .map(|(name, pages)| (name.to_owned(), pages.len() as u32))
            .collect();
        // PDFium also opens pages that never need OCR or layout.
        counts.insert("pdfium".to_owned(), pages);
        counts
    }
}
