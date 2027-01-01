//! Deterministic document rules. No filesystem, clock, network, or host bindings.
#![forbid(unsafe_code)]

pub mod clean;
pub mod corpus;
mod document;
pub mod editor;
pub mod editorial;
pub mod layout;
mod lexicon;
pub mod locations;
mod markdown;
mod money;
pub mod records;
pub mod studio;

pub use document::*;
pub use markdown::*;
