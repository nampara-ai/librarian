use super::raster;
use librarian_core::layout::{DocumentInput, PageInput, Rect};
use pdfium_render::prelude::{PdfDocument, PdfRenderConfig};

const LETTERS: usize = 16;
const STEP: u8 = 48;
const MARGIN: f32 = 2.0;
const LEAST: usize = 40;
const FURNITURE: f32 = 36.0;

struct Canvas {
    pixels: image::GrayImage,
    explained: Vec<bool>,
    scale: [f32; 2],
}

impl Canvas {
    fn new(pixels: image::GrayImage, page: &PageInput) -> Self {
        Self {
            explained: vec![false; (pixels.width() * pixels.height()) as usize],
            scale: [
                pixels.width() as f32 / page.width,
                pixels.height() as f32 / page.height,
            ],
            pixels,
        }
    }

    fn explain(&mut self, area: Rect) {
        let (wide, high) = self.pixels.dimensions();
        let near = |v: f32, scale: f32, end: u32| (v * scale).clamp(0.0, end as f32) as u32;
        let across = near(area.x, self.scale[0], wide)
            ..near(area.right(), self.scale[0], wide)
                .saturating_add(1)
                .min(wide);
        let down = near(area.y, self.scale[1], high)
            ..near(area.bottom(), self.scale[1], high)
                .saturating_add(1)
                .min(high);
        for y in down {
            let row = (y * wide) as usize;
            self.explained[row + across.start as usize..row + across.end as usize].fill(true);
        }
    }

    fn marks(&self) -> Option<Rect> {
        let (wide, high) = self.pixels.dimensions();
        let shade = |x: u32, y: u32| self.pixels.get_pixel(x, y).0[0];
        let (mut found, mut reach) = (0, [wide, high, 0, 0]);
        for y in 1..high {
            for x in 1..wide {
                let here = shade(x, y);
                let edge =
                    here.abs_diff(shade(x - 1, y)) > STEP || here.abs_diff(shade(x, y - 1)) > STEP;
                if edge && !self.explained[(y * wide + x) as usize] {
                    found += 1;
                    reach = [
                        reach[0].min(x - 1),
                        reach[1].min(y - 1),
                        reach[2].max(x + 1),
                        reach[3].max(y + 1),
                    ];
                }
            }
        }
        (found >= LEAST).then(|| {
            Rect::from_edges(
                reach[0] as f32 / self.scale[0],
                reach[1] as f32 / self.scale[1],
                reach[2] as f32 / self.scale[0],
                reach[3] as f32 / self.scale[1],
            )
        })
    }
}

fn legible(page: &PageInput) -> bool {
    let shown = page.words.iter().filter(|word| !word.hidden);
    let (mut letters, mut signs) = (0, 0);
    for c in shown.flat_map(|word| word.text.chars()) {
        if c.is_alphanumeric() {
            letters += 1;
        } else if !"-–—*•·_.()[]".contains(c) {
            signs += 1;
        }
    }
    signs == 0 || signs < letters
}

fn sparse(page: &PageInput) -> bool {
    let shown = page.words.iter().filter(|word| !word.hidden);
    let mut letters = shown.flat_map(|word| word.text.chars().filter(|c| c.is_alphanumeric()));
    letters.nth(LETTERS - 1).is_none()
}

fn long(area: &Rect) -> bool {
    area.w.max(area.h) >= FURNITURE
}

fn borders(area: &Rect) -> [Rect; 4] {
    let side = |x, y, w, h| Rect::new(x, y, w, h).grow(MARGIN);
    [
        side(area.x, area.y, area.w, 0.0),
        side(area.x, area.bottom(), area.w, 0.0),
        side(area.x, area.y, 0.0, area.h),
        side(area.right(), area.y, 0.0, area.h),
    ]
}

pub fn look(pdf: &PdfDocument<'_>, input: &mut DocumentInput, told: &mut dyn FnMut(bool)) {
    let mut drew = false;
    for (index, page) in input.pages.iter_mut().enumerate() {
        let doubtful = !page.unopened
            && page.width > 0.0
            && page.height > 0.0
            && sparse(page)
            && legible(page)
            && !raster::placements(page, false, false)
                .iter()
                .any(|region| raster::sizable(page, region));
        if !doubtful {
            continue;
        }
        told(true);
        drew = true;
        let config = PdfRenderConfig::new()
            .set_target_width((page.width as i32).clamp(480, 1200))
            .set_maximum_height(1600)
            .limit_render_image_cache_size(true);
        let drawn = pdf.pages().get(index as i32).and_then(|source| {
            let bitmap = source.render_with_config(&config)?;
            bitmap.as_image()
        });
        let Ok(drawn) = drawn else {
            continue;
        };
        let mut canvas = Canvas::new(drawn.to_luma8(), page);
        for word in page.words.iter().filter(|word| !word.hidden) {
            canvas.explain(word.bbox.grow(MARGIN + 0.1 * word.size));
        }
        for rule in page.rules.iter().filter(|rule| long(rule)) {
            canvas.explain(rule.grow(MARGIN));
        }
        let filled = page.fills.iter().filter(|fill| long(fill));
        for fill in filled.chain(&page.frames) {
            for border in borders(fill) {
                canvas.explain(border);
            }
        }
        page.residue = Some(canvas.marks().into_iter().collect());
    }
    if drew {
        told(false);
    }
}
