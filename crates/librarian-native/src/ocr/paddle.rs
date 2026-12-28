use super::{
    OcrLine, OcrResult, OcrWord,
    detect::{self, Limits, Quad},
    gather,
    matching::{self, Link, Printed},
    spacing,
    strip::{self, HEIGHT, Mask, Strip, Turn},
    support::{self, Support},
    vision::Vision,
};
use crate::parse::fluency::Fluency;
use anyhow::{Context, Result, bail, ensure};
use image::{DynamicImage, RgbImage, imageops, imageops::FilterType};
use ort::{environment::Environment, session::Session, value::Tensor};
use std::{
    collections::HashMap,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

const SHORT_VIEW: f32 = 960.0;
const LONG_VIEW: f32 = 2048.0;
const VIEW_SHARE: f32 = 0.44;
const LEAST_LINE: f32 = 9.0;
const SURE: f32 = 0.9;
const NARROWEST: usize = 64;
const WORKERS: usize = 6;
const BATCH: usize = 48;
const LEAST_SCORE: f32 = 0.5;
const DOUBTED: f32 = 0.85;
const SAMPLED: usize = 5;
const PROBES: usize = 8;
const LEAD: f32 = 0.06;
const LEAST_OWN: f32 = 0.5;
const LEAST_CHOSEN: f32 = 0.62;
const LEAST_TRUST: f32 = 0.6;
const LEAST_SENSE: f32 = 0.1;
const MOST_SENSE: f32 = 0.6;
const SENSE: f32 = 0.15;
const ENTITLED: f32 = 0.15;
const TELLING: usize = 100;
const BORNE_OUT: f32 = -2.0;
const CONTRADICTED: f32 = -4.0;
const CERTAIN: f32 = 0.97;
const WEAK: f32 = 0.4;
const AROUND: usize = 3;
const PAGE_EDGE: u32 = 2048;
const MOST_TOKENS: usize = 9000;
pub const SCRIPTS: [&str; 8] = [
    "rec-cyrillic",
    "rec-arabic",
    "rec-devanagari",
    "rec-korean",
    "rec-thai",
    "rec-tamil",
    "rec-telugu",
    "rec-greek",
];

const OWN: [std::ops::RangeInclusive<char>; 8] = [
    '\u{400}'..='\u{52f}',
    '\u{600}'..='\u{77f}',
    '\u{900}'..='\u{97f}',
    '\u{ac00}'..='\u{d7af}',
    '\u{e00}'..='\u{e7f}',
    '\u{b80}'..='\u{bff}',
    '\u{c00}'..='\u{c7f}',
    '\u{370}'..='\u{3ff}',
];

pub struct Paddle {
    environment: Environment,
    detector: Session,
    limits: Limits,
    quick: Option<Recognizer>,
    careful: Recognizer,
    engines: PathBuf,
    scripts: Vec<Script>,
    recent: Option<usize>,
    workers: usize,
    vision: Option<Vision>,
    missed: Vec<[f32; 4]>,
}

struct Script {
    folder: &'static str,
    place: usize,
    reader: Option<Recognizer>,
}

impl Script {
    fn reader(
        &mut self,
        environment: &Environment,
        engines: &Path,
        workers: usize,
    ) -> Result<&mut Recognizer> {
        if self.reader.is_none() {
            let reader = Recognizer::open(environment, engines, self.folder, workers)?;
            self.reader = Some(reader);
        }
        let reader = self
            .reader
            .as_mut()
            .context("Script recognizer did not open")?;
        reader.staff(environment, workers)?;
        Ok(reader)
    }
}

struct Recognizer {
    path: PathBuf,
    sessions: Vec<Session>,
    letters: Vec<String>,
    classes: OnceLock<HashMap<String, usize>>,
}

#[derive(Clone, Debug, Default)]
pub struct Reading {
    pub script: Option<usize>,
    pub runs: Vec<Run>,
    pub stride: f32,
    pub score: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Run {
    pub letter: usize,
    pub start: usize,
    pub end: usize,
    pub score: f32,
    pub reread: bool,
}

struct Sample {
    score: f32,
    lines: Vec<String>,
}

impl Sample {
    fn fluent(&self) -> bool {
        let sense = sense(self.lines.iter().map(String::as_str));
        sense.is_some_and(|(sense, _)| sense >= 0.3)
    }

    fn worth(&self) -> Option<f32> {
        let sense = sense(self.lines.iter().map(String::as_str)).map(|(sense, _)| sense);
        let worth = self.score + SENSE * sense.unwrap_or(0.0).clamp(-1.0, MOST_SENSE);
        sense
            .is_none_or(|sense| sense >= LEAST_SENSE)
            .then_some(worth)
    }
}

#[derive(Clone, Copy)]
struct Headings {
    wide: Turn,
    tall: Turn,
}

type Read = (Reading, Vec<String>);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Hope {
    #[default]
    Open,
    Settled,
    Lost,
}

enum Course {
    Plain,
    Script(usize),
    Lost,
}

struct Line {
    strip: Strip,
    reading: Reading,
    letters: Vec<String>,
    lost: bool,
}

impl Line {
    fn legible(&self) -> bool {
        let settled = self.reading.runs.iter().any(|run| run.reread);
        let least = if self.lost && !settled {
            SURE
        } else {
            LEAST_SCORE
        };
        self.reading.score >= least
    }
}

fn trust(evidence: f32) -> f32 {
    (evidence / 4.0).exp()
}

impl Line {
    fn doubtful(&self) -> bool {
        let mut at = 0;
        let mut words = self.letters.split(|letter| letter == " ").map(|word| {
            let runs = &self.reading.runs[at..at + word.len()];
            at += word.len() + 1;
            runs
        });
        self.reading.score < SURE
            || words.any(|word| word.len() >= 3 && word.iter().any(|run| run.score < WEAK))
    }

    fn adopt(&mut self, support: &Support, text: &[String]) {
        let width = (self.strip.image.width() as usize).max(NARROWEST);
        let stride = width.next_multiple_of(32) as f32 / support.steps as f32;
        for word in self.letters.split_mut(|letter| letter == " ") {
            logical(word);
        }
        let step = |at: usize| (at as f32 * self.reading.stride / stride).round() as usize;
        let earlier: Vec<(Run, String)> = self
            .reading
            .runs
            .iter()
            .map(|run| Run {
                start: step(run.start),
                end: step(run.end),
                ..*run
            })
            .zip(std::mem::take(&mut self.letters))
            .collect();
        let folded = |letter: &String| letter.chars().next().map_or(' ', matching::fold);
        let ours: Vec<char> = earlier.iter().map(|(_, letter)| folded(letter)).collect();
        let read: Vec<char> = text.iter().map(folded).collect();
        let links = matching::paired(&ours, &read);
        let least = |within: Range<usize>| {
            let printed = within.filter(|&i| ours[i] != ' ');
            let scores = printed.map(|i| earlier[i].0.score);
            scores.reduce(f32::min).unwrap_or(0.0)
        };
        let mut merged: Vec<(Run, String)> = Vec::new();
        let ends = |letters: &[char], at: usize| letters.get(at).is_none_or(|next| *next == ' ');
        let keep = |merged: &mut Vec<(Run, String)>, within: Range<usize>, apart: bool| {
            merged.extend_from_slice(&earlier[within]);
            if apart {
                merged.push(blank(merged.last().map_or(0, |(run, _)| run.end)));
            }
        };
        let mut unread = spans(&ours)
            .filter(|word| links[word.clone()].iter().all(|l| l.1 == Link::Absent))
            .filter(|word| least(word.clone()) >= DOUBTED)
            .peekable();
        for word in spans(&read) {
            while let Some(own) = unread.next_if(|own| links[own.start].0 <= word.start) {
                let apart = ends(&ours, own.end);
                keep(&mut merged, own, apart);
            }
            let places = &support.places[word.clone()];
            let evidence = support::evidence(places);
            let mut linked = (0..ours.len()).filter(|&i| {
                links[i].1 != Link::Absent && word.contains(&links[i].0) && ours[i] != ' '
            });
            let own = linked
                .next()
                .map(|first| first..linked.next_back().unwrap_or(first) + 1);
            let borne = evidence > BORNE_OUT;
            let contradicted = evidence <= CONTRADICTED;
            let apart = ends(&read, word.end);
            let ours_stands = own.as_ref().is_some_and(|own| {
                let same =
                    own.len() == word.len() && links[own.clone()].iter().all(|l| l.1 == Link::Same);
                let known = least(match matching::unspaced(ours[own.start]) {
                    true => own.start.saturating_sub(AROUND)..(own.end + AROUND).min(ours.len()),
                    false => own.clone(),
                });
                contradicted
                    || same && known >= DOUBTED
                    || known >= if borne { CERTAIN } else { DOUBTED }
            });
            if let Some(own) = own.clone().filter(|_| ours_stands) {
                keep(&mut merged, own, apart);
                continue;
            }
            if own.is_none() && (contradicted || !borne && self.reading.score >= DOUBTED) {
                continue;
            }
            merged.extend(places.iter().zip(&text[word]).map(|(place, letter)| {
                let figure = letter.chars().any(char::is_numeric);
                let seen = if figure { place.score } else { 1.0 };
                let run = Run {
                    letter: 0,
                    start: place.start,
                    end: place.end,
                    score: trust(evidence).min(seen),
                    reread: true,
                };
                (run, letter.clone())
            }));
            if apart {
                merged.push(blank(merged.last().map_or(0, |(run, _)| run.end)));
            }
        }
        for own in unread {
            let apart = ends(&ours, own.end);
            keep(&mut merged, own, apart);
        }
        merged.pop_if(|(_, letter)| letter == " ");
        self.reading.stride = stride;
        self.reading.score = trust(support.evidence).max(LEAST_SCORE);
        (self.reading.runs, self.letters) = merged.into_iter().unzip();
        for word in self.letters.split_mut(|letter| letter == " ") {
            logical(word);
        }
    }
}

fn sense<'a>(lines: impl Iterator<Item = &'a str>) -> Option<(f32, usize)> {
    let mut fluency = Fluency::default();
    lines
        .flat_map(str::split_whitespace)
        .for_each(|word| fluency.add(word));
    Some((fluency.margin()?, fluency.pairs()))
}

fn own<'a>(script: usize, texts: impl Iterator<Item = &'a str>) -> f32 {
    let (mut own, mut all) = (0u32, 0u32);
    for c in texts.flat_map(str::chars) {
        let ours = OWN[script].contains(&c);
        own += u32::from(ours);
        all += u32::from(ours || c.is_alphabetic());
    }
    own as f32 / all.max(1) as f32
}

