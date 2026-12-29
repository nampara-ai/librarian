//! How far a value that is given can be believed: a logistic function of what was
//! measured when it was chosen. The weights were fitted on made-up pages, native
//! and scanned, by `tools/train/pointing/trust.py`.
//! The weight of `full` for a single value is set by hand, because records made
//! of parts of others do not occur on those pages.

/// For a value found at a caption.
#[rustfmt::skip]
const SINGLE: &[f32] = &[
    -2.935, // one
    0.400, // odds
    0.017, // margin
    -1.178, // rivals
    -0.887, // scan
    1.700, // likeness
    0.453, // colon
    0.290, // fit
    0.027, // digits
    0.070, // inside
    -0.136, // right
    -0.312, // below
    -1.641, // long
    -1.649, // doubt
    0.147, // crowded
    3.000, // full
];

/// For a cell of a table that was mapped to a list of records.
#[rustfmt::skip]
const CELL: &[f32] = &[
    -5.139, // one
    1.655, // strength
    3.404, // share
    -0.034, // scan
    -0.000, // headed
    0.119, // digits
    0.000, // long
    -1.093, // spans
    -0.245, // rows
    0.000, // follows
    -1.426, // doubt
    3.761, // full
];

/// What the made-up pages could not teach, in log odds, set by hand on the
/// development half of the benchmark. The text layer of a page that has to be read
/// with OCR loses letters without a trace, and on real pages the words that follow a
/// caption without a gap are more often something else than on made-up ones.
const UNREAD: f32 = -2.;
const FOLLOWS: f32 = -1.2;

/// The confidence of a single value after what is known of its page and its place.
pub fn lowered(sure: f32, unread: bool, follows: bool) -> f32 {
    let sure = sure.clamp(0.01, 0.99);
    let sum = (sure / (1. - sure)).ln()
        + if unread { UNREAD } else { 0. }
        + if follows { FOLLOWS } else { 0. };
    1. / (1. + (-sum).exp())
}

/// The estimate that a value is right, or none when nothing was measured.
pub fn belief(signals: &[f32]) -> Option<f32> {
    let weights = [SINGLE, CELL]
        .into_iter()
        .find(|w| w.len() == signals.len())?;
    let sum: f32 = weights.iter().zip(signals).map(|(w, s)| w * s).sum();
    Some((1. / (1. + (-sum).exp())).clamp(0.01, 0.99))
}
