use super::placing;
use crate::ocr::Vision;
use anyhow::Result;
use image::DynamicImage;
use librarian_core::layout::{PageInput, Rect};

const LONG_EDGE: f32 = 2048.0;
const FINEST: f32 = 400.0 / 72.0;
const MOST_WORDS: usize = 700;
const MOST_TOKENS: usize = 9000;

pub(crate) struct Strip {
    area: Rect,
    longest: usize,
}

pub(crate) fn strips(page: &PageInput, found: &[Rect]) -> Vec<Strip> {
    placing::strips(page, found)
        .into_iter()
        .filter_map(|area| {
            let inside = page.words.iter().filter(|w| area.contains_center(&w.bbox));
            let words = inside.count();
            (1..=MOST_WORDS).contains(&words).then(|| Strip {
                area,
                longest: (800 + 26 * words).min(MOST_TOKENS),
            })
        })
        .collect()
}

pub(crate) fn width(page: &PageInput) -> i32 {
    let scale = FINEST.min(LONG_EDGE / page.width.max(page.height).max(1.0));
    (page.width * scale).round().max(1.0) as i32
}

pub(crate) fn read(
    vision: &Vision,
    page: &mut PageInput,
    image: &DynamicImage,
    found: &[Rect],
    strips: Vec<Strip>,
) -> Result<()> {
    let scale = image.width() as f32 / page.width;
    let level = |at: f32| (at * scale).round().clamp(0.0, image.height() as f32) as u32;
    for Strip { area, longest } in strips {
        let (top, bottom) = (level(area.y), level(area.bottom()));
        if bottom <= top {
            continue;
        }
        let part = image.crop_imm(0, top, image.width(), bottom - top);
        if let Some(reading) = vision.transcribe(&part.into_rgb8(), longest)? {
            placing::adopt(page, found, area, reading.tables());
        }
    }
    Ok(())
}