fn spans(letters: &[char]) -> impl Iterator<Item = Range<usize>> {
    let runs = letters.chunk_by(|a, b| *a != ' ' && *b != ' ' && !matching::parts(*a, *b));
    runs.scan(0, |at, run| {
        let from = *at;
        *at += run.len();
        Some((run[0] != ' ').then_some(from..from + run.len()))
    })
    .flatten()
}

fn blank(at: usize) -> (Run, String) {
    let run = Run {
        letter: 0,
        start: at,
        end: at,
        score: 1.0,
        reread: false,
    };
    (run, " ".to_owned())
}

fn session(environment: &Environment, path: &Path, threads: usize) -> Result<Session> {
    Session::builder(environment)?
        .with_intra_threads(threads)
        .map_err(|e| anyhow::anyhow!(e.to_string()))?
        .with_memory_pattern(false)
        .map_err(|e| anyhow::anyhow!(e.to_string()))?
        .commit_from_file(path)
        .map_err(|e| anyhow::anyhow!(e.to_string()))
        .with_context(|| format!("Cannot open {}", path.display()))
}

fn settings(engines: &Path, folder: &str) -> Result<serde_yaml::Value> {
    let path = crate::assets::locate(engines, folder, "inference.yml")?;
    Ok(serde_yaml::from_str(&std::fs::read_to_string(path)?)?)
}

