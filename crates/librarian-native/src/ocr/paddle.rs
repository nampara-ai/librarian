use super::{
    OcrLine, OcrResult, OcrWord,
    detect::{self, Limits, Quad},
    gather, spacing,
    strip::{self, HEIGHT, Mask, Strip, Turn},
};
use anyhow::{Context, Result, bail, ensure};
use image::{DynamicImage, RgbImage, imageops, imageops::FilterType};
use ort::{environment::Environment, session::Session, value::Tensor};
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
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
    path: PathBuf,
    sessions: Vec<Session>,
    letters: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Reading {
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
}

#[derive(Clone, Copy)]
struct Headings {
    wide: Turn,
    tall: Turn,
}

struct Line {
    strip: Strip,
    reading: Reading,
    letters: Vec<String>,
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
            sessions: Vec::new(),
            letters,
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

    fn read(&mut self, strips: &[&Strip]) -> Result<Vec<Reading>> {
        let mut order: Vec<usize> = (0..strips.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(strips[i].image.width()));
        let next = AtomicUsize::new(0);
        let results: Mutex<Vec<Reading>> = Mutex::new(vec![Reading::default(); strips.len()]);
        let letters = self.letters.len();
        std::thread::scope(|scope| -> Result<()> {
            let workers: Vec<_> = self
                .sessions
                .iter_mut()
                .take(strips.len())
                .map(|session| {
                    let (next, order, results) = (&next, &order, &results);
                    scope.spawn(move || -> Result<()> {
                        while let Some(&at) = order.get(next.fetch_add(1, Ordering::Relaxed)) {
                            let reading = decode(session, &strips[at].image, letters)?;
                            results
                                .lock()
                                .map_err(|_| anyhow::anyhow!("OCR worker failed"))?[at] = reading;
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
        results
            .into_inner()
            .map_err(|_| anyhow::anyhow!("OCR worker failed"))
    }
}

fn decode(session: &mut Session, image: &RgbImage, letters: usize) -> Result<Reading> {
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
                }),
            }
        }
        previous = class;
    }
    let score = runs.iter().map(|r| r.score).sum::<f32>() / runs.len().max(1) as f32;
    Ok(Reading {
        runs,
        stride: width as f32 / steps as f32,
        score,
    })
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
                .filter(|folder| crate::assets::missing(engines, &[folder]).is_empty())
                .map(|folder| Script {
                    folder,
                    reader: None,
                })
                .collect(),
            recent: None,
            workers,
            environment,
        })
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
        let mut barren = false;
        for group in quads.chunks(BATCH) {
            checkpoint()?;
            for Line {
                strip,
                reading,
                letters,
            } in self.read(&page, group, headings, &mut barren)?
            {
                let text = written(&letters);
                if text.trim().is_empty() || reading.score < LEAST_SCORE {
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
            chosen.truncate(PROBES);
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
                    .map(|scores| [scores[0], scores[1]])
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
        barren: &mut bool,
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
        while let Some(script) = self.foreign(&strips, &readings, &tried, barren)? {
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
        Ok(strips
            .into_iter()
            .zip(readings)
            .zip(origin)
            .filter(|(_, (line, turn))| lead[line].1 == *turn)
            .map(|((strip, (reading, letters)), _)| Line {
                strip,
                reading,
                letters,
            })
            .collect())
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
        for (at, reading) in doubtful.into_iter().zip(reader.read(&again)?) {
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
            scores.extend(found);
        }
        Ok(scores)
    }

    fn foreign(
        &mut self,
        strips: &[Strip],
        readings: &[(Reading, Vec<String>)],
        tried: &[usize],
        barren: &mut bool,
    ) -> Result<Option<usize>> {
        if *barren || tried.len() == self.scripts.len() {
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
        *barren = best.1.is_none();
        Ok(best.1)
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
