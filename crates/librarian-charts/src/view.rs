//! A page seen so that values grow along y and categories follow along x.
//! For charts with horizontal bars this is the page mirrored on its diagonal.
use crate::{
    legend::{Entry, Sample},
    marks::Marks,
    num::Num,
    scale::{self, Token},
    scene::{Frame, Ink, Scene},
    text::Phrase,
};
use std::collections::BTreeMap;

pub struct View<'a> {
    pub scene: &'a Scene,
    pub flip: bool,
    pub marks: Marks,
    pub phrases: Vec<Phrase>,
    pub numbers: Vec<Number>,
    pub entries: &'a [Entry],
    /// Rectangles that lie behind other things: panels, cards, page colour.
    pub grounds: Vec<bool>,
    pub leads: Vec<crate::leaders::Lead>,
}

/// A printed number: a phrase, or a word of a phrase that is none itself.
#[derive(Debug, Clone)]
pub struct Number {
    pub phrase: usize,
    pub words: Vec<usize>,
    pub text: String,
    pub frame: Frame,
    pub at: f32,
    pub size: f32,
    pub ink: Option<Ink>,
    pub nums: Vec<Num>,
    /// Runs upwards or downwards, as in a narrow bar.
    pub turned: bool,
}

impl<'a> View<'a> {
    pub fn new(
        scene: &'a Scene,
        marks: &Marks,
        phrases: &[Phrase],
        entries: &'a [Entry],
        flip: bool,
    ) -> Self {
        let turn = |f: &Frame| if flip { f.flip() } else { *f };
        let mut numbers = Vec::new();
        let mut separate: Vec<_> = phrases
            .iter()
            .filter(|p| p.text.trim().ends_with(crate::num::qualifier))
            .collect();
        separate.sort_unstable_by(|a, b| a.end.0.total_cmp(&b.end.0));
        for (index, phrase) in phrases.iter().enumerate() {
            // "< 1%" is a bound. The word fallback below must never turn
            // it into an exact tick or label. Check for a qualifier set in
            // a separate face within one em before the first character.
            let (x, y) = phrase.start;
            let from = separate.partition_point(|q| q.end.0 < x - phrase.size);
            let mut nearby = separate[from..]
                .iter()
                .take_while(|q| q.end.0 <= x + phrase.size);
            if phrase.text.contains(crate::num::qualifier)
                || nearby.any(|q| {
                    q.angle == phrase.angle && (q.end.0 - x).hypot(q.end.1 - y) <= phrase.size
                })
            {
                continue;
            }
            let turned = !phrase.upright();
            if turned && (phrase.angle.rem_euclid(180.0) - 90.0).abs() > 1.0 {
                continue;
            }
            let at = |frame: &Frame, mid: f32| if flip { frame.cx() } else { mid };
            let nums = scale::number(&phrase.text);
            if !nums.is_empty() {
                numbers.push(Number {
                    phrase: index,
                    words: phrase.words.clone(),
                    text: phrase.text.clone(),
                    frame: turn(&phrase.frame),
                    at: at(&phrase.frame, phrase.mid),
                    size: phrase.size,
                    ink: phrase.ink,
                    nums,
                    turned,
                });
            } else if phrase.words.len() > 1 && !turned {
                for &w in &phrase.words {
                    let word = &scene.words[w];
                    let nums = scale::number(&word.text);
                    if !nums.is_empty() {
                        numbers.push(Number {
                            phrase: index,
                            words: vec![w],
                            text: word.text.clone(),
                            frame: turn(&word.frame),
                            at: at(&word.frame, phrase.mid),
                            size: word.size,
                            ink: word.ink,
                            nums,
                            turned,
                        });
                    }
                }
            }
        }
        let marks = if flip { marks.flip() } else { marks.clone() };
        let phrases: Vec<Phrase> = if flip {
            phrases.iter().map(Phrase::flip).collect()
        } else {
            phrases.to_vec()
        };
        let mut grounds = grounds(&marks, &phrases, scene);
        // The samples of a legend with the names inside look like a bar, with
        // a cell for the word "Key" in front.
        let mut keys: Vec<Frame> = Vec::new();
        for entry in entries.iter().filter(|e| e.inner) {
            let mark = entry.mark;
            match keys.iter_mut().find(|k| (k.y0 - mark.y0).abs() < 0.5) {
                Some(key) => *key = key.union(&mark),
                None => keys.push(mark),
            }
        }
        let samples = samples(entries);
        let mut legends: BTreeMap<usize, Frame> = BTreeMap::new();
        for entry in entries.iter().filter(|e| !e.inner) {
            let around = legends.entry(entry.block).or_insert(entry.frame);
            *around = around.union(&entry.frame);
        }
        for (bar, ground) in marks.bars.iter().zip(&mut grounds) {
            let f = turn(&bar.frame);
            // The box around a legend holds all its entries and little else.
            let boxed =
                |a: &Frame| f.contains(a) && (1.2..5.0).contains(&(f.area() / a.area().max(1.0)));
            *ground |= samples.contains(&f)
                || legends.values().any(boxed)
                || keys.iter().any(|k| {
                    (f.y0 - k.y0).abs() < 0.5
                        && (f.y1 - k.y1).abs() < 0.5
                        && k.grow(4.0).touches(&f)
                });
        }
        Self {
            scene,
            flip,
            marks,
            phrases,
            leads: if flip {
                Vec::new()
            } else {
                crate::leaders::find(scene, &numbers, entries)
            },
            numbers,
            entries,
            grounds,
        }
    }