fn dictionary(settings: &serde_yaml::Value) -> Result<Vec<String>> {
    settings["PostProcess"]["character_dict"]
        .as_sequence()
        .context("Recognition model has no character dictionary")?
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .context("Invalid OCR dictionary entry")
        })
        .collect()
}

fn normalized(image: &RgbImage, mean: [f32; 3], spread: [f32; 3], width: usize) -> Vec<f32> {
    let plane = width * image.height() as usize;
    let mut values = vec![0.0; 3 * plane];
    for (x, y, pixel) in image.enumerate_pixels() {
        let at = y as usize * width + x as usize;
        for c in 0..3 {
            values[c * plane + at] = (f32::from(pixel[2 - c]) / 255.0 - mean[c]) / spread[c];
        }
    }
    values
}

fn peak(row: &[f32]) -> (usize, f32) {
    let mut best = (0, f32::MIN);
    for (block, chunk) in row.chunks(64).enumerate() {
        let top = chunk
            .iter()
            .fold(f32::MIN, |a, &b| if b > a { b } else { a });
        if top > best.1 {
            let at = chunk.iter().position(|&v| v == top).unwrap_or(0);
            best = (block * 64 + at, top);
            if top > 0.5 {
                break;
            }
        }
    }
    best
}

impl Recognizer {
    fn open(
        environment: &Environment,
        engines: &Path,
        folder: &str,
        workers: usize,
    ) -> Result<Self> {
        let path = crate::assets::locate(engines, folder, "inference.onnx")?;
        let settings = settings(engines, folder)?;
        let mut letters = dictionary(&settings)?;
        letters.push(" ".into());
        let mut reader = Self {
            path,
            sessions: Vec::new(),
            letters,
            classes: OnceLock::new(),
        };
        reader.staff(environment, workers)?;
        Ok(reader)
    }

    fn staff(&mut self, environment: &Environment, workers: usize) -> Result<()> {
        while self.sessions.len() < workers {
            self.sessions.push(session(environment, &self.path, 1)?);
        }
        Ok(())
    }

    fn trust(&mut self, strips: &[&Strip]) -> Result<f32> {
        let total: f32 = self.read(strips)?.iter().map(|r| r.score).sum();
        Ok(total / strips.len().max(1) as f32)
    }

    fn sample(&mut self, strips: &[&Strip]) -> Result<Sample> {
        let readings = self.read(strips)?;
        let score = readings.iter().map(|r| r.score).sum::<f32>() / strips.len().max(1) as f32;
        let read = readings.into_iter().zip(strips);
        let lines = read.map(|(reading, strip)| written(&finish(reading, strip, &self.letters).1));
        Ok(Sample {
            score,
            lines: lines.collect(),
        })
    }

    fn read(&mut self, strips: &[&Strip]) -> Result<Vec<Reading>> {
        let letters = self.letters.len();
        self.each(strips, |session, _, strip| {
            listen(session, &strip.image, letters, decode)
        })
    }

    fn weigh(&mut self, strips: &[&Strip], texts: &[Vec<String>]) -> Result<Vec<Option<Support>>> {
        let classes = self.classes.get_or_init(|| {
            let known = self.letters.iter().enumerate();
            known.map(|(at, letter)| (letter.clone(), at + 1)).collect()
        });
        let asked: Vec<Vec<Option<usize>>> = texts
            .iter()
            .map(|text| {
                let class = |letter: &String| {
                    let known = classes.get(letter.as_str());
                    known.or_else(|| classes.get(alike(letter))).copied()
                };
                text.iter().map(class).collect()
            })
            .collect();
        let letters = self.letters.len();
        self.each(strips, |session, at, strip| {
            listen(session, &strip.image, letters, |values, classes, _| {
                let score = |step: usize, class: usize| values[step * classes + class];
                support::align(values.len() / classes, score, &asked[at])
            })
        })
    }

    fn each<T: Send>(
        &mut self,
        strips: &[&Strip],
        work: impl Fn(&mut Session, usize, &Strip) -> Result<T> + Sync,
    ) -> Result<Vec<T>> {
        let mut order: Vec<usize> = (0..strips.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(strips[i].image.width()));
        let next = AtomicUsize::new(0);
        let results: Mutex<Vec<(usize, T)>> = Mutex::new(Vec::with_capacity(strips.len()));
        std::thread::scope(|scope| -> Result<()> {
            let workers: Vec<_> = self
                .sessions
                .iter_mut()
                .take(strips.len())
                .map(|session| {
                    let (next, order, results, work) = (&next, &order, &results, &work);
                    scope.spawn(move || -> Result<()> {
                        while let Some(&at) = order.get(next.fetch_add(1, Ordering::Relaxed)) {
                            let result = work(session, at, strips[at])?;
                            results
                                .lock()
                                .map_err(|_| anyhow::anyhow!("OCR worker failed"))?
                                .push((at, result));
                        }
                        Ok(())
                    })
                })
                .collect();
            for worker in workers {
                worker
                    .join()
                    .map_err(|_| anyhow::anyhow!("OCR worker panicked"))??;
            }
            Ok(())
        })?;
        let mut results = results
            .into_inner()
            .map_err(|_| anyhow::anyhow!("OCR worker failed"))?;
        results.sort_unstable_by_key(|(at, _)| *at);
        Ok(results.into_iter().map(|(_, result)| result).collect())
    }
}

fn listen<T>(
    session: &mut Session,
    image: &RgbImage,
    letters: usize,
    hear: impl FnOnce(&[f32], usize, f32) -> T,
) -> Result<T> {
    let height = image.height() as usize;
    let width = (image.width() as usize).max(NARROWEST).next_multiple_of(32);
    let input = Tensor::from_array((
        [1usize, 3, height, width],
        normalized(image, [0.5; 3], [0.5; 3], width),
    ))?;
    let output = session.run(ort::inputs![input])?;
    let (shape, values) = output[0].try_extract_tensor::<f32>()?;
    ensure!(
        shape.len() == 3 && shape[0] == 1,
        "Unsupported OCR recognition output shape"
    );
    let (steps, classes) = (shape[1] as usize, shape[2] as usize);
    ensure!(
        classes == letters + 1,
        "OCR model and dictionary do not match: {classes} classes, {letters} letters"
    );
    ensure!(
        steps > 0 && steps.checked_mul(classes) == Some(values.len()),
        "Invalid OCR recognition output length"
    );
    Ok(hear(values, classes, width as f32 / steps as f32))
}

