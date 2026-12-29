use super::{Display, apply, blackout, leftward::Mark, spacing::Cell};
use image::GenericImageView;
use librarian_charts::{Frame, Shape};
use librarian_core::layout::{
    BAR, Exclusion, GlyphReading, MAX_ANNOTATION_SLOTS, Marks, Rect, Word,
};
use pdfium_render::prelude::*;
use std::collections::{HashMap, HashSet};

const LEAST: f32 = 4.0;
const DARK: u8 = 48;
const PALE: u8 = 200;
const VAST: u64 = 12_000_000;
const WITHIN: f32 = 0.95;
const HELD: f32 = 0.7;
const ALIKE: u8 = 8;
const SHOWN: f32 = 0.35;
/// The ink of a letter takes up more than a tenth of its box. Where the colour of
/// the cover leaves less than this, the rest is the edge of a neighbour.
const CLEAR: f32 = 0.93;
/// Fewer pixels prove nothing. A minus sign has hardly any, and a number that
/// loses it still looks right.
const ENOUGH: usize = 12;
const PATHS: usize = 50_000;
const CORNERS: u32 = 400;
const DEPTH: usize = 8;
const BAND: f32 = 24.0;
const DRIFT: f32 = 0.3;
const BARS: usize = 400;
const ABREAST: f32 = 0.6;
const JOIN: f32 = 0.6;
const NEAR: f32 = 1.5;
const LONG: f32 = 1.2;
const LOW: f32 = 0.6;
const HIGH: f32 = 2.2;
const REPLACED: f32 = 0.3;
const SAME: f32 = 0.6;
/// PDFium leaves out a letter that equals one of the last seven, has the same
/// font and stands within 0.07 of the type size of it. A text printed on a box
/// over an older one would lose the letters that both have in the same place.
/// While the letters are read, such a text is moved by this share of its size.
const APART: f32 = 0.1;

#[derive(Debug, Clone, Copy)]
struct Cover {
    rect: Rect,
    ink: [u8; 3],
    before: usize,
    seen: bool,
    /// The number of things painted on the page up to and with this box.
    painted: usize,
}

