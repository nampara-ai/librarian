use super::super::reconstruct::tables_of;
use super::super::text::Ctx;
use super::super::{ModelRegion, PageInput};
use super::TableNode;
use std::collections::HashSet;

pub(crate) fn overruled(ctx: &Ctx) -> Vec<usize> {
    let regions = ctx.page.regions.as_deref().unwrap_or_default();
    if !regions.iter().any(ModelRegion::spelled) {
        return Vec::new();
    }
    let read = tables_of(ctx);
    let plain = PageInput {
        regions: Some(regions.iter().filter(|r| !r.spelled()).cloned().collect()),
        ..ctx.page.clone()
    };
    let others = tables_of(&Ctx {
        page: &plain,
        ..*ctx
    });
    let faults = |table: &TableNode| table.flaws(ctx);
    let spelled = regions.iter().enumerate().filter(|(_, r)| r.spelled());
    spelled
        .filter(|(_, region)| {
            let cells = region.table.iter().flat_map(|shape| &shape.cells);
            let own: HashSet<u32> = cells.flat_map(|cell| cell.words.iter().copied()).collect();
            let shares = |table: &&TableNode| {
                2 * table.words().filter(|id| own.contains(id)).count() > table.words().count()
            };
            let Some(reading) = read.iter().find(shares) else {
                return false;
            };
            let words: HashSet<u32> = reading.words().collect();
            let theirs: Vec<&TableNode> = others.iter().filter(shares).collect();
            let all: Vec<u32> = theirs.iter().flat_map(|table| table.words()).collect();
            let held = all.iter().filter(|id| words.contains(id)).count();
            held == words.len()
                && 10 * all.len() <= 12 * held
                && theirs.iter().map(|table| faults(table)).sum::<usize>() < faults(reading)
        })
        .map(|(at, _)| at)
        .collect()
}