fn decode(values: &[f32], classes: usize, stride: f32) -> Reading {
    let mut runs: Vec<Run> = Vec::new();
    let mut previous = 0;
    for (step, row) in values.chunks_exact(classes).enumerate() {
        let (class, score) = peak(row);
        if class != 0 {
            match runs.last_mut().filter(|_| class == previous) {
                Some(run) => run.end = step + 1,
                None => runs.push(Run {
                    letter: class - 1,
                    start: step,
                    end: step + 1,
                    score,
                    reread: false,
                }),
            }
        }
        previous = class;
    }
    let score = runs.iter().map(|r| r.score).sum::<f32>() / runs.len().max(1) as f32;
    Reading {
        script: None,
        runs,
        stride,
        score,
    }
}

impl Paddle {
    pub fn load(engines: &Path) -> Result<Self> {
        Self::staffed(engines, crate::inference::threads())
    }

    pub fn engines(&self) -> &Path {
        &self.engines
    }

    pub fn staffed(engines: &Path, cores: usize) -> Result<Self> {
        let detector = crate::assets::locate(engines, "det", "inference.onnx")?;
        let shape = settings(engines, "det").unwrap_or_default();
        let limit = |name: &str, otherwise: f32| {
            shape["PostProcess"][name]
                .as_f64()
                .map_or(otherwise, |v| v as f32)
        };
        let limits = Limits {
            ink: limit("thresh", 0.3),
            accept: limit("box_thresh", 0.6),
            growth: limit("unclip_ratio", 1.5),
        };
        let environment = crate::inference::environment(engines)?;
        let workers = cores.clamp(1, WORKERS);
        let quick = crate::assets::missing(engines, &["rec-quick"])
            .is_empty()
            .then(|| Recognizer::open(&environment, engines, "rec-quick", workers))
            .transpose()?;
        Ok(Self {
            detector: session(&environment, &detector, cores.min(4))?,
            careful: Recognizer::open(&environment, engines, "rec", workers)?,
            quick,
            limits,
            engines: engines.to_owned(),
            scripts: SCRIPTS
                .into_iter()
                .enumerate()
                .filter(|(_, folder)| crate::assets::missing(engines, &[folder]).is_empty())
                .map(|(place, folder)| Script {
                    folder,
                    place,
                    reader: None,
                })
                .collect(),
            recent: None,
            workers,
            environment,
            vision: None,
            missed: Vec::new(),
        })
    }

    pub fn letters(&self) -> Vec<String> {
        let scripts = self.scripts.iter().filter_map(|script| {
            let settings = settings(&self.engines, script.folder).ok()?;
            dictionary(&settings).ok()
        });
        let quick = self.quick.iter().flat_map(|quick| quick.letters.clone());
        let mut letters: Vec<String> = scripts.flatten().chain(quick).collect();
        letters.extend_from_slice(&self.careful.letters);
        letters
    }

    pub fn consult(&mut self, vision: Vision) {
        self.vision = Some(vision);
    }

    pub fn missed(&mut self) -> Vec<[f32; 4]> {
        std::mem::take(&mut self.missed)
    }

    pub fn vision(&self) -> Option<&Vision> {
        self.vision.as_ref()
    }

    pub fn recognize(
        &mut self,
        image: &DynamicImage,
        checkpoint: impl FnMut() -> Result<()>,
    ) -> Result<OcrResult> {
        self.recognize_with_words(image, checkpoint)
            .map(|(lines, _)| lines)
    }

    pub fn glance(&mut self, image: &DynamicImage) -> Result<Vec<OcrWord>> {
        let vision = self.vision.take();
        let read = self.recognize_with_words(image, || Ok(()));
        self.vision = vision;
        self.missed.clear();
        Ok(read?.1)
    }

    pub fn recognize_with_words(
        &mut self,
        image: &DynamicImage,
        mut checkpoint: impl FnMut() -> Result<()>,
    ) -> Result<(OcrResult, Vec<OcrWord>)> {
        checkpoint()?;
        let page = image.to_rgb8();
        let mut quads = self.locate(&page)?;
        quads.sort_by(|a, b| {
            a[0][1]
                .total_cmp(&b[0][1])
                .then(a[0][0].total_cmp(&b[0][0]))
        });
        let headings = self.headings(&page, &quads)?;
        let mut lines = Vec::new();
        let mut words = Vec::new();
        let mut findings = Vec::new();
        let mut hope = Hope::default();
        let mut groups = quads.chunks(BATCH);
        let mut held = Vec::new();
        loop {
            checkpoint()?;
            let found = match (groups.next(), self.vision.take()) {
                (Some(group), None) => self.read(&page, group, headings, &mut hope)?,
                (Some(group), Some(vision)) => {
                    let read = self.read(&page, group, headings, &mut hope);
                    self.vision = Some(vision);
                    held.append(&mut read?);
                    continue;
                }
                (None, Some(vision)) if !held.is_empty() => {
                    let mut found = std::mem::take(&mut held);
                    let read = self.reread(&vision, &page, &mut found);
                    self.vision = Some(vision);
                    read?;
                    found
                }
                (None, vision) => {
                    self.vision = vision;
                    break;
                }
            };
            for line in found {
                let text = written(&line.letters);
                if text.trim().is_empty() || !line.legible() {
                    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
                    if line.lost || letters >= 2 {
                        self.missed.push(strip::around(&line.strip.quad));
                    }
                    findings.push("Detected text region was not recognized".to_owned());
                    continue;
                }
                let Line {
                    strip,
                    reading,
                    letters,
                    ..
                } = line;
                if reading.score < 0.8 {
                    findings.push("Low OCR recognition score; needs review".to_owned());
                }
                words.extend(gather::words(
                    &strip,
                    &reading,
                    &letters,
                    lines.len() as u32,
                ));
                lines.push(OcrLine {
                    text,
                    score: reading.score,
                    polygon: strip.quad,
                });
            }
        }
        if lines.is_empty() {
            findings.push(
                "No text recognized; image may contain non-text content or require vision".into(),
            );
        }
        findings.sort();
        findings.dedup();
        let result = OcrResult {
            lines,
            findings,
            engine: "PP-OCRv6/onnxruntime-1.22.0/cpu".into(),
        };
        Ok((result, words))
    }

