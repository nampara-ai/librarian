//! Reads the data back out of drawn charts. A chart in a file is geometry: bars,
//! line vertices, wedges and the printed labels of an axis. The labels fix the
//! scale of the axis, and the scale turns the geometry into numbers.
//!
//! No I/O happens here and nothing refers to a file format: a front end
//! describes a page as a [`Scene`] and receives [`Chart`]s.
mod band;
mod bars;
mod calendar;
mod chart;
mod curves;
mod lattice;
mod legend;
mod marks;
mod months;
mod names;
mod num;
mod pie;
mod plot;
mod printed;
mod proof;
mod read;
mod region;
mod scale;
mod scene;
mod text;
mod title;
mod view;

pub use chart::{Axis, Category, Cell, Chart, Kind, Label, Series, Source, Value};
pub use num::Style;
pub use read::charts;
#[cfg(feature = "explain")]
pub use read::{explain, proofs};
pub use scene::{Dot, Frame, Ink, Run, Scene, Shape, Word};
