use super::{
    OcrLine, OcrResult, OcrWord,
    detect::{self, Limits, Quad},
    gather, spacing,
    strip::{self, HEIGHT, Mask, Strip, Turn},
    support::{self, Support},
    vision::Vision,
};
use anyhow::{Context, Result, bail, ensure};
use image::{DynamicImage, RgbImage, imageops, imageops::FilterType};
use ort::{environment::Environment, session::Session, value::Tensor};
use std::{
    collections::HashMap,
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
const PROBES: usize = 5;
const LEAD: f32 = 0.06;
const SHEET: usize = 4;
const BORNE_OUT: f32 = -2.0;
const CERTAIN: f32 = 0.97;
const WEAK: f32 = 0.4;
const TRIAL: usize = 12;
const WORTHWHILE: usize = 6;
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
    pub(crate) multilingual: bool,
}

struct Script {
    folder: &'static str,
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
    folder: &'static str,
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

struct Headings {
    wide: Turn,
    tall: Turn,
    // At most PROBES per axis, local to one raster. The index refers to the
    // sorted detector output, before invalid boxes or alternate views are removed.
    probes: HashMap<usize, (Turn, Reading)>,
}

struct Line {
    strip: Strip,
    reading: Reading,
    letters: Vec<String>,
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

    fn adopt(&mut self, support: &Support, text: &[String]) -> bool {
        let width = (self.strip.image.width() as usize).max(NARROWEST);
        let stride = width.next_multiple_of(32) as f32 / support.steps as f32;
        for word in self.letters.split_mut(|letter| letter == " ") {
            logical(word);
        }
        let step = |at: usize| (at as f32 * self.reading.stride / stride).round() as usize;
        let earlier: Vec<(Run, &String)> = self
            .reading
            .runs
            .iter()
            .map(|run| Run {
                start: step(run.start),
                end: step(run.end),
                ..*run
            })
            .zip(&self.letters)
            .collect();
        // Omitted words never reach the evidence check. Keep every earlier
        // word until a single supported replacement accounts for it.
        let words: Vec<_> = earlier
            .split(|(_, letter)| *letter == " ")
            .filter_map(|runs| Some((runs.first()?.0.start, runs.last()?.0.end, runs)))
            .collect();
        let mut merged: Vec<(Run, String)> = Vec::new();
        let mut cursor = 0;
        let restore = |merged: &mut Vec<(Run, String)>, from: usize, to: usize| {
            for &(_, end, runs) in &words[from..to] {
                merged.extend(runs.iter().map(|&(run, letter)| (run, letter.clone())));
                merged.push(blank(end));
            }
        };
        let mut at = 0;
        for word in text.split(|letter| letter == " ") {
            let places = &support.places[at..at + word.len()];
            at += word.len() + 1;
            let (Some(first), Some(last)) = (places.first(), places.last()) else {
                continue;
            };
            let evidence = support::evidence(places);
            if evidence <= BORNE_OUT
                || places.iter().zip(word).any(|(place, letter)| {
                    !letter.chars().all(char::is_alphabetic) && place.score < WEAK
                })
            {
                continue;
            }
            // A run rounded to zero width still occupies its starting step.
            let from =
                words.partition_point(|&(start, end, _)| start < first.start && end <= first.start);
            let to = words.partition_point(|&(start, _, _)| start < last.end);
            if from < cursor {
                continue;
            }
            match &words[from..to] {
                // A proposed addition needs evidence for every glyph.
                [] if places.iter().all(|p| p.score >= SURE) => {}
                [(start, end, old)]
                    if first.start <= *start && *end <= last.end && covers(old, places, word) => {}
                _ => continue,
            }
            restore(&mut merged, cursor, from);
            cursor = to;
            merged.extend(places.iter().zip(word).map(|(place, letter)| {
                let seen = if letter.chars().all(char::is_alphabetic) {
                    1.0
                } else {
                    place.score
                };
                let run = Run {
                    letter: 0,
                    start: place.start,
                    end: place.end,
                    score: trust(evidence).min(seen),
                    reread: true,
                };
                (run, letter.clone())
            }));
            merged.push(blank(last.end));
        }
        let accepted = !merged.is_empty();
        if accepted {
            restore(&mut merged, cursor, words.len());
            merged.pop();
            self.reading.stride = stride;
            self.reading.score = trust(support.evidence);
            (self.reading.runs, self.letters) = merged.into_iter().unzip();
        }
        for word in self.letters.split_mut(|letter| letter == " ") {
            logical(word);
        }
        accepted
    }
}

fn covers(old: &[(Run, &String)], places: &[support::Place], word: &[String]) -> bool {
    if old.iter().all(|(run, _)| run.score >= CERTAIN) {
        return false;
    }
    // A word's span can bridge missing glyphs. Require distinct aligned
    // places for credible letters and for digits, separators and signs.
    // An extra decimal, sign or digit without an earlier aligned match
    // needs the same support as an insertion into an empty gap.
    let mut unconfirmed = places
        .iter()
        .zip(word)
        .filter(|(place, letter)| place.score < SURE && !letter.chars().all(char::is_alphabetic))
        .count();
    let mut proposed = places.iter().zip(word);
    for &(run, letter) in old {
        let alphabetic = letter.chars().all(char::is_alphabetic);
        if alphabetic && run.score < WEAK {
            continue;
        }
        let middle = run.start + run.end;
        let Some((place, next)) = proposed.find(|(place, _)| 2 * place.end > middle) else {
            return false;
        };
        if 2 * place.start > middle {
            return false;
        }
        if !alphabetic && letter == next && place.score < SURE {
            unconfirmed -= 1;
        }
        let protected = if alphabetic { SURE } else { WEAK };
        if letter != next
            && (run.score >= protected
                || place.score <= run.score
                || (!alphabetic && place.score < SURE))
        {
            return false;
        }
    }
    unconfirmed == 0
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
    // A worker keeps its sessions between files. Let go of the temporary
    // tensors after unusually large page and strip batches.
    Session::builder(environment)?
        .with_execution_providers([ort::ep::CPU::default()
            .with_arena_allocator(false)
            .build()
            .error_on_failure()])
        .map_err(|e| anyhow::anyhow!(e.to_string()))?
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

fn normalized(image: &RgbImage, mean: [f32; 3], spread: [f32; 3], width: usize) -> Vec<f32> {
    // Pixels have 256 possible values per channel. Use the same f32
    // expression once for each value, leaving row padding exactly zero.
    let channels: [[f32; 256]; 3] =
        std::array::from_fn(|c| std::array::from_fn(|v| (v as f32 / 255.0 - mean[c]) / spread[c]));
    let plane = width * image.height() as usize;
    let mut values = vec![0.0; 3 * plane];
    for (x, y, pixel) in image.enumerate_pixels() {
        let at = y as usize * width + x as usize;
        for c in 0..3 {
            values[c * plane + at] = channels[c][usize::from(pixel[2 - c])];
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
        folder: &'static str,
        workers: usize,
    ) -> Result<Self> {
        let [path, dictionary] = crate::assets::recognizer(engines, folder)?;
        let settings: serde_yaml::Value =
            serde_yaml::from_str(&std::fs::read_to_string(dictionary)?)?;
        let mut letters = settings["PostProcess"]["character_dict"]
            .as_sequence()
            .context("Recognition model has no character dictionary")?
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .context("Invalid OCR dictionary entry")
            })
            .collect::<Result<Vec<_>>>()?;
        letters.push(" ".into());
        let mut reader = Self {
            path,
            folder,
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
        self.read(strips).map(|readings| Self::average(&readings))
    }

    fn average(readings: &[Reading]) -> f32 {
        readings.iter().map(|r| r.score).sum::<f32>() / readings.len().max(1) as f32
    }

    fn read(&mut self, strips: &[&Strip]) -> Result<Vec<Reading>> {
        self.read_with(strips, |_| None)
    }

    fn read_with(
        &mut self,
        strips: &[&Strip],
        known: impl Fn(usize) -> Option<Reading> + Sync,
    ) -> Result<Vec<Reading>> {
        let letters = self.letters.len();
        self.each(strips, |session, at, strip| {
            if let Some(reading) = known(at) {
                return Ok(reading);
            }
            listen(session, &strip.image, letters, decode)
        })
    }

    fn weigh(
        &mut self,
        strips: &[&Strip],
        texts: &[Vec<String>],
    ) -> Result<Vec<Vec<Option<Support>>>> {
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
        self.each(strips, |session, _, strip| {
            listen(session, &strip.image, letters, |values, classes, _| {
                let score = |step: usize, class: usize| values[step * classes + class];
                let steps = values.len() / classes;
                let weigh = |text: &Vec<_>| support::align(steps, score, text);
                asked.iter().map(weigh).collect()
            })
        })
    }

    fn each<T: Send>(
        &mut self,
        strips: &[&Strip],
        work: impl Fn(&mut Session, usize, &Strip) -> Result<T> + Sync,
    ) -> Result<Vec<T>> {
        if strips.is_empty() {
            return Ok(Vec::new());
        }
        crate::parse::usage::record(self.folder);
        // The CLI budgets one thread per worker on a fully occupied CPU.
        // A helper per batch would repeatedly migrate the same ONNX session
        // to a fresh stack and allocator. The work is independent per strip.
        if self.sessions.len() == 1 || strips.len() == 1 {
            let session = self.sessions.first_mut().context("No OCR session")?;
            return inline(|| {
                strips
                    .iter()
                    .enumerate()
                    .map(|(index, strip)| work(session, index, strip))
                    .collect()
            });
        }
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

/// Only a private recovery reading may request a closer search after
/// zero proposals. Keep that observation separate from rejected strips.
pub(crate) enum DetectionMode<'a> {
    Standard,
    Recovery(&'a mut Option<EmptyRetry>),
}

#[derive(serde::Serialize, schemars::JsonSchema)]
pub(crate) struct EmptyRetry {
    first_pixels: [u32; 2],
    closer_pixels: [u32; 2],
    /// None if the second call did not complete.
    proposals: Option<usize>,
}

fn detection_size(page: &RgbImage, scale: f32) -> [u32; 2] {
    let fit = |side: u32| ((side as f32 * scale / 32.0).round() as u32 * 32).max(32);
    [fit(page.width()), fit(page.height())]
}

impl Paddle {
    pub fn load(engines: &Path) -> Result<Self> {
        Self::staffed(engines, crate::inference::threads())
    }

    pub fn engines(&self) -> &Path {
        &self.engines
    }

    // Include lazy readers. A newly available script can change the next
    // survey even when no earlier page used it.
    pub(crate) fn optional_folders(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.quick
            .iter()
            .map(|reader| reader.folder)
            .chain(self.scripts.iter().map(|script| script.folder))
    }

    pub fn staffed(engines: &Path, cores: usize) -> Result<Self> {
        let detector = crate::assets::locate(engines, "det", "inference.onnx")?;
        let shape = settings(engines, "det").context("Cannot read OCR detector settings")?;
        let limit = |name: &str| {
            shape["PostProcess"][name]
                .as_f64()
                .map(|v| v as f32)
                .filter(|v| v.is_finite())
                .with_context(|| format!("Invalid OCR detector setting {name}"))
        };
        let limits = Limits {
            ink: limit("thresh")?,
            accept: limit("box_thresh")?,
            growth: limit("unclip_ratio")?,
        };
        ensure!(
            (0.0..=1.).contains(&limits.ink)
                && (0.0..=1.).contains(&limits.accept)
                && limits.growth > 0.,
            "Invalid OCR detector thresholds or expansion ratio"
        );
        let environment = crate::inference::environment(engines)?;
        let workers = cores.clamp(1, WORKERS);
        let optional = crate::assets::optional_readers(engines);
        let quick = optional
            .ready
            .contains_key("rec-quick")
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
                .filter(|folder| optional.ready.contains_key(folder))
                .map(|folder| Script {
                    folder,
                    reader: None,
                })
                .collect(),
            recent: None,
            workers,
            environment,
            vision: None,
            multilingual: false,
        })
    }

    pub fn consult(&mut self, vision: Vision) {
        self.vision = Some(vision);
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

    pub fn recognize_with_words(
        &mut self,
        image: &DynamicImage,
        checkpoint: impl FnMut() -> Result<()>,
    ) -> Result<(OcrResult, Vec<OcrWord>)> {
        self.observe(image, checkpoint)
            .map(|(result, observation)| (result, observation.words))
    }

    pub(crate) fn observe(
        &mut self,
        image: &DynamicImage,
        checkpoint: impl FnMut() -> Result<()>,
    ) -> Result<(OcrResult, super::Observation)> {
        self.observe_with(image, checkpoint, DetectionMode::Standard)
    }

    pub(crate) fn observe_with(
        &mut self,
        image: &DynamicImage,
        mut checkpoint: impl FnMut() -> Result<()>,
        mode: DetectionMode<'_>,
    ) -> Result<(OcrResult, super::Observation)> {
        checkpoint()?;
        // A worker can receive unrelated documents in any order. Reuse the
        // script choice only among batches from the current raster.
        self.recent = None;
        let page = image.to_rgb8();
        let mut quads = self.locate(&page, mode, &mut checkpoint)?;
        quads.sort_by(|a, b| {
            a[0][1]
                .total_cmp(&b[0][1])
                .then(a[0][0].total_cmp(&b[0][0]))
        });
        let headings = self.headings(&page, &quads)?;
        let mut lines = Vec::new();
        let mut words = Vec::new();
        let mut findings = Vec::new();
        let mut rejected = Vec::new();
        // A failed script survey describes its batch. A bilingual document
        // can change scripts farther down the sheet. Limit unsuccessful
        // surveys to two per raster, even on thousands of noisy fragments.
        let mut misses = 0u8;
        for (batch, group) in quads.chunks(BATCH).enumerate() {
            checkpoint()?;
            for Line {
                strip,
                reading,
                letters,
            } in self.read(&page, group, batch * BATCH, &headings, &mut misses)?
            {
                let text = written(&letters);
                if text.trim().is_empty() || reading.score < LEAST_SCORE {
                    // Save only the location. A rejected strip can be a mark
                    // or illustration. Its decoding is never source text.
                    let [left, top, w, h] = strip::envelope(&strip.quad);
                    let (x, y) = (left.max(0.), top.max(0.));
                    let right = (left + w).min(page.width() as f32);
                    let bottom = (top + h).min(page.height() as f32);
                    if right > x && bottom > y {
                        rejected.push([x, y, right - x, bottom - y]);
                    }
                    findings.push("Detected text region was not recognized".to_owned());
                    continue;
                }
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
        Ok((
            result,
            super::Observation {
                words,
                rejected: Some(rejected),
            },
        ))
    }

    fn headings(&mut self, page: &RgbImage, quads: &[Quad]) -> Result<Headings> {
        let shape = |quad: &Quad| strip::size(quad);
        let mut probes = HashMap::new();
        let mut vote = |tall: bool, turns: [Turn; 2]| -> Result<Turn> {
            let mut chosen: Vec<usize> = (0..quads.len())
                .filter(|&index| {
                    let (w, h) = shape(&quads[index]);
                    if tall { h >= 3.0 * w } else { w >= 3.0 * h }
                })
                .collect();
            if chosen.is_empty() {
                return Ok(turns[usize::from(tall)]);
            }
            let ideal = 12.0;
            chosen.sort_by(|a, b| {
                let off = |quad: &Quad| {
                    let (w, h) = shape(quad);
                    (w.max(h) / w.min(h).max(1.0) - ideal).abs()
                };
                off(&quads[*a]).total_cmp(&off(&quads[*b]))
            });
            chosen.truncate(PROBES);
            let strips = turns.map(|turn| {
                chosen
                    .iter()
                    .map(|&index| Strip::cut(page, quads[index], turn).orientation_probe())
                    .collect::<Vec<_>>()
            });
            let views = strips
                .each_ref()
                .map(|side| side.iter().map(|(strip, _)| strip).collect::<Vec<_>>());
            let reader = self.quick.as_mut().unwrap_or(&mut self.careful);
            let mut samples = [reader.read(&views[0])?, reader.read(&views[1])?];
            let mut best = samples.each_ref().map(|rows| Recognizer::average(rows));
            let peak = |scores: [f32; 2]| scores[0].max(scores[1]);
            if (tall || best[1] > best[0] + LEAD) && peak(best) < DOUBTED - LEAD {
                let all: Vec<usize> = (0..self.scripts.len()).collect();
                let found = self.survey(&all, &views)?;
                if let Some(sure) = found
                    .into_iter()
                    .map(|scores| [scores[0], scores[1]])
                    .filter(|scores| peak(*scores) >= SURE)
                    .max_by(|a, b| peak(*a).total_cmp(&peak(*b)))
                {
                    best = sure;
                }
            }
            let winner = match best {
                [left, right] if tall && left > right => 0,
                _ if tall => 1,
                [upright, over] if over > upright + LEAD => 1,
                _ => 0,
            };
            let turn = turns[winner];
            // A different script may decide the direction. The reusable
            // readings still belong to the quick reader, before refinement.
            if self.quick.is_some() {
                for (i, reading) in samples[winner].drain(..).enumerate() {
                    if strips[winner][i].1 {
                        probes.insert(chosen[i], (turn, reading));
                    }
                }
            }
            Ok(turn)
        };
        let wide = vote(false, [Turn::Upright, Turn::Over])?;
        let tall = vote(true, [Turn::Left, Turn::Right])?;
        Ok(Headings { wide, tall, probes })
    }

    fn read(
        &mut self,
        page: &RgbImage,
        quads: &[Quad],
        offset: usize,
        headings: &Headings,
        misses: &mut u8,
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
                let readings = quick.read_with(&all, |i| {
                    let (line, turn) = origin[i];
                    let (probe_turn, reading) = headings.probes.get(&(offset + line))?;
                    (*probe_turn == turn).then(|| reading.clone())
                })?;
                let paired: Vec<_> = readings.into_iter().zip(&strips).collect();
                shared(&paired, |(reading, strip)| {
                    finish(reading.clone(), strip, &quick.letters)
                })?
            }
            None => vec![(Reading::default(), Vec::new()); strips.len()],
        };
        let mut tried = Vec::new();
        while let Some(script) = self.foreign(&strips, &readings, &tried, misses)? {
            self.improve(&strips, &mut readings, DOUBTED.max(SURE), Some(script))?;
            tried.push(script);
        }
        self.improve(
            &strips,
            &mut readings,
            if tried.is_empty() { SURE } else { DOUBTED },
            None,
        )?;
        let mut lead: std::collections::HashMap<usize, (f32, Turn)> = Default::default();
        for (&(line, turn), (reading, _)) in origin.iter().zip(&readings) {
            let best = lead.entry(line).or_insert((f32::MIN, turn));
            if reading.score > best.0 {
                *best = (reading.score, turn);
            }
        }
        let mut lines: Vec<Line> = strips
            .into_iter()
            .zip(readings)
            .zip(origin)
            .filter(|(_, (line, turn))| lead[line].1 == *turn)
            .map(|((strip, (reading, letters)), _)| Line {
                strip,
                reading,
                letters,
            })
            .collect();
        if let Some(vision) = self.vision.take() {
            let read = self.reread(&vision, page, &mut lines);
            self.vision = Some(vision);
            read?;
        }
        Ok(lines)
    }

    fn reread(&mut self, vision: &Vision, page: &RgbImage, lines: &mut [Line]) -> Result<()> {
        let mut doubtful: Vec<usize> = (0..lines.len())
            .filter(|&at| lines[at].doubtful() && lines[at].strip.image.width() > 2 * HEIGHT)
            .collect();
        doubtful.sort_by(|&a, &b| {
            let score = |at: usize| lines[at].reading.score;
            score(b).total_cmp(&score(a))
        });
        let (mut asked, mut accepted) = (0, 0);
        for group in doubtful.chunks_mut(SHEET) {
            if asked >= TRIAL && accepted * WORTHWHILE < asked {
                break;
            }
            group.sort_unstable();
            asked += group.len();
            let quads: Vec<Quad> = group.iter().map(|&at| lines[at].strip.quad).collect();
            let reach: u32 = group.iter().map(|&at| lines[at].strip.image.width()).sum();
            let longest = 40 + 5 * (reach / HEIGHT) as usize / 2;
            let texts: Vec<Vec<String>> = vision
                .read(&strip::sheet(page, &quads), longest)?
                .iter()
                .map(|text| visual(text))
                .collect();
            let mut found = Vec::with_capacity(group.len());
            for &at in group.iter() {
                let reader = match lines[at].reading.script {
                    Some(script) => {
                        self.scripts[script].reader(&self.environment, &self.engines, 1)?
                    }
                    None => &mut self.careful,
                };
                found.extend(reader.weigh(&[&lines[at].strip], &texts)?);
            }
            for (row, column) in support::paired(&found, &texts) {
                let line = &mut lines[group[row]];
                let Some(support) = found[row][column].take_if(|s| s.evidence > BORNE_OUT) else {
                    continue;
                };
                // A matched line can have no admissible words. It should not
                // keep the vision reader working through an unproductive page.
                accepted += usize::from(line.adopt(&support, &texts[column]));
            }
        }
        Ok(())
    }

    fn improve(
        &mut self,
        strips: &[Strip],
        readings: &mut [(Reading, Vec<String>)],
        below: f32,
        script: Option<usize>,
    ) -> Result<()> {
        let doubtful: Vec<usize> = (0..strips.len())
            .filter(|&i| readings[i].0.score < below)
            .collect();
        let again: Vec<&Strip> = doubtful.iter().map(|&i| &strips[i]).collect();
        let reader = match script {
            Some(index) => {
                let workers = self.workers.min(again.len()).max(1);
                self.scripts[index].reader(&self.environment, &self.engines, workers)?
            }
            None => &mut self.careful,
        };
        for (at, mut reading) in doubtful.into_iter().zip(reader.read(&again)?) {
            reading.script = script;
            if reading.score >= readings[at].0.score {
                readings[at] = finish(reading, &strips[at], &reader.letters);
            }
        }
        Ok(())
    }

    fn survey(&mut self, among: &[usize], views: &[Vec<&Strip>]) -> Result<Vec<Vec<f32>>> {
        let (environment, engines) = (&self.environment, self.engines.as_path());
        let mut chosen: Vec<&mut Script> = self
            .scripts
            .iter_mut()
            .enumerate()
            .filter(|(index, _)| among.contains(index))
            .map(|(_, script)| script)
            .collect();
        let mut scores = Vec::with_capacity(chosen.len());
        for group in chosen.chunks_mut(self.workers) {
            if let [script] = group {
                scores.push(inline(|| {
                    let reader = script.reader(environment, engines, 1)?;
                    views.iter().map(|strips| reader.trust(strips)).collect()
                })?);
                continue;
            }
            let found = std::thread::scope(|scope| {
                let asked: Vec<_> = group
                    .iter_mut()
                    .map(|script| {
                        scope.spawn(move || -> Result<Vec<f32>> {
                            let reader = script.reader(environment, engines, 1)?;
                            views.iter().map(|strips| reader.trust(strips)).collect()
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
            // A successful parallel survey returns a score for each
            // script. Those recognizers run outside the page thread.
            if views.iter().any(|batch| !batch.is_empty()) {
                for script in group {
                    crate::parse::usage::record(script.folder);
                }
            }
            scores.extend(found);
        }
        Ok(scores)
    }

    fn foreign(
        &mut self,
        strips: &[Strip],
        readings: &[(Reading, Vec<String>)],
        tried: &[usize],
        misses: &mut u8,
    ) -> Result<Option<usize>> {
        if tried.len() == self.scripts.len() {
            return Ok(None);
        }
        let width = |i: &usize| strips[*i].image.width();
        let mut doubted: Vec<usize> = (0..strips.len())
            .filter(|&i| readings[i].0.score < DOUBTED && strips[i].image.width() > 2 * HEIGHT)
            .collect();
        let share: u32 = doubted.iter().map(width).sum();
        let total: u32 = (0..strips.len()).map(|i| width(&i)).sum();
        if share * 4 < total || doubted.is_empty() {
            return Ok(None);
        }
        doubted.sort_by_key(|i| (width(i).abs_diff(12 * HEIGHT), *i));
        doubted.truncate(PROBES);
        let probes: Vec<Strip> = doubted.iter().map(|&i| strips[i].glimpse()).collect();
        let probes: Vec<&Strip> = probes.iter().collect();
        if let Some(recent) = self.recent.filter(|recent| !tried.contains(recent)) {
            let reader = self.scripts[recent].reader(&self.environment, &self.engines, 1)?;
            if reader.trust(&probes)? >= SURE {
                return Ok(Some(recent));
            }
        }
        // A confirmed script remains worth checking even when no
        // other script won the previous surveys.
        if *misses >= 2 {
            return Ok(None);
        }
        let base = self.careful.trust(&probes)?;
        let left: Vec<usize> = (0..self.scripts.len())
            .filter(|index| !tried.contains(index))
            .collect();
        let least = if tried.is_empty() {
            LEAST_SCORE + 2.0 * LEAD
        } else {
            DOUBTED - LEAD
        };
        let mut best = ((base + LEAD).max(least), None);
        let scores = self.survey(&left, &[probes])?;
        for (index, score) in left.into_iter().zip(scores) {
            if score[0] > best.0 {
                best = (score[0], Some(index));
            }
        }
        self.recent = best.1.or(self.recent);
        *misses += u8::from(best.1.is_none());
        Ok(best.1)
    }

    fn locate(
        &mut self,
        page: &RgbImage,
        mode: DetectionMode<'_>,
        checkpoint: &mut impl FnMut() -> Result<()>,
    ) -> Result<Vec<Quad>> {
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
        let closer = (scale * 2.0).min(LONG_VIEW / longest).min(1.0);
        if heights.is_empty() {
            if let DetectionMode::Recovery(log) = mode
                && closer > 1.2 * scale
                && log.is_none()
            {
                checkpoint()?;
                let record = log.insert(EmptyRetry {
                    first_pixels: detection_size(page, scale),
                    closer_pixels: detection_size(page, closer),
                    proposals: None,
                });
                let found = self.search(page, closer)?;
                record.proposals = Some(found.len());
                return Ok(found);
            }
            return Ok(quads);
        }
        let middle = heights.len() / 2;
        let typical = *heights.select_nth_unstable_by(middle, f32::total_cmp).1;
        if typical >= LEAST_LINE || closer <= 1.2 * scale {
            return Ok(quads);
        }
        self.search(page, closer)
    }

    fn search(&mut self, page: &RgbImage, scale: f32) -> Result<Vec<Quad>> {
        let [width, height] = detection_size(page, scale);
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
        crate::parse::usage::record("det");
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

// Match the error boundary of the threaded path when a job runs locally.
fn inline<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
        .map_err(|_| anyhow::anyhow!("OCR worker panicked"))?
}

fn shared<A: Sync, B: Send>(items: &[A], work: impl Fn(&A) -> B + Sync) -> Result<Vec<B>> {
    let workers = crate::inference::share();
    if workers == 1 || items.len() <= 1 {
        return inline(|| Ok(items.iter().map(work).collect()));
    }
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

// Decimal and grouping signs fall inside the Arabic Unicode block.
// A numeric strip is already in visual digit order. In particular,
// preserving a comma between digits does not decide its numeric value.
fn numeric_groups(word: &[String]) -> bool {
    let mut separated = false;
    let mut digits = false;
    for c in word.iter().flat_map(|piece| piece.chars()) {
        match c {
            '0'..='9' | '\u{0660}'..='\u{0669}' | '\u{06f0}'..='\u{06f9}' => digits = true,
            '\u{060c}' | '\u{066b}' | '\u{066c}' if digits => {
                separated = true;
                digits = false;
            }
            _ => return false,
        }
    }
    separated && digits
}

fn logical(word: &mut [String]) {
    if !word.iter().any(|l| leftward(l)) || numeric_groups(word) {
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

    #[test]
    fn channel_conversion_matches_every_byte_and_preserves_zero_padding() {
        let img = RgbImage::from_fn(256, 2, |x, y| {
            image::Rgb([x as u8, (255 - x) as u8, (x ^ y) as u8])
        });
        for (mean, spread) in [
            ([0.5; 3], [0.5; 3]),
            ([0.485, 0.456, 0.406], [0.229, 0.224, 0.225]),
        ] {
            let got = normalized(&img, mean, spread, 288);
            let mut expected = vec![0.0; 3 * 288 * 2];
            for (x, y, pixel) in img.enumerate_pixels() {
                for c in 0..3 {
                    expected[c * 576 + y as usize * 288 + x as usize] =
                        (f32::from(pixel[2 - c]) / 255.0 - mean[c]) / spread[c];
                }
            }
            assert!(
                got.iter()
                    .zip(&expected)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
            assert_eq!(got.len(), expected.len());
        }
    }

    #[test]
    fn local_jobs_keep_the_worker_error_boundary() {
        assert_eq!(shared(&[42], |x| *x + 1).unwrap(), [43]);
        assert!(shared::<u8, u8>(&[], |x| *x).unwrap().is_empty());
        assert!(shared(&[42], |_| -> i32 { panic!("bad strip") }).is_err());
        assert_eq!(
            inline::<u8>(|| anyhow::bail!("read failed"))
                .unwrap_err()
                .to_string(),
            "read failed"
        );
    }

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