    fn headings(&mut self, page: &RgbImage, quads: &[Quad]) -> Result<Headings> {
        let shape = |quad: &Quad| strip::size(quad);
        let mut vote = |tall: bool, turns: [Turn; 2]| -> Result<[f32; 2]> {
            let mut chosen: Vec<&Quad> = quads
                .iter()
                .filter(|quad| {
                    let (w, h) = shape(quad);
                    if tall { h >= 3.0 * w } else { w >= 3.0 * h }
                })
                .collect();
            if chosen.is_empty() {
                return Ok([0.0; 2]);
            }
            let ideal = 12.0;
            chosen.sort_by(|a, b| {
                let off = |quad: &Quad| {
                    let (w, h) = shape(quad);
                    (w.max(h) / w.min(h).max(1.0) - ideal).abs()
                };
                off(a).total_cmp(&off(b))
            });
            chosen.truncate(SAMPLED);
            let strips = turns.map(|turn| -> Vec<Strip> {
                chosen
                    .iter()
                    .map(|quad| Strip::cut(page, **quad, turn).glimpse())
                    .collect()
            });
            let views = strips
                .each_ref()
                .map(|strips| strips.iter().collect::<Vec<&Strip>>());
            let reader = self.quick.as_mut().unwrap_or(&mut self.careful);
            let mut best = [reader.trust(&views[0])?, reader.trust(&views[1])?];
            let peak = |scores: [f32; 2]| scores[0].max(scores[1]);
            if (tall || best[1] > best[0] + LEAD) && peak(best) < DOUBTED - LEAD {
                let all: Vec<usize> = (0..self.scripts.len()).collect();
                let found = self.survey(&all, &views)?;
                if let Some(sure) = found
                    .into_iter()
                    .map(|(_, samples)| [samples[0].score, samples[1].score])
                    .filter(|scores| peak(*scores) >= SURE)
                    .max_by(|a, b| peak(*a).total_cmp(&peak(*b)))
                {
                    best = sure;
                }
            }
            Ok(best)
        };
        let wide = match vote(false, [Turn::Upright, Turn::Over])? {
            [upright, over] if over > upright + LEAD => Turn::Over,
            _ => Turn::Upright,
        };
        let tall = match vote(true, [Turn::Left, Turn::Right])? {
            [left, right] if left > right => Turn::Left,
            _ => Turn::Right,
        };
        Ok(Headings { wide, tall })
    }

    fn read(
        &mut self,
        page: &RgbImage,
        quads: &[Quad],
        headings: Headings,
        hope: &mut Hope,
    ) -> Result<Vec<Line>> {
        let mut views = Vec::new();
        for (line, quad) in quads.iter().enumerate() {
            let (width, height) = strip::size(quad);
            if width < 2.0 || height < 2.0 {
                continue;
            }
            if height < 3.0 * width {
                views.push((line, headings.wide));
            }
            if height >= 1.5 * width {
                views.push((line, headings.tall));
            }
        }
        let cut = shared(&views, |&(line, turn)| {
            Strip::cut(page, quads[line], turn).pieces()
        })?;
        let mut strips = Vec::new();
        let mut origin = Vec::new();
        for (view, pieces) in views.into_iter().zip(cut) {
            origin.extend(std::iter::repeat_n(view, pieces.len()));
            strips.extend(pieces);
        }
        let all: Vec<&Strip> = strips.iter().collect();
        let mut readings = match self.quick.as_mut() {
            Some(quick) => {
                let readings = quick.read(&all)?;
                let paired: Vec<_> = readings.into_iter().zip(&strips).collect();
                shared(&paired, |(reading, strip)| {
                    finish(reading.clone(), strip, &quick.letters)
                })?
            }
            None => vec![(Reading::default(), Vec::new()); strips.len()],
        };
        let mut tried = Vec::new();
        let mut lost = loop {
            match self.foreign(&strips, &readings, &tried, hope)? {
                Course::Plain => break false,
                Course::Lost => break true,
                Course::Script(script) => {
                    self.improve(&strips, &mut readings, SURE, Some(script))?;
                    tried.push(script);
                }
            }
        };
        let below = if tried.is_empty() { SURE } else { DOUBTED };
        if !lost {
            self.improve(&strips, &mut readings, below, None)?;
            lost = senseless(&strips, &readings);
        }
        let mut lead: std::collections::HashMap<usize, (f32, Turn)> = Default::default();
        for (&(line, turn), (reading, _)) in origin.iter().zip(&readings) {
            let best = lead.entry(line).or_insert((f32::MIN, turn));
            if reading.score > best.0 {
                *best = (reading.score, turn);
            }
        }
        let lines = strips
            .into_iter()
            .zip(readings)
            .zip(origin)
            .filter(|(_, (line, turn))| lead[line].1 == *turn)
            .map(|((strip, (reading, letters)), _)| Line {
                strip,
                reading,
                letters,
                lost,
            })
            .collect();
        Ok(lines)
    }

