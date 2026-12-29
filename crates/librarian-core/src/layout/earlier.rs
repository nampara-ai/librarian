//! What a file still holds of the pages as they were before they were changed.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// An earlier state of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Earlier {
    /// The state consists of this many bytes from the start of the file.
    pub bytes: u64,
    pub pages: u32,
    pub changed: Vec<Differs>,
}

/// Words by which a page differs. A word that only moved is in neither list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Differs {
    pub page: u32,
    /// Words that stood on the page then and do not today, at most 200.
    pub removed: String,
    pub removed_words: u32,
    /// Words that were added since, at most 200.
    pub added: String,
    pub added_words: u32,
}

/// The pages that had words in an earlier state which they no longer show, with
/// the number of these words in the latest such state.
pub fn hidden_before(states: &[Earlier]) -> BTreeMap<u32, u32> {
    let mut pages = BTreeMap::new();
    for change in states.iter().flat_map(|state| &state.changed) {
        if change.removed_words > 0 {
            pages.entry(change.page).or_insert(change.removed_words);
        }
    }
    pages
}