struct Text {
    rect: Rect,
    key: [u32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Ground {
    Plain { pale: bool },
    Picture,
    Mixed,
}

/// How far a text was moved, on the page and as displayed.
#[derive(Debug, Clone, Copy)]
struct Shift {
    page: (f32, f32),
    shown: (f32, f32),
}

/// The part of the shift of a text that belongs to the place of one letter.
#[derive(Debug, Clone, Copy, Default)]
pub struct Away(Option<Shift>);

impl Away {
    pub fn moved(&self) -> bool {
        self.0.is_some()
    }

    pub fn back(&self, rect: Rect) -> Rect {
        match self.0 {
            Some(shift) => Rect::new(
                rect.x - shift.shown.0,
                rect.y - shift.shown.1,
                rect.w,
                rect.h,
            ),
            None => rect,
        }
    }

    pub fn origin(&self, (x, y): (f32, f32)) -> (f32, f32) {
        match self.0 {
            Some(shift) => (x - shift.page.0, y - shift.page.1),
            None => (x, y),
        }
    }
}

#[derive(Default)]
pub struct Covers {
    grounds: Vec<(Rect, Ground)>,
    boxes: Vec<Cover>,
    texts: Vec<Text>,
    order: HashMap<[u32; 4], usize>,
    away: HashMap<[u32; 4], Shift>,
    /// The boxes that hide words, and the page as it is seen.
    hiding: Vec<Rect>,
    sheet: Option<Sheet>,
    paths: usize,
}

fn key(bounds: &PdfQuadPoints) -> [u32; 4] {
    let r = bounds.to_rect();
    [r.left(), r.bottom(), r.right(), r.top()].map(|side| side.value.to_bits())
}

fn shown(display: &Display, chain: &[PdfMatrix], bounds: &PdfQuadPoints) -> Rect {
    let r = bounds.to_rect();
    let (left, right) = (r.left().value, r.right().value);
    let (low, high) = (r.bottom().value, r.top().value);
    let corners = [(left, low), (right, low), (right, high), (left, high)];
    display.rect(corners.map(|(x, y)| apply(chain, x, y)))
}

fn meets(a: &Rect, b: &Rect) -> bool {
    a.overlap_x(b) > 0.5 && a.overlap_y(b) > 0.5
}

fn shared(a: &Rect, b: &Rect) -> Rect {
    Rect::from_edges(
        a.x.max(b.x),
        a.y.max(b.y),
        a.right().min(b.right()),
        a.bottom().min(b.bottom()),
    )
}

fn inside(outer: &Rect, inner: &Rect) -> bool {
    let (x, y) = (inner.cx(), inner.cy());
    outer.x <= x
        && x <= outer.right()
        && outer.y <= y
        && y <= outer.bottom()
        && outer.overlap_x(inner) * outer.overlap_y(inner) >= HELD * inner.w * inner.h
}

fn upright(points: &[(f32, f32)]) -> Option<Rect> {
    let distinct = match points {
        [first, .., last] if first == last => &points[..points.len() - 1],
        _ => points,
    };
    if distinct.len() != 4 {
        return None;
    }
    let level = (0..4).all(|at| {
        let (a, b) = (distinct[at], distinct[(at + 1) % 4]);
        (a.0 - b.0).abs() <= 0.3 || (a.1 - b.1).abs() <= 0.3
    });
    let edge = |pick: fn(f32, f32) -> f32| {
        let start = distinct[0];
        distinct[1..]
            .iter()
            .fold(start, |a, b| (pick(a.0, b.0), pick(a.1, b.1)))
    };
    let (near, far) = (edge(f32::min), edge(f32::max));
    let rect = Rect::from_edges(near.0, near.1, far.0, far.1);
    (level && rect.finite() && rect.w >= LEAST && rect.h >= LEAST).then_some(rect)
}

fn corners(path: &PdfPagePathObject<'_>, display: &Display, chain: &[PdfMatrix]) -> Vec<Rect> {
    let segments = path.segments();
    if !(4..=CORNERS).contains(&segments.len()) {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut points: Vec<(f32, f32)> = Vec::new();
    let mut curved = false;
    for segment in segments.iter() {
        let kind = segment.segment_type();
        if kind == PdfPathSegmentType::MoveTo {
            found.extend(upright(&points).filter(|_| !curved));
            points.clear();
            curved = false;
        }
        curved |= kind == PdfPathSegmentType::BezierTo;
        let (x, y) = apply(chain, segment.x().value, segment.y().value);
        points.push(display.point(x, y));
    }
    found.extend(upright(&points).filter(|_| !curved));
    found
}

struct Sheet {
    image: image::DynamicImage,
    across: f32,
    down: f32,
}

impl Sheet {
    fn render(page: &PdfPage<'_>, width: f32, height: f32) -> Option<Self> {
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let config = PdfRenderConfig::new()
            .set_target_width(((width * 2.0).ceil() as i32).clamp(480, 2200))
            .set_maximum_height(3200)
            .limit_render_image_cache_size(true);
        let image = page.render_with_config(&config).ok()?.as_image().ok()?;
        let (across, down) = (image.width() as f32 / width, image.height() as f32 / height);
        Some(Self {
            image,
            across,
            down,
        })
    }

    fn pixels(&self, area: &Rect) -> Vec<[u8; 3]> {
        self.within(area, 1.0)
    }

    /// The part of a word that lies on a box. The ink of a narrow letter such as
    /// "n" stands at the edges of its box, so only the edge of the cover is left
    /// out.
    fn on(&self, word: &Rect, cover: &Rect) -> Vec<[u8; 3]> {
        let (x, y) = (1.0 / self.across, 1.0 / self.down);
        let (right, bottom) = (cover.right() - x, cover.bottom() - y);
        let inner = Rect::from_edges(cover.x + x, cover.y + y, right, bottom);
        self.within(&shared(word, &inner), 0.0)
    }

    fn within(&self, area: &Rect, margin: f32) -> Vec<[u8; 3]> {
        let cut = |low: f32, high: f32, scale: f32, limit: u32| {
            let (low, high) = (
                (low * scale).ceil() + margin,
                (high * scale).floor() - margin,
            );
            (low.max(0.0) as u32)..(high.max(0.0) as u32).min(limit)
        };
        let columns = cut(area.x, area.right(), self.across, self.image.width());
        let rows = cut(area.y, area.bottom(), self.down, self.image.height());
        rows.flat_map(|y| columns.clone().map(move |x| (x, y)))
            .map(|(x, y)| {
                let [r, g, b, _] = self.image.get_pixel(x, y).0;
                [r, g, b]
            })
            .collect()
    }
}

fn alike(a: &[u8; 3], b: &[u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= ALIKE)
}

fn uniform(pixels: &[[u8; 3]]) -> Option<[u8; 3]> {
    let first = *pixels.first()?;
    (pixels.len() >= ENOUGH && pixels.iter().all(|p| alike(p, &first))).then_some(first)
}

/// Whether a cover of this colour hides the word in a place of more than one
/// colour. `replaced` says that another word that can be seen stands there.
fn buried_by(ink: &[u8; 3], pixels: &[[u8; 3]], replaced: bool) -> bool {
    let same = pixels.iter().filter(|p| alike(p, ink)).count() as f32;
    let share = |least: f32| same >= least * pixels.len() as f32;
    if replaced {
        share(SHOWN)
    } else {
        pixels.len() >= ENOUGH && share(CLEAR)
    }
}

impl Covers {
    pub fn notes(&mut self, page: &PdfPage<'_>, display: Display, width: f32, height: f32) {
        use PdfPageAnnotationType as A;
        let notes = page.annotations();
        let mut areas = Vec::new();
        for index in 0..notes.len().min(MAX_ANNOTATION_SLOTS) {
            let Ok(note) = notes.get(index) else {
                continue;
            };
            let kind = note.annotation_type();
            if !matches!(kind, A::Highlight | A::Square | A::Polygon | A::Ink) || note.is_hidden() {
                continue;
            }
            let before = areas.len();
            if kind == A::Highlight {
                areas.extend(note.attachment_points().iter().map(|quad| {
                    let corner = |x: PdfPoints, y: PdfPoints| (x.value, y.value);
                    display.rect([
                        corner(quad.x1(), quad.y1()),
                        corner(quad.x2(), quad.y2()),
                        corner(quad.x3(), quad.y3()),
                        corner(quad.x4(), quad.y4()),
                    ])
                }));
            }
            if areas.len() == before
                && let Ok(bounds) = note.bounds()
            {
                areas.push(shown(&display, &[], &PdfQuadPoints::from_rect(&bounds)));
            }
        }
        areas.retain(|area| area.finite() && area.w >= LEAST && area.h >= LEAST);
        if areas.is_empty() {
            return;
        }
        let Some(sheet) = Sheet::render(page, width, height) else {
            return;
        };
        for rect in areas {
            let inner = rect.grow(-0.1 * rect.w.min(rect.h));
            if let Some(ink) = uniform(&sheet.pixels(&inner)) {
                self.boxes.push(Cover {
                    rect,
                    ink,
                    before: usize::MAX,
                    seen: true,
                    painted: usize::MAX,
                });
            }
        }
    }

    pub fn blackened(&self, area: &Rect) -> bool {
        self.boxes.iter().any(|cover| {
            cover.seen && cover.rect == *area && cover.ink.iter().all(|part| *part <= DARK)
        })
    }

    /// `hidden` are the places of the texts that the order of paint shows to be hidden.
    pub fn survey(&mut self, page: &mut PdfPage<'_>, display: Display, hidden: &[Rect]) {
        self.walk(page.objects().iter(), &mut Vec::new(), &display, 0);
        if self.boxes.is_empty() && hidden.is_empty() {
            self.texts.clear();
        }
        let mut replacing = self.replacing();
        for old in hidden {
            let at = self.texts.iter().position(|text| text.rect == *old);
            let later = self
                .texts
                .iter()
                .enumerate()
                .skip(at.map_or(usize::MAX, |at| at + 1));
            replacing.extend(
                later
                    .filter(|(_, text)| meets(old, &text.rect))
                    .map(|(at, _)| at),
            );
        }
        if !replacing.is_empty() {
            // Otherwise PDFium writes the page anew after each move.
            page.set_content_regeneration_strategy(PdfPageContentRegenerationStrategy::Manual);
            let mut chain = Vec::new();
            texts(
                page.objects().iter(),
                &mut chain,
                &mut 0,
                0,
                &mut |at, object, chain| {
                    if replacing.contains(&at) {
                        self.shift(at, object, chain, &display);
                    }
                },
            );
        }
        for (at, text) in self.texts.iter().enumerate() {
            self.order.insert(text.key, at);
        }
    }

    /// The texts printed on a box over an older text.
    fn replacing(&self) -> HashSet<usize> {
        let mut found = HashSet::new();
        for cover in self.boxes.iter().filter(|cover| !cover.seen) {
            let (old, new) = self.texts.split_at(cover.before);
            let on = |text: &&Text| meets(&cover.rect, &text.rect);
            let old: Vec<&Text> = old.iter().filter(on).collect();
            for (at, text) in new.iter().enumerate().filter(|(_, text)| on(text)) {
                if old.iter().any(|old| meets(&old.rect, &text.rect)) {
                    found.insert(cover.before + at);
                }
            }
        }
        found
    }

    fn shift(
        &mut self,
        at: usize,
        object: &mut PdfPageObject<'_>,
        chain: &[PdfMatrix],
        display: &Display,
    ) {
        let Some(size) = object.as_text_object().map(|text| text.scaled_font_size()) else {
            return;
        };
        let up = APART * size.value.abs();
        if object
            .translate(PdfPoints::ZERO, PdfPoints::new(up))
            .is_err()
        {
            return;
        }
        let Ok(bounds) = object.bounds() else {
            return;
        };
        let (from, to) = (apply(chain, 0.0, 0.0), apply(chain, 0.0, up));
        let (first, last) = (display.point(from.0, from.1), display.point(to.0, to.1));
        self.texts[at].key = key(&bounds);
        self.away.insert(
            key(&bounds),
            Shift {
                page: (to.0 - from.0, to.1 - from.1),
                shown: (last.0 - first.0, last.1 - first.1),
            },
        );
    }

    /// How far the letter stands from its place because its text was moved.
    pub fn away(&self, character: &PdfPageTextChar<'_>) -> Away {
        if self.away.is_empty() {
            return Away::default();
        }
        let bounds = character.text_object().and_then(|object| object.bounds());
        Away(bounds.ok().and_then(|b| self.away.get(&key(&b)).copied()))
    }

    /// Moves the texts back to their places after the letters have been read.
    pub fn settle(&mut self, page: &PdfPage<'_>) {
        if self.away.is_empty() {
            return;
        }
        let away = std::mem::take(&mut self.away);
        texts(
            page.objects().iter(),
            &mut Vec::new(),
            &mut 0,
            0,
            &mut |_, object, _| {
                let moved = object.bounds().is_ok_and(|b| away.contains_key(&key(&b)));
                let size = object.as_text_object().map(|text| text.scaled_font_size());
                if let Some(size) = size.filter(|_| moved) {
                    let down = -APART * size.value.abs();
                    let _ = object.translate(PdfPoints::ZERO, PdfPoints::new(down));
                }
            },
        );
    }

    fn walk<'a>(
        &mut self,
        objects: impl Iterator<Item = PdfPageObject<'a>>,
        chain: &mut Vec<PdfMatrix>,
        display: &Display,
        depth: usize,
    ) {
        for object in objects {
            match &object {
                PdfPageObject::Text(_) => {
                    if let Ok(bounds) = object.bounds() {
                        self.texts.push(Text {
                            rect: shown(display, chain, &bounds),
                            key: key(&bounds),
                        });
                    }
                }
                PdfPageObject::XObjectForm(form) => {
                    if depth < DEPTH
                        && let Ok(matrix) = object.matrix()
                    {
                        chain.push(matrix);
                        self.walk(form.iter(), chain, display, depth + 1);
                        chain.pop();
                    }
                }
                PdfPageObject::Path(path) => self.path(&object, path, chain, display),
                PdfPageObject::Image(_) => {
                    if let Ok(bounds) = object.bounds() {
                        let place = shown(display, chain, &bounds);
                        self.grounds.push((place, Ground::Picture));
                    }
                }
                PdfPageObject::Shading(_) => {
                    if let Ok(bounds) = object.bounds() {
                        let place = shown(display, chain, &bounds);
                        self.grounds.push((place, Ground::Mixed));
                    }
                }
                _ => {}
            }
        }
    }

    fn path(
        &mut self,
        object: &PdfPageObject<'_>,
        path: &PdfPagePathObject<'_>,
        chain: &mut Vec<PdfMatrix>,
        display: &Display,
    ) {
        self.paths += 1;
        if self.paths > PATHS {
            return;
        }
        let Ok(bounds) = object.bounds() else {
            return;
        };
        let area = shown(display, chain, &bounds);
        if !area.finite() || area.w < LEAST || area.h < LEAST {
            return;
        }
        let filled = !matches!(path.fill_mode(), Ok(PdfPathFillMode::None) | Err(_));
        let colour = object.fill_color().ok().filter(|_| filled);
        let solid = colour.filter(|c| c.alpha() == 255 && !object.has_transparency());
        let Some(colour) = solid else {
            if filled || path.is_stroked().unwrap_or(true) {
                self.grounds.push((area, Ground::Mixed));
            }
            return;
        };
        let ink = [colour.red(), colour.green(), colour.blue()];
        let pale = ink.iter().all(|part| *part >= PALE);
        self.grounds.push((area, Ground::Plain { pale }));
        let dark = ink.iter().all(|part| *part <= DARK);
        let holds = |rect: &Rect| self.texts.iter().any(|text| meets(rect, &text.rect));
        if !(dark || holds(&area)) {
            return;
        }
        let Ok(own) = object.matrix() else {
            return;
        };
        chain.push(own);
        let boxes = corners(path, display, chain);
        chain.pop();
        let (before, painted) = (self.texts.len(), self.grounds.len());
        let boxes = boxes.into_iter().filter(|rect| dark || holds(rect));
        let covers: Vec<Cover> = boxes
            .map(|rect| Cover {
                rect,
                ink,
                before,
                seen: false,
                painted,
            })
            .collect();
        self.boxes.extend(covers);
    }

    pub fn doubtful(&self, page: &PdfPage<'_>, words: &[Word], pale: &mut Vec<usize>) -> bool {
        let last = |place: &Rect| {
            self.grounds.iter().rposition(|(ground, _)| {
                meets(ground, place) || (ground.w <= LEAST && ground.contains_center(place))
            })
        };
        pale.retain(|&at| {
            let place = &words[at].bbox;
            let plain = last(place).is_some_and(|at| {
                let (ground, kind) = &self.grounds[at];
                *kind == Ground::Plain { pale: false }
                    && ground.intersection_area(place) >= WITHIN * place.area()
            });
            words[at].excluded.is_none() && !plain
        });
        let picture = |(_, kind): &&(Rect, Ground)| *kind == Ground::Picture;
        if pale.is_empty() || !self.grounds.iter().any(|ground| picture(&ground)) {
            return false;
        }
        let mut vast = Vec::new();
        pictures(page.objects().iter(), 0, &mut vast);
        let order = |at: usize| self.grounds[..at].iter().filter(picture).count();
        pale.retain(|&word| {
            !last(&words[word].bbox).is_some_and(|at| {
                self.grounds[at].1 == Ground::Picture && vast.get(order(at)) == Some(&true)
            })
        });
        let heavy = |at: usize| vast.get(order(at)) == Some(&true);
        let large: Vec<&Rect> = (0..self.grounds.len())
            .filter(|&at| self.grounds[at].1 == Ground::Picture && heavy(at))
            .map(|at| &self.grounds[at].0)
            .collect();
        let apart = |word: &usize| !large.iter().any(|area| meets(area, &words[*word].bbox));
        !pale.is_empty() && !large.is_empty() && pale.iter().all(apart)
    }

    pub fn over(
        &self,
        character: &PdfPageTextChar<'_>,
        bbox: &Rect,
        hidden: bool,
    ) -> Option<usize> {
        if self.boxes.is_empty() {
            return None;
        }
        let mut drawn = None;
        self.boxes.iter().position(|cover| {
            if !inside(&cover.rect, bbox) {
                return false;
            }
            if cover.seen || hidden {
                return cover.seen || cover.ink.iter().all(|part| *part <= DARK);
            }
            let at = *drawn.get_or_insert_with(|| {
                let object = character.text_object().ok()?;
                self.order.get(&key(&object.bounds().ok()?)).copied()
            });
            at.is_some_and(|at| at < cover.before)
        })
    }

    pub fn bars(&self, page: &PdfPage<'_>, width: f32, height: f32, words: &mut Vec<Word>) {
        let dark = |cover: &&Cover| cover.ink.iter().all(|part| *part <= DARK);
        let mut bars: Vec<(Rect, bool)> = Vec::new();
        for cover in self.boxes.iter().filter(dark) {
            let rect = cover.rect;
            let joined = bars.iter_mut().find(|(bar, _)| {
                bar.overlap_y(&rect) >= ABREAST * bar.h.max(rect.h)
                    && rect.x - bar.right() <= JOIN * rect.h
                    && bar.x - rect.right() <= JOIN * rect.h
            });
            match joined {
                Some((bar, seen)) => {
                    *bar = bar.union(&rect);
                    *seen &= cover.seen;
                }
                None => bars.push((rect, cover.seen)),
            }
        }
        if bars.is_empty() || bars.len() > BARS {
            return;
        }
        let shown = |word: &&Word| word.excluded.is_none() && !word.hidden && !word.rotated;
        let beside = |bar: &Rect| {
            words
                .iter()
                .enumerate()
                .filter(|(_, word)| shown(word))
                .filter(|(_, word)| {
                    let gap = (word.bbox.x - bar.right()).max(bar.x - word.bbox.right());
                    bar.overlap_y(&word.bbox) >= ABREAST * word.bbox.h
                        && (LOW..=HIGH).contains(&(bar.h / word.size.max(1.0)))
                        && gap <= NEAR * word.size
                        && word.text.chars().any(char::is_alphanumeric)
                })
                .min_by(|a, b| {
                    let gap = |w: &Word| (w.bbox.x - bar.right()).max(bar.x - w.bbox.right());
                    gap(a.1).total_cmp(&gap(b.1))
                })
                .map(|(at, _)| at)
        };
        let clear = |bar: &Rect| {
            !words
                .iter()
                .filter(shown)
                .any(|word| bar.intersection_area(&word.bbox) >= 0.5 * word.bbox.area())
        };
        let found: Vec<(Rect, bool, usize)> = bars
            .iter()
            .filter(|(bar, _)| bar.w >= LONG * bar.h && clear(bar))
            .filter_map(|(bar, seen)| Some((*bar, *seen, beside(bar)?)))
            .collect();
        let sheet = found
            .iter()
            .any(|(_, seen, _)| !seen)
            .then(|| Sheet::render(page, width, height))
            .flatten();
        for (bar, seen, at) in found {
            let painted = |sheet: &Sheet| {
                uniform(&sheet.pixels(&bar.grow(-0.1 * bar.h)))
                    .is_some_and(|ink| ink.iter().all(|part| *part <= DARK))
            };
            if !seen && !sheet.as_ref().is_some_and(painted) {
                continue;
            }
            let near = &words[at];
            let mark = Word {
                text: BAR.to_owned(),
                bbox: Rect::new(bar.x, near.bbox.y, bar.w, near.bbox.h),
                hyphen: false,
                superscript_start: None,
                scripts: Vec::new(),
                marks: Marks::default(),
                ..near.clone()
            };
            words.push(mark);
        }
    }

    pub fn buried(&self, page: &PdfPage<'_>, width: f32, height: f32, words: &mut Vec<Word>) {
        let picture = |(area, kind): &(Rect, Ground)| {
            *kind == Ground::Picture && area.area() >= 0.5 * width * height
        };
        let layer = |word: &Word| word.hidden && word.excluded.is_none();
        if !words.iter().any(layer) || !self.grounds.iter().any(picture) {
            return;
        }
        if let Some(sheet) = Sheet::render(page, width, height) {
            let found = blackout::find(&sheet.image.to_luma8(), width, height, words);
            blackout::write(found, words);
        }
    }

    /// Sets aside the words that a box hides. Returns the number of those that
    /// can be seen although another text is printed on them.
    pub fn confirm(
        &mut self,
        page: &PdfPage<'_>,
        width: f32,
        height: f32,
        words: &mut [Word],
        beneath: &[(usize, usize)],
    ) -> u32 {
        if beneath.is_empty() {
            return 0;
        }
        let sheet = beneath
            .iter()
            .any(|(_, cover)| !self.boxes[*cover].seen)
            .then(|| Sheet::render(page, width, height))
            .flatten();
        let buried: HashSet<usize> = beneath.iter().map(|(at, _)| *at).collect();
        let visible: Vec<Rect> = (0..words.len())
            .filter(|at| !buried.contains(at) && !words[*at].hidden)
            .map(|at| words[at].bbox)
            .collect();
        let mut mixed = 0;
        let mut hiding: Vec<Rect> = Vec::new();
        for &(at, cover) in beneath {
            let (word, cover) = (&mut words[at], &self.boxes[cover]);
            let over = visible.iter().map(|b| b.intersection_area(&word.bbox));
            let replaced = over.sum::<f32>() >= REPLACED * word.bbox.area();
            let hides = || {
                let pixels = sheet.as_ref()?.on(&word.bbox, &cover.rect);
                if let Some(ink) = uniform(&pixels) {
                    // A box that a clipping path cuts off is not seen. Then the
                    // even colour is that of the paper.
                    let later = self.grounds.get(cover.painted..).unwrap_or_default();
                    let painted = || later.iter().any(|(area, _)| meets(area, &word.bbox));
                    let hides = alike(&ink, &cover.ink) || painted();
                    let dark = ink.iter().all(|part| *part <= DARK);
                    return Some(hides && (!word.hidden || dark));
                }
                Some(!word.hidden && buried_by(&cover.ink, &pixels, replaced))
            };
            let hides = cover.seen || hides() == Some(true);
            word.excluded = hides.then_some(Exclusion::Covered);
            hiding.extend(hides.then_some(cover.rect));
            mixed += u32::from(word.excluded.is_none() && !word.hidden && replaced);
        }
        self.sheet = sheet.filter(|_| !hiding.is_empty());
        self.hiding = hiding;
        mixed
    }

    /// Whether one of the boxes that hide words of the page lies over this place.
    pub fn hides(&self, place: &Rect) -> bool {
        self.hiding.iter().any(|cover| inside(cover, place))
    }

    /// Whether a shape can be seen. Where words are hidden, a drawing is often
    /// hidden with them, and a chart must not be read from it. No other shape is
    /// asked for.
    pub fn shows(&self, shape: &Shape) -> bool {
        let dots = shape.runs.iter().flat_map(|run| &run.dots);
        let Some(f) = Frame::around(dots.map(|d| (d.x, d.y))).filter(|_| !self.hiding.is_empty())
        else {
            return true;
        };
        let area = Rect::from_edges(f.x0, f.y0, f.x1, f.y1);
        // An annotation lies over everything that is painted on the page.
        let mut above = self.boxes.iter().filter(|cover| cover.seen);
        if above.any(|cover| inside(&cover.rect, &area)) {
            return false;
        }
        let near = self.hiding.iter().any(|cover| meets(cover, &area));
        let Some(sheet) = self.sheet.as_ref().filter(|_| near) else {
            return true;
        };
        let around = sheet.pixels(&area.grow(shape.width + 1.0));
        let own = || [shape.fill, shape.stroke].into_iter().flatten();
        uniform(&around).is_none_or(|ink| own().any(|part| alike(&part, &ink)))
    }
}

/// Of the words that the order of paint shows to be hidden, those to leave out, and
/// the number of the others. A word stays where its letters are drawn once more as
/// shapes, unless a word that was read stands in its place.
pub fn left_out(words: &[Word], hidden: Vec<usize>, redrawn: &[Rect]) -> (Vec<usize>, u32) {
    let visible: Vec<Rect> = (0..words.len())
        .filter(|at| !hidden.contains(at))
        .map(|at| &words[at])
        .filter(|word| word.excluded.is_none() && !word.hidden)
        .map(|word| word.bbox)
        .collect();
    let covers = |others: &[Rect], place: &Rect, least: f32| {
        let over = others.iter().map(|b| b.intersection_area(place));
        over.sum::<f32>() >= least * place.area()
    };
    let (stay, gone): (Vec<usize>, Vec<usize>) = (hidden.into_iter())
        .filter(|at| words[*at].excluded.is_none())
        .partition(|at| {
            let place = &words[*at].bbox;
            covers(redrawn, place, HELD) && !covers(&visible, place, REPLACED)
        });
    (gone, stay.len() as u32)
}

/// Visits the texts in the order of `Covers::walk`, with their number.
fn texts<'a>(
    objects: impl Iterator<Item = PdfPageObject<'a>>,
    chain: &mut Vec<PdfMatrix>,
    count: &mut usize,
    depth: usize,
    visit: &mut dyn FnMut(usize, &mut PdfPageObject<'_>, &[PdfMatrix]),
) {
    for mut object in objects {
        if matches!(object, PdfPageObject::Text(_)) {
            if object.bounds().is_ok() {
                visit(*count, &mut object, chain);
                *count += 1;
            }
        } else if let Some(form) = object.as_x_object_form_object()
            && depth < DEPTH
            && let Ok(matrix) = object.matrix()
        {
            chain.push(matrix);
            texts(form.iter(), chain, count, depth + 1, visit);
            chain.pop();
        }
    }
}

fn vast(image: &PdfPageImageObject<'_>) -> bool {
    let side = |length: Result<Pixels, PdfiumError>| length.map_or(0, |v| v.max(0) as u64);
    let filters = image.filters();
    filters.iter().any(|filter| filter.name() == "JPXDecode")
        || side(image.width()) * side(image.height()) > VAST
}

fn pictures<'a>(
    objects: impl Iterator<Item = PdfPageObject<'a>>,
    depth: usize,
    found: &mut Vec<bool>,
) {
    for object in objects {
        match &object {
            PdfPageObject::Image(image) if object.bounds().is_ok() => found.push(vast(image)),
            PdfPageObject::XObjectForm(form) if depth < DEPTH && object.matrix().is_ok() => {
                pictures(form.iter(), depth + 1, found);
            }
            _ => {}
        }
    }
}

pub fn still(page: &PdfPage<'_>, hide: bool) {
    for mut object in page.objects().iter() {
        if object.as_image_object().is_some_and(vast) {
            let _ = if hide {
                object.set_inactive()
            } else {
                object.set_active()
            };
        }
    }
}

pub fn rejoin(
    severed: &[usize],
    words: &mut Vec<Word>,
    cells: &mut Vec<Cell>,
    marks: &mut [Mark],
    pale: &mut Vec<usize>,
    digits: &mut [(usize, GlyphReading)],
) {
    for &at in severed.iter().rev() {
        let whole = |word: &Word| word.excluded.is_none();
        let split = at < words.len()
            && whole(&words[at - 1])
            && whole(&words[at])
            && words[at - 1].line == words[at].line
            && words[at - 1].hidden == words[at].hidden;
        if !split {
            continue;
        }
        let (tail, cell) = (words.remove(at), cells.remove(at));
        let head = &mut words[at - 1];
        let length = head.text.len() as u32;
        let raised = tail.superscript_start.map(|start| start + length);
        head.superscript_start = head.superscript_start.or(raised);
        head.scripts
            .extend(tail.scripts.into_iter().map(|mut script| {
                script.start += length;
                script.end += length;
                script
            }));
        head.text.push_str(&tail.text);
        head.bbox = head.bbox.union(&tail.bbox);
        head.hyphen = tail.hyphen;
        cells[at - 1].bounds = cells[at - 1].bounds.union(&cell.bounds);
        for mark in marks.iter_mut().filter(|mark| mark.word >= at) {
            mark.word -= 1;
        }
        for word in pale.iter_mut().filter(|word| **word >= at) {
            *word -= 1;
        }
        pale.dedup();
        for (word, digit) in digits.iter_mut().filter(|(word, _)| *word >= at) {
            digit.byte += if *word == at { length } else { 0 };
            *word -= 1;
        }
    }
}

fn echoes(whole: &Word, part: &Word) -> bool {
    if whole.text == part.text {
        return true;
    }
    let letters = whole.text.chars().count() as f32;
    let along = whole.quarter_turns % 2 == 1;
    let (start, reach, place) = if along {
        (whole.bbox.y, whole.bbox.h, part.bbox.y)
    } else {
        (whole.bbox.x, whole.bbox.w, part.bbox.x)
    };
    whole.text.match_indices(part.text.as_str()).any(|(at, _)| {
        let before = whole.text[..at].chars().count() as f32;
        (start + reach * before / letters - place).abs() <= DRIFT * whole.size.max(1.0)
    })
}

pub fn repeated(words: &mut [Word]) {
    let band = |y: f32| (y / BAND).floor() as i64;
    let mut order: Vec<usize> = (0..words.len())
        .filter(|&at| {
            let word = &words[at];
            !word.hidden && word.excluded.is_none() && word.bbox.area() > 0.0
        })
        .collect();
    order.sort_by_key(|&at| std::cmp::Reverse(words[at].text.len()));
    let mut placed: HashMap<i64, Vec<usize>> = HashMap::new();
    let mut again = Vec::new();
    for at in order {
        let word = &words[at];
        let row = band(word.bbox.cy());
        let near = (row - 1..=row + 1)
            .filter_map(|row| placed.get(&row))
            .flatten()
            .any(|&other| {
                let known = &words[other];
                let shared = known.bbox.intersection_area(&word.bbox);
                shared >= SAME * word.bbox.area()
                    && word.size >= SAME * known.size
                    && echoes(known, word)
            });
        if near {
            again.push(at);
        } else {
            placed.entry(row).or_default().push(at);
        }
    }
    for at in again {
        words[at].excluded = Some(Exclusion::Repeated);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use librarian_charts::{Dot, Run};

    fn word(text: &str, x: f32, w: f32) -> Word {
        Word {
            text: text.to_owned(),
            bbox: Rect::new(x, 100.0, w, 8.0),
            size: 10.0,
            ..Word::default()
        }
    }

    #[test]
    fn a_word_printed_twice_is_read_once_and_a_word_beside_it_stays() {
        let mut words = vec![
            word("Renville", 50.0, 40.0),
            word("Renville", 50.4, 40.0),
            word("Ren", 50.2, 15.0),
            word("vil", 50.2, 15.0),
            word("Renville", 95.0, 40.0),
        ];
        repeated(&mut words);
        let kept: Vec<bool> = words.iter().map(|word| word.excluded.is_none()).collect();
        assert_eq!(kept, [true, false, false, true, true]);
    }

    #[test]
    fn a_place_with_few_pixels_does_not_hide_a_minus_sign() {
        let (blue, black) = ([0, 0, 255], [0; 3]);
        assert!(!buried_by(&blue, &[], false));
        assert!(!buried_by(&blue, &[blue; 8], false));
        let mut place = vec![blue; 60];
        place.push(black);
        assert!(buried_by(&blue, &place, false));
        place.extend([black; 8]);
        assert!(!buried_by(&blue, &place, false));
        assert!(buried_by(&blue, &place, true));
    }

    #[test]
    fn a_hidden_word_stays_where_its_letters_are_drawn_as_shapes() {
        let hidden = word("85", 10.0, 20.0);
        let place = hidden.bbox;
        let mut words = vec![hidden, word("next", 60.0, 30.0)];
        assert_eq!(left_out(&words, vec![0], &[place]), (vec![], 1));
        assert_eq!(left_out(&words, vec![0], &[]), (vec![0], 0));
        words.push(word("86", 12.0, 20.0));
        assert_eq!(left_out(&words, vec![0], &[place]), (vec![0], 0));
    }

    #[test]
    fn a_drawing_under_an_annotation_is_not_shown() {
        let rect = Rect::new(20.0, 20.0, 100.0, 100.0);
        let covers = Covers {
            boxes: vec![Cover {
                rect,
                ink: [255; 3],
                before: usize::MAX,
                seen: true,
                painted: usize::MAX,
            }],
            hiding: vec![rect],
            ..Covers::default()
        };
        let slice = |x: f32| {
            let corners = [(x, 40.0), (x + 30.0, 40.0), (x, 70.0)];
            let dots = corners.map(|(x, y)| Dot { x, y, node: true });
            Shape {
                runs: vec![Run {
                    dots: dots.to_vec(),
                    closed: true,
                }],
                fill: Some([200, 90, 30]),
                ..Shape::default()
            }
        };
        assert!(!covers.shows(&slice(50.0)));
        assert!(covers.shows(&slice(130.0)));
        assert!(Covers::default().shows(&slice(50.0)));
    }

    #[test]
    fn a_word_cut_at_a_box_that_hides_nothing_is_joined_again() {
        let cell = |first| Cell {
            bounds: Rect::new(0.0, 100.0, 5.0, 8.0),
            first,
        };
        let mark = |word| Mark {
            text: 'x',
            sign: None,
            index: word,
            word,
        };
        let mut words = vec![
            word("fi", 10.0, 5.0),
            word("le", 15.0, 8.0),
            word("John", 30.0, 20.0),
            word("son", 50.0, 15.0),
        ];
        words[3].excluded = Some(Exclusion::Covered);
        let mut cells = (0..4).map(cell).collect();
        let mut marks: Vec<Mark> = (0..4).map(mark).collect();
        let mut pale = vec![1, 2];
        let digit = |word| {
            let reading = GlyphReading {
                byte: 0,
                index: 0,
                original: 0,
                value: '0',
                bbox: Rect::default(),
                font_blake3: String::new(),
            };
            (word, reading)
        };
        let mut digits: Vec<_> = (0..4).map(digit).collect();
        rejoin(
            &[1, 3],
            &mut words,
            &mut cells,
            &mut marks,
            &mut pale,
            &mut digits,
        );
        let texts: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
        assert_eq!(texts, ["file", "John", "son"]);
        assert_eq!(cells.len(), 3);
        assert_eq!(pale, [0, 1]);
        let owners: Vec<usize> = marks.iter().map(|mark| mark.word).collect();
        assert_eq!(owners, [0, 0, 1, 2]);
        let places: Vec<_> = digits.iter().map(|(word, d)| (*word, d.byte)).collect();
        assert_eq!(places, [(0, 0), (0, 2), (1, 0), (2, 0)]);
    }
}