    fn reread(&mut self, vision: &Vision, page: &RgbImage, lines: &mut [Line]) -> Result<()> {
        let reach = |line: &Line| line.strip.image.width() as f32 / HEIGHT as f32;
        let all: f32 = lines.iter().map(reach).sum();
        if !lines.iter().any(Line::doubtful) {
            return Ok(());
        }
        let longest = MOST_TOKENS.min(1000 + 4 * all as usize);
        let edge = page.width().max(page.height());
        let view = |side: u32| (side * PAGE_EDGE).div_ceil(edge);
        let reading = if edge > PAGE_EDGE {
            let (width, height) = (view(page.width()), view(page.height()));
            let small = imageops::resize(page, width, height, FilterType::CatmullRom);
            vision.transcribe(&small, longest)?
        } else {
            vision.transcribe(page, longest)?
        };
        let Some(reading) = reading else {
            return Ok(());
        };
        let (across, down) = (page.width() as f32 / 1000.0, page.height() as f32 / 1000.0);
        let printed: Vec<Printed> = lines
            .iter()
            .map(|line| {
                let quad = &line.strip.quad;
                let [x, y, w, h] = strip::place(quad, 1, [0, 0, 1, HEIGHT]);
                let text = written(&line.letters);
                let score = line.reading.score;
                Printed {
                    place: [x / across, y / down, (x + w) / across, (y + h) / down],
                    letters: text.chars().map(|c| (c, score >= SURE)).collect(),
                    foreign: line.reading.script.is_some(),
                }
            })
            .collect();
        let texts = matching::matched(&printed, reading.blocks());
        let mut work: Vec<(Option<usize>, usize, Vec<String>)> = Vec::new();
        for (at, text) in texts.into_iter().enumerate() {
            let Some(text) = text.filter(|text| *text != written(&lines[at].letters)) else {
                continue;
            };
            work.push((lines[at].reading.script, at, visual(&text)));
        }
        work.sort_by_key(|(script, at, _)| (*script, *at));
        for group in work.chunk_by(|a, b| a.0 == b.0) {
            let reader = match group[0].0 {
                Some(script) => {
                    let workers = self.workers.min(group.len());
                    self.scripts[script].reader(&self.environment, &self.engines, workers)?
                }
                None => &mut self.careful,
            };
            let strips: Vec<&Strip> = group.iter().map(|&(_, at, _)| &lines[at].strip).collect();
            let texts: Vec<Vec<String>> = group.iter().map(|(_, _, text)| text.clone()).collect();
            let found = reader.weigh(&strips, &texts)?;
            for ((_, at, text), support) in group.iter().zip(found) {
                if let Some(support) = support {
                    lines[*at].adopt(&support, text);
                }
            }
        }
        Ok(())
    }

    fn native(&self, (reading, letters): &Read) -> bool {
        reading.script.is_some_and(|script| {
            let place = self.scripts[script].place;
            own(place, letters.iter().map(String::as_str)) >= LEAST_OWN
        })
    }

    fn worth(&self, read: &Read) -> f32 {
        read.0.score + f32::from(self.native(read)) * ENTITLED
    }

    fn improve(
        &mut self,
        strips: &[Strip],
        readings: &mut [Read],
        below: f32,
        script: Option<usize>,
    ) -> Result<()> {
        let lettered = |(_, text): &Read| text.concat().contains(char::is_alphabetic);
        let doubtful: Vec<usize> = (0..strips.len())
            .filter(|&i| {
                self.worth(&readings[i]) < below || script.is_some() && lettered(&readings[i])
            })
            .collect();
        let again: Vec<&Strip> = doubtful.iter().map(|&i| &strips[i]).collect();
        let reader = match script {
            Some(index) => {
                let workers = self.workers.min(again.len()).max(1);
                self.scripts[index].reader(&self.environment, &self.engines, workers)?
            }
            None => &mut self.careful,
        };
        let mut found = Vec::with_capacity(again.len());
        for (at, mut reading) in doubtful.into_iter().zip(reader.read(&again)?) {
            reading.script = script;
            found.push((at, finish(reading, &strips[at], &reader.letters)));
        }
        for (at, read) in found {
            if self.worth(&read) >= self.worth(&readings[at]) {
                readings[at] = read;
            }
        }
        Ok(())
    }

    fn survey(
        &mut self,
        among: &[usize],
        views: &[Vec<&Strip>],
    ) -> Result<Vec<(usize, Vec<Sample>)>> {
        let (environment, engines) = (&self.environment, self.engines.as_path());
        let mut chosen: Vec<(usize, &mut Script)> = self
            .scripts
            .iter_mut()
            .enumerate()
            .filter(|(index, _)| among.contains(index))
            .collect();
        let mut samples = Vec::with_capacity(chosen.len());
        for group in chosen.chunks_mut(self.workers) {
            let found = std::thread::scope(|scope| {
                let asked: Vec<_> = group
                    .iter_mut()
                    .map(|(index, script)| {
                        scope.spawn(move || -> Result<(usize, Vec<Sample>)> {
                            let reader = script.reader(environment, engines, 1)?;
                            let samples = views.iter().map(|strips| reader.sample(strips));
                            Ok((*index, samples.collect::<Result<_>>()?))
                        })
                    })
                    .collect();
                asked
                    .into_iter()
                    .map(|worker| match worker.join() {
                        Ok(found) => found,
                        Err(_) => bail!("A script recognizer stopped"),
                    })
                    .collect::<Result<Vec<_>>>()
            })?;
            samples.extend(found);
        }
        Ok(samples)
    }

    fn suited(&self, script: usize, sample: &Sample) -> Option<f32> {
        let lines = sample.lines.iter().map(String::as_str);
        let suited =
            sample.score >= LEAST_CHOSEN && own(self.scripts[script].place, lines) >= LEAST_OWN;
        sample.worth().filter(|_| suited)
    }

