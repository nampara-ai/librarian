use super::finder::{FIRST, JOINT, SECOND, SIDE};
use super::tables::open::{CROWN, Crown, DITCH, Ditch, SEAM, Seam};
use super::traits::{COUNT, Traits};
use std::sync::LazyLock;

macro_rules! forest {
    ($name:ident, $file:literal, $traits:expr) => {
        static $name: LazyLock<Forest> = LazyLock::new(|| {
            Forest::read(include_bytes!(concat!("trees/", $file)), $traits)
                .expect("the table is whole")
        });
    };
}

forest!(HEADINGS, "headings.bin", COUNT);
forest!(CELLS, "cells.bin", FIRST);
forest!(TABLES, "tables.bin", SECOND);
forest!(SIDES, "sides.bin", SIDE);
forest!(JOINTS, "joints.bin", JOINT);
forest!(DITCHES, "ditches.bin", DITCH);
forest!(SEAMS, "seams.bin", SEAM);
forest!(CROWNS, "crowns.bin", CROWN);
forest!(STROKES, "strokes.bin", FACE);
forest!(SLANTS, "slants.bin", FACE);

pub const FACE: usize = 40;

struct Branch {
    of: u8,
    limit: f32,
    low: i16,
    high: i16,
}

struct Tree {
    branches: Vec<Branch>,
    leaves: Vec<f32>,
}

struct Forest {
    trees: Vec<Tree>,
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }

    fn count(&mut self) -> Option<usize> {
        Some(usize::from(u16::from_le_bytes(self.take()?)))
    }

    fn step(&mut self) -> Option<i16> {
        Some(i16::from_le_bytes(self.take()?))
    }

    fn number(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.take()?))
    }
}

impl Forest {
    fn read(bytes: &[u8], count: usize) -> Option<Self> {
        let mut reader = Reader(bytes);
        let traits = reader.count()?;
        let trees = (0..reader.count()?)
            .map(|_| {
                let branches = (0..reader.count()?)
                    .map(|_| {
                        Some(Branch {
                            of: reader.take::<1>()?[0],
                            limit: reader.number()?,
                            low: reader.step()?,
                            high: reader.step()?,
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
                let leaves = (0..=branches.len())
                    .map(|_| reader.number())
                    .collect::<Option<Vec<_>>>()?;
                Some(Tree { branches, leaves })
            })
            .collect::<Option<Vec<_>>>()?;
        (traits == count && reader.0.is_empty()).then_some(Self { trees })
    }

    fn weigh(&self, traits: &[f32]) -> f32 {
        1.0 / (1.0 + (-self.total(traits)).exp())
    }

    fn total(&self, traits: &[f32]) -> f32 {
        self.trees
            .iter()
            .map(|tree| {
                let mut at = if tree.branches.is_empty() { -1 } else { 0i16 };
                while at >= 0 {
                    let branch = &tree.branches[at as usize];
                    at = if traits[usize::from(branch.of)] <= branch.limit {
                        branch.low
                    } else {
                        branch.high
                    };
                }
                tree.leaves[(-1 - at) as usize]
            })
            .sum()
    }
}

pub(super) fn heading(traits: &Traits) -> f32 {
    HEADINGS.weigh(traits)
}

pub(super) fn cell(traits: &[f32; FIRST]) -> f32 {
    CELLS.weigh(traits)
}

pub(super) fn tabular(traits: &[f32; SECOND]) -> f32 {
    TABLES.weigh(traits)
}

pub(super) fn side(traits: &[f32; SIDE]) -> f32 {
    SIDES.weigh(traits)
}

pub(super) fn joint(traits: &[f32; JOINT]) -> f32 {
    JOINTS.weigh(traits)
}

pub(super) fn seam(traits: &Seam) -> f32 {
    SEAMS.weigh(traits)
}

pub(super) fn crown(traits: &Crown) -> f32 {
    CROWNS.weigh(traits)
}

pub(super) fn ditch(traits: &Ditch) -> f32 {
    DITCHES.weigh(traits)
}

pub fn bold(traits: &[f32; FACE]) -> f32 {
    STROKES.total(traits)
}

pub fn italic(traits: &[f32; FACE]) -> f32 {
    SLANTS.total(traits)
}