    pub fn page(&self) -> Frame {
        let page = Frame::new(0.0, 0.0, self.scene.width, self.scene.height);
        if self.flip { page.flip() } else { page }
    }

    /// Turns a frame of the view into one of the page, or back.
    pub fn turn(&self, frame: &Frame) -> Frame {
        if self.flip { frame.flip() } else { *frame }
    }

    /// Numbers that may label an axis. Those written on a bar do not.
    pub fn tokens(&self) -> Vec<Token> {
        let painted: Vec<&Frame> = self
            .marks
            .bars
            .iter()
            .zip(&self.grounds)
            .filter(|(b, ground)| {
                !b.hollow && !crate::plot::pale(b.ink) && (!**ground || self.keyed(&b.frame))
            })
            .map(|(b, _)| &b.frame)
            .collect();
        self.numbers
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                let (x, y) = (n.frame.cx(), n.frame.cy());
                !n.turned && !painted.iter().any(|f| f.holds(x, y))
            })
            .map(|(i, n)| Token {
                phrase: i,
                frame: n.frame,
                at: n.at,
                size: n.size,
                nums: n.nums.clone(),
            })
            .collect()
    }

    /// Whether a bar is the sample of a legend with the name inside.
    fn keyed(&self, bar: &Frame) -> bool {
        let page = self.turn(bar);
        self.entries.iter().any(|e| e.inner && e.mark == page)
    }

    /// Axes whose values change along y.
    pub fn scales(&self) -> Vec<crate::scale::Scale> {
        let tokens = self.tokens();
        if self.flip {
            // A row of numbers on one baseline.
            scale::find(&tokens, &[|t| t.frame.x1])
        } else {
            scale::find(&tokens, &[|t| t.frame.x1, |t| t.frame.x0, |t| t.frame.cx()])
        }
    }
}

/// The boxes of legends whose samples are all alike but for their colour.
fn samples(entries: &[Entry]) -> Vec<Frame> {
    let square = |e: &Entry| {
        let (w, h) = (e.mark.w(), e.mark.h());
        !e.inner && e.sample == Sample::Box && w < 3.0 * h && h < 3.0 * w
    };
    let alike = |a: &Entry, b: &Entry| {
        (a.mark.w() - b.mark.w()).abs() < 0.3 && (a.mark.h() - b.mark.h()).abs() < 0.3
    };
    entries
        .iter()
        .filter(|e| {
            square(e)
                && entries
                    .iter()
                    .filter(|o| o.block == e.block)
                    .all(|o| square(o) && alike(o, e) && (o.mark == e.mark || o.inks != e.inks))
                && entries.iter().filter(|o| o.block == e.block).count() > 1
        })
        .map(|e| e.mark)
        .collect()
}

fn grounds(marks: &Marks, phrases: &[Phrase], scene: &Scene) -> Vec<bool> {
    let page = scene.width * scene.height;
    marks
        .bars
        .iter()
        .enumerate()
        .map(|(i, bar)| {
            let f = &bar.frame;
            if f.w().min(f.h()) < 12.0 || f.area() < 900.0 {
                return false;
            }
            if f.area() > 0.45 * page {
                return true;
            }
            let texts = phrases
                .iter()
                .filter(|p| f.holds(p.frame.cx(), p.frame.cy()))
                .count();
            // A bar holds its value and a name at most.
            if texts > 4 {
                return true;
            }
            let inner = f.grow(-0.4);
            let bars = marks
                .bars
                .iter()
                .enumerate()
                .filter(|(j, b)| {
                    *j != i && b.frame.area() < 0.5 * f.area() && inner.contains(&b.frame)
                })
                .count();
            let others = marks
                .traces
                .iter()
                .map(|t| &t.frame)
                .chain(marks.blobs.iter().map(|b| &b.frame))
                .filter(|o| o.w() > 0.3 * f.w() && f.grow(0.5).contains(o))
                .count();
            bars >= 3 || others >= 1 && texts + bars > 0 || others >= 2
        })
        .collect()
}