    fn foreign(
        &mut self,
        strips: &[Strip],
        readings: &[Read],
        tried: &[usize],
        hope: &mut Hope,
    ) -> Result<Course> {
        let settled: Vec<bool> = readings.iter().map(|read| self.native(read)).collect();
        if !strange(strips, readings, &settled) || *hope == Hope::Settled {
            return Ok(Course::Plain);
        }
        if *hope == Hope::Lost {
            return Ok(Course::Lost);
        }
        let lettered: Vec<usize> = (0..strips.len())
            .filter(|&i| !settled[i] && strips[i].image.width() > 2 * HEIGHT)
            .filter(|&i| {
                let (reading, text) = &readings[i];
                let letters = text.iter().flat_map(|l| l.chars());
                letters.filter(|c| c.is_alphabetic()).count() >= 2 || reading.score < LEAST_SCORE
            })
            .collect();
        let mut probed: Vec<usize> = lettered.clone();
        probed.retain(|&i| readings[i].0.score < SURE);
        if probed.is_empty() {
            probed = lettered;
        }
        if probed.is_empty() {
            return Ok(Course::Plain);
        }
        let step = probed.len().div_ceil(PROBES);
        let probes: Vec<Strip> = probed
            .into_iter()
            .step_by(step)
            .map(|i| strips[i].glimpse())
            .collect();
        let probes: Vec<&Strip> = probes.iter().collect();
        if let Some(recent) = self.recent.filter(|recent| !tried.contains(recent)) {
            let reader = self.scripts[recent].reader(&self.environment, &self.engines, 1)?;
            let sample = reader.sample(&probes)?;
            let clear = sample.score >= SURE || sample.score >= 0.7 && sample.fluent();
            if clear && self.suited(recent, &sample).is_some() {
                return Ok(Course::Script(recent));
            }
        }
        let base = self.careful.sample(&probes)?;
        let left: Vec<usize> = (0..self.scripts.len())
            .filter(|index| !tried.contains(index))
            .collect();
        let mut best = (base.worth().unwrap_or(base.score - SENSE), None);
        for (index, samples) in self.survey(&left, &[probes])? {
            if let Some(worth) = self.suited(index, &samples[0])
                && worth > best.0
            {
                best = (worth, Some(index));
            }
        }
        self.recent = best.1.or(self.recent);
        Ok(match best {
            (_, Some(script)) => Course::Script(script),
            (worth, None) if tried.is_empty() && worth < LEAST_CHOSEN => {
                *hope = Hope::Lost;
                Course::Lost
            }
            (_, None) => {
                if tried.is_empty() {
                    *hope = Hope::Settled;
                }
                Course::Plain
            }
        })
    }

    fn locate(&mut self, page: &RgbImage) -> Result<Vec<Quad>> {
        let longest = page.width().max(page.height()) as f32;
        let view = (VIEW_SHARE * longest).clamp(SHORT_VIEW, LONG_VIEW);
        let scale = (view / longest).min(1.0);
        let quads = self.search(page, scale)?;
        let mut heights: Vec<f32> = quads
            .iter()
            .map(|q| {
                let (w, h) = strip::size(q);
                w.min(h) * scale
            })
            .collect();
        if heights.is_empty() {
            return Ok(quads);
        }
        let middle = heights.len() / 2;
        let typical = *heights.select_nth_unstable_by(middle, f32::total_cmp).1;
        let closer = (scale * 2.0).min(LONG_VIEW / longest).min(1.0);
        if typical >= LEAST_LINE || closer <= 1.2 * scale {
            return Ok(quads);
        }
        self.search(page, closer)
    }

    fn search(&mut self, page: &RgbImage, scale: f32) -> Result<Vec<Quad>> {
        let fit = |side: u32| ((side as f32 * scale / 32.0).round() as u32 * 32).max(32);
        let (width, height) = (fit(page.width()), fit(page.height()));
        let view = imageops::resize(page, width, height, FilterType::Triangle);
        let input = Tensor::from_array((
            [1usize, 3, height as usize, width as usize],
            normalized(
                &view,
                [0.485, 0.456, 0.406],
                [0.229, 0.224, 0.225],
                width as usize,
            ),
        ))?;
        let output = self.detector.run(ort::inputs![input])?;
        let (shape, scores) = output[0].try_extract_tensor::<f32>()?;
        ensure!(shape.len() >= 2, "Unexpected OCR detection output rank");
        let (rows, columns) = (
            shape[shape.len() - 2] as usize,
            shape[shape.len() - 1] as usize,
        );
        ensure!(
            rows > 0 && columns > 0 && rows * columns == scores.len(),
            "Unsupported OCR detection output shape"
        );
        let (sx, sy) = (
            page.width() as f32 / columns as f32,
            page.height() as f32 / rows as f32,
        );
        Ok(detect::quads(scores, columns, rows, self.limits)
            .into_iter()
            .map(|quad| quad.map(|[x, y]| [(x + 0.5) * sx, (y + 0.5) * sy]))
            .collect())
    }
}

fn shared<A: Sync, B: Send>(items: &[A], work: impl Fn(&A) -> B + Sync) -> Result<Vec<B>> {
    let workers = crate::inference::share();
    let share = items.len().div_ceil(workers.min(WORKERS)).max(1);
    std::thread::scope(|scope| {
        let parts: Vec<_> = items
            .chunks(share)
            .map(|part| scope.spawn(|| part.iter().map(&work).collect::<Vec<B>>()))
            .collect();
        let mut done = Vec::with_capacity(items.len());
        for part in parts {
            done.extend(
                part.join()
                    .map_err(|_| anyhow::anyhow!("OCR worker panicked"))?,
            );
        }
        Ok(done)
    })
}

fn strange(strips: &[Strip], readings: &[Read], settled: &[bool]) -> bool {
    let rest = || {
        let all = strips.iter().zip(readings).zip(settled);
        all.filter(|(_, settled)| !**settled).map(|(read, _)| read)
    };
    let width = |least: f32, narrowest: u32| -> u32 {
        rest()
            .map(|(strip, (reading, _))| (strip.image.width(), reading.score))
            .filter(|(width, score)| *score < least && *width > narrowest)
            .map(|(width, _)| width)
            .sum()
    };
    let text = |least: f32| {
        let low = rest().filter(|(_, (reading, _))| reading.score < least);
        let lines: Vec<String> = low.map(|(_, (_, letters))| written(letters)).collect();
        sense(lines.iter().map(String::as_str))
    };
    let all: u32 = strips.iter().map(|strip| strip.image.width()).sum();
    let share = |width: u32| width as f32 / all.max(1) as f32;
    let doubted = share(width(DOUBTED, 2 * HEIGHT));
    let fluent = |(sense, pairs): (f32, usize)| sense >= 0.85 && pairs >= TELLING;
    if doubted >= 0.25 && !text(DOUBTED).is_some_and(fluent) {
        return true;
    }
    match text(f32::MAX) {
        Some((sense, _)) => {
            share(width(f32::MAX, 0)) >= 0.1 && (sense < 0.2 || sense < 0.65 && doubted >= 0.1)
        }
        None => share(width(SURE, 0)) >= 0.4,
    }
}

fn senseless(strips: &[Strip], readings: &[Read]) -> bool {
    let lettered = || {
        let read = strips.iter().zip(readings);
        read.filter(|(_, (_, text))| text.iter().any(|l| l.contains(char::is_alphabetic)))
    };
    let width = |strip: &Strip| strip.image.width() as f32;
    let all: f32 = lettered().map(|(strip, _)| width(strip)).sum();
    let trust: f32 = lettered()
        .map(|(strip, (r, _))| width(strip) * r.score)
        .sum();
    if trust >= LEAST_TRUST * all {
        return false;
    }
    let lines: Vec<String> = lettered().map(|(_, (_, text))| written(text)).collect();
    match sense(lines.iter().map(String::as_str)) {
        Some((sense, _)) => sense < 0.3,
        None => lines.len() >= 8,
    }
}

fn finish(mut reading: Reading, strip: &Strip, letters: &[String]) -> (Reading, Vec<String>) {
    spacing::restore(&mut reading, &Mask::of(&strip.image).blanks(), letters);
    let mut text: Vec<String> = reading
        .runs
        .iter()
        .map(|run| letters[run.letter].clone())
        .collect();
    for word in text.split_mut(|l| l == " ") {
        logical(word);
    }
    (reading, text)
}

fn alike(letter: &str) -> &str {
    match letter {
        "\u{2018}" | "\u{2019}" | "\u{201b}" | "`" | "´" => "'",
        "\u{201c}" | "\u{201d}" | "\u{201f}" | "«" | "»" => "\"",
        "\u{2010}" | "\u{2011}" | "\u{2012}" | "\u{2013}" | "\u{2014}" | "\u{2212}" => "-",
        "\u{a0}" | "\u{2009}" | "\u{202f}" => " ",
        "•" => "·",
        other => other,
    }
}

fn visual(text: &str) -> Vec<String> {
    let mut letters: Vec<String> = text.chars().map(String::from).collect();
    let mut tally = [0usize; 2];
    for letter in letters
        .iter()
        .filter(|l| l.chars().any(char::is_alphabetic))
    {
        tally[usize::from(leftward(letter))] += 1;
    }
    if tally[1] <= tally[0] {
        return letters;
    }
    for word in letters.split_mut(|letter| letter == " ") {
        logical(word);
    }
    let words: Vec<&[String]> = letters.split(|letter| letter == " ").rev().collect();
    words.join(&" ".to_owned())
}

fn leftward(letter: &str) -> bool {
    letter.chars().any(|c| {
        matches!(c, '\u{0590}'..='\u{08ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}')
            && !matches!(c, '\u{0660}'..='\u{0669}' | '\u{06f0}'..='\u{06f9}')
    })
}

fn written(letters: &[String]) -> String {
    let (left, right) = letters
        .iter()
        .filter(|l| l.chars().any(char::is_alphabetic))
        .partition::<Vec<_>, _>(|l| leftward(l));
    if left.len() <= right.len() {
        return letters.concat();
    }
    let words: Vec<String> = letters
        .split(|l| l == " ")
        .rev()
        .map(|word| word.concat())
        .collect();
    words.join(" ")
}

fn logical(word: &mut [String]) {
    if !word.iter().any(|l| leftward(l)) {
        return;
    }
    word.reverse();
    let onward = |l: &String| l.chars().all(char::is_alphanumeric) && !leftward(l);
    for run in word.chunk_by_mut(|a, b| onward(a) && onward(b)) {
        if run.iter().all(onward) {
            run.reverse();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocr::support::Place;

    const STEPS: usize = 40;

    fn letters(text: &str) -> Vec<String> {
        text.chars().map(String::from).collect()
    }

    fn line(text: &str, score: f32) -> Line {
        let runs = (0..text.len()).map(|at| Run {
            letter: 0,
            start: 2 * at,
            end: 2 * at + 1,
            score,
            reread: false,
        });
        Line {
            strip: Strip {
                image: RgbImage::new(320, HEIGHT),
                quad: [[0.0; 2]; 4],
                turn: Turn::Upright,
            },
            reading: Reading {
                script: None,
                runs: runs.collect(),
                stride: 320.0 / STEPS as f32,
                score,
            },
            letters: letters(text),
            lost: false,
        }
    }

    fn proposed(text: &str, invented: &str) -> Support {
        let weak = text.find(invented).unwrap();
        let places = (0..text.len()).map(|at| Place {
            start: 2 * at,
            end: 2 * at + 1,
            score: if (weak..weak + invented.len()).contains(&at) {
                0.001
            } else {
                0.9
            },
        });
        Support {
            evidence: -1.0,
            steps: STEPS,
            places: places.collect(),
        }
    }

    #[test]
    fn a_word_without_support_leaves_the_earlier_reading_in_its_place() {
        for (before, invented, after) in [
            ("thc ovt sat", "cat", "the ovt sat"),
            ("ovt thc sat", "cat", "ovt the sat"),
            ("thc sat ovt", "cat", "the sat ovt"),
        ] {
            let text = after.replace("ovt", invented);
            let mut line = line(before, 0.6);
            line.adopt(&proposed(&text, invented), &letters(&text));
            assert_eq!(line.letters.concat(), after);
            assert_eq!(line.letters.len(), line.reading.runs.len());
            for (at, run) in line.reading.runs.iter().enumerate() {
                let letter = &line.letters[at];
                if letter != " " {
                    assert_eq!((run.start, run.end), (2 * at, 2 * at + 1), "{after} {at}");
                    let word = after[..at].matches(' ').count();
                    let kept = after.split(' ').nth(word) == Some("ovt");
                    assert_eq!(run.reread, !kept);
                }
            }
        }
        let mut certain = line("the cat sat", 0.99);
        certain.adopt(&proposed("the dog sit", "dog"), &letters("the dog sit"));
        assert_eq!(certain.letters.concat(), "the cat sat");
    }
}
