use anyhow::{Context, Result, bail};
use image::{DynamicImage, RgbImage, imageops::FilterType};
use ort::{environment::Environment, session::Session, value::Tensor};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, path::Path};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrLine {
    pub text: String,
    pub score: f32,
    pub polygon: [[f32; 2]; 4],
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrResult {
    pub lines: Vec<OcrLine>,
    pub findings: Vec<String>,
    pub engine: String,
}

pub struct Paddle {
    _environment: Environment,
    det: Session,
    rec: Session,
    alphabet: Vec<String>,
    height: usize,
    width: usize,
}
impl Paddle {
    pub fn load(engines: &Path) -> Result<Self> {
        let runtime = crate::assets::locate(engines, "onnxruntime", crate::assets::runtime_name())?;
        let det_path = crate::assets::locate(engines, "det", "inference.onnx")?;
        let rec_path = crate::assets::locate(engines, "rec", "inference.onnx")?;
        let config_path = crate::assets::locate(engines, "rec", "inference.yml")?;
        let config: serde_yaml::Value =
            serde_yaml::from_str(&std::fs::read_to_string(config_path)?)?;
        let alphabet = config["PostProcess"]["character_dict"]
            .as_sequence()
            .context("Recognition model has no character dictionary")?
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .context("Invalid OCR dictionary entry")
            })
            .collect::<Result<Vec<_>>>()?;
        let shape = config["PreProcess"]["transform_ops"]
            .as_sequence()
            .context("Missing OCR preprocessing")?
            .iter()
            .find_map(|v| v["RecResizeImg"]["image_shape"].as_sequence())
            .context("Missing recognition image shape")?;
        let height = shape
            .get(1)
            .and_then(|n| n.as_u64())
            .context("Missing recognition height")? as usize;
        let width = shape
            .get(2)
            .and_then(|n| n.as_u64())
            .context("Missing recognition width")? as usize;
        if height > 256 || width > 3200 {
            bail!("Unsupported recognition tensor dimensions");
        }
        let environment = ort::init_from(runtime)?.with_telemetry(false).build()?;
        let threads = std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(2)
            .min(4);
        let det = Session::builder(&environment)?
            .with_intra_threads(threads)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?
            .commit_from_file(det_path)?;
        let rec = Session::builder(&environment)?
            .with_intra_threads(threads)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?
            .commit_from_file(rec_path)?;
        let mut alphabet = alphabet;
        alphabet.push(" ".into());
        Ok(Self {
            _environment: environment,
            det,
            rec,
            alphabet,
            height,
            width,
        })
    }

    pub fn recognize(
        &mut self,
        image: &DynamicImage,
        checkpoint: impl FnMut() -> Result<()>,
    ) -> Result<OcrResult> {
        self.recognize_with_words(image, checkpoint)
            .map(|(raw, _)| raw)
    }

    /// Return unmodified line evidence and its word projection in one inference pass.
    /// Word indices refer to `lines`, not to the detector's unfiltered regions.
    pub fn recognize_with_words(
        &mut self,
        image: &DynamicImage,
        mut checkpoint: impl FnMut() -> Result<()>,
    ) -> Result<(OcrResult, Vec<OcrWord>)> {
        let mut words = Vec::new();
        checkpoint()?;
        let rgb = image.to_rgb8();
        let scale = (960.0 / rgb.width().max(rgb.height()) as f32).min(1.0);
        let w = ((rgb.width() as f32 * scale / 32.0).round() as u32 * 32).max(32);
        let h = ((rgb.height() as f32 * scale / 32.0).round() as u32 * 32).max(32);
        let resized = image::imageops::resize(&rgb, w, h, FilterType::Triangle);
        let tensor = Tensor::from_array((
            [1usize, 3, h as usize, w as usize],
            normalize(
                &resized,
                [0.485, 0.456, 0.406],
                [0.229, 0.224, 0.225],
                w as usize,
            ),
        ))?;
        let output = self.det.run(ort::inputs![tensor])?;
        let (shape, scores) = output[0].try_extract_tensor::<f32>()?;
        if shape.len() < 2 {
            bail!("Unexpected OCR detection output rank");
        }
        let out_h = shape[shape.len() - 2] as usize;
        let out_w = shape[shape.len() - 1] as usize;
        if out_h == 0 || out_w == 0 || out_h * out_w > 4_000_000 || scores.len() != out_h * out_w {
            bail!("Unsupported OCR detection output shape");
        }
        let mut boxes = components(scores, out_w, out_h);
        boxes.sort_by(|a, b| {
            a[0][1]
                .total_cmp(&b[0][1])
                .then_with(|| a[0][0].total_cmp(&b[0][0]))
        });
        let mut lines = Vec::new();
        let mut findings = Vec::new();
        for mut polygon in boxes {
            checkpoint()?;
            for p in &mut polygon {
                p[0] *= rgb.width() as f32 / out_w as f32;
                p[1] *= rgb.height() as f32 / out_h as f32;
            }
            let (crop, crop_polygon) = crop_quad(&rgb, polygon);
            if crop.width() < 2 || crop.height() < 2 {
                continue;
            }
            let ratio = crop.width() as f32 / crop.height() as f32;
            let resized_w = (self.height as f32 * ratio).ceil().max(1.0) as usize;
            if resized_w > 3200 {
                findings.push("OCR line exceeds recognition width; needs visual review".into());
                continue;
            }
            let rec_w = resized_w.max(self.width).min(3200);
            let resized = image::imageops::resize(
                &crop,
                resized_w as u32,
                self.height as u32,
                FilterType::Triangle,
            );
            let input = Tensor::from_array((
                [1usize, 3, self.height, rec_w],
                normalize(&resized, [0.5; 3], [0.5; 3], rec_w),
            ))?;
            let result = self.rec.run(ort::inputs![input])?;
            let (shape, values) = result[0].try_extract_tensor::<f32>()?;
            if shape.len() != 3 || shape[0] != 1 {
                bail!("Unsupported OCR recognition output shape");
            }
            let steps = shape[1] as usize;
            let classes = shape[2] as usize;
            if classes != self.alphabet.len() + 1 {
                bail!(
                    "OCR model/dictionary mismatch: {classes} classes, {} dictionary entries",
                    self.alphabet.len()
                );
            }
            if steps == 0 || steps.checked_mul(classes) != Some(values.len()) {
                bail!("Invalid OCR recognition tensor length");
            }
            let mut previous = 0;
            let mut text = String::new();
            let mut confidence = 0f32;
            let mut runs: Vec<Emission> = Vec::new();
            for (step, row) in values.chunks_exact(classes).enumerate() {
                let (index, &score) = row
                    .iter()
                    .enumerate()
                    .max_by(|(_, a), (_, b)| a.total_cmp(b))
                    .context("Empty OCR result")?;
                if index != 0 && index != previous {
                    let token = &self.alphabet[index - 1];
                    text.push_str(token);
                    confidence += score;
                    runs.push(Emission {
                        token,
                        start: step,
                        end: step + 1,
                        score,
                    });
                } else if index != 0 {
                    runs.last_mut().context("Missing OCR emission")?.end = step + 1;
                }
                previous = index;
            }
            let score = confidence / runs.len().max(1) as f32;
            if text.trim().is_empty() {
                findings.push("Detected text region was not recognized".into());
                continue;
            }
            if score < 0.8 {
                findings.push("Low OCR recognition score; needs review".into());
            }
            // The recognizer sees right padding, not a stretched crop.
            let active = steps as f32 * resized_w as f32 / rec_w as f32;
            let line = OcrLine {
                text,
                score,
                polygon,
            };
            words.extend(ctc_words(
                &runs,
                active,
                self.height as f32 * active / resized_w as f32,
                crop_polygon,
                lines.len() as u32,
            ));
            lines.push(line);
        }
        if lines.is_empty() {
            findings.push(
                "No text recognized; image may contain non-text content or require vision".into(),
            );
        }
        findings.sort();
        findings.dedup();
        let raw = OcrResult {
            lines,
            findings,
            engine: "PP-OCRv5_mobile/onnxruntime-1.22.0/cpu".into(),
        };
        Ok((raw, words))
    }
}

fn normalize(image: &RgbImage, mean: [f32; 3], std: [f32; 3], width: usize) -> Vec<f32> {
    let h = image.height() as usize;
    let mut values = vec![0f32; 3 * h * width];
    for (x, y, p) in image.enumerate_pixels() {
        for c in 0..3 {
            values[c * h * width + y as usize * width + x as usize] =
                (f32::from(p[2 - c]) / 255.0 - mean[c]) / std[c];
        }
    }
    values
}

fn components(scores: &[f32], w: usize, h: usize) -> Vec<[[f32; 2]; 4]> {
    let mut seen = vec![false; scores.len()];
    let mut result = Vec::new();
    for start in 0..scores.len() {
        if seen[start] || scores[start] < 0.3 {
            continue;
        }
        let mut queue = VecDeque::from([start]);
        seen[start] = true;
        let mut points = Vec::new();
        let mut score = 0.0;
        while let Some(i) = queue.pop_front() {
            let x = i % w;
            let y = i / w;
            points.push((x as f32, y as f32));
            score += scores[i];
            for (nx, ny) in [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ] {
                if nx < w && ny < h {
                    let n = ny * w + nx;
                    if !seen[n] && scores[n] >= 0.3 {
                        seen[n] = true;
                        queue.push_back(n);
                    }
                }
            }
        }
        if points.len() < 8 || score / (points.len() as f32) < 0.6 {
            continue;
        }
        let n = points.len() as f32;
        let mx = points.iter().map(|p| p.0).sum::<f32>() / n;
        let my = points.iter().map(|p| p.1).sum::<f32>() / n;
        let xx = points.iter().map(|p| (p.0 - mx).powi(2)).sum::<f32>();
        let yy = points.iter().map(|p| (p.1 - my).powi(2)).sum::<f32>();
        let xy = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f32>();
        let theta = 0.5 * (2.0 * xy).atan2(xx - yy);
        let (sin, cos) = theta.sin_cos();
        let mut minx = f32::INFINITY;
        let mut maxx = f32::NEG_INFINITY;
        let mut miny = f32::INFINITY;
        let mut maxy = f32::NEG_INFINITY;
        for (x, y) in points {
            let rx = (x - mx) * cos + (y - my) * sin;
            let ry = -(x - mx) * sin + (y - my) * cos;
            minx = minx.min(rx);
            maxx = maxx.max(rx);
            miny = miny.min(ry);
            maxy = maxy.max(ry);
        }
        let width = (maxx - minx).max(1.0);
        let height = (maxy - miny).max(1.0);
        let expansion = width * height / (width + height);
        minx -= expansion;
        maxx += expansion;
        miny -= expansion;
        maxy += expansion;
        let mut polygon = [[minx, miny], [maxx, miny], [maxx, maxy], [minx, maxy]];
        for p in &mut polygon {
            let x = p[0];
            let y = p[1];
            p[0] = (mx + x * cos - y * sin).clamp(0.0, w as f32 - 1.0);
            p[1] = (my + x * sin + y * cos).clamp(0.0, h as f32 - 1.0);
        }
        result.push(polygon);
        if result.len() >= 1000 {
            break;
        }
    }
    result
}

type Quad = [[f32; 2]; 4];

fn crop_quad(image: &RgbImage, p: Quad) -> (RgbImage, Quad) {
    let distance =
        |a: [f32; 2], b: [f32; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    let w = distance(p[0], p[1])
        .max(distance(p[3], p[2]))
        .ceil()
        .clamp(1.0, 16000.0) as u32;
    let h = distance(p[0], p[3])
        .max(distance(p[1], p[2]))
        .ceil()
        .clamp(1.0, 16000.0) as u32;
    let mut result = RgbImage::new(w, h);
    for (x, y, pixel) in result.enumerate_pixels_mut() {
        let u = x as f32 / (w - 1).max(1) as f32;
        let v = y as f32 / (h - 1).max(1) as f32;
        let sx = (p[0][0] * (1.0 - u) * (1.0 - v)
            + p[1][0] * u * (1.0 - v)
            + p[2][0] * u * v
            + p[3][0] * (1.0 - u) * v)
            .clamp(0.0, image.width() as f32 - 1.0);
        let sy = (p[0][1] * (1.0 - u) * (1.0 - v)
            + p[1][1] * u * (1.0 - v)
            + p[2][1] * u * v
            + p[3][1] * (1.0 - u) * v)
            .clamp(0.0, image.height() as f32 - 1.0);
        let x0 = sx.floor() as u32;
        let y0 = sy.floor() as u32;
        let x1 = (x0 + 1).min(image.width() - 1);
        let y1 = (y0 + 1).min(image.height() - 1);
        let dx = sx - x0 as f32;
        let dy = sy - y0 as f32;
        for c in 0..3 {
            pixel[c] = (f32::from(image[(x0, y0)][c]) * (1.0 - dx) * (1.0 - dy)
                + f32::from(image[(x1, y0)][c]) * dx * (1.0 - dy)
                + f32::from(image[(x0, y1)][c]) * (1.0 - dx) * dy
                + f32::from(image[(x1, y1)][c]) * dx * dy)
                .round() as u8;
        }
    }
    if h > w * 2 {
        (image::imageops::rotate90(&result), [p[3], p[0], p[1], p[2]])
    } else {
        (result, p)
    }
}

// One nonblank class run. Match the original greedy decoder's score at
// the first step, even when the winning class persists for several steps.
struct Emission<'a> {
    token: &'a str,
    start: usize,
    end: usize,
    score: f32,
}

// Map a strip of the rectified crop back through the same bilinear map as
// crop_quad. Axis-aligned bounds of tilted strips can overlap in page space.
fn strip_bounds(p: Quad, left: f32, right: f32) -> [f32; 4] {
    let extent = |axis: usize| {
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for (a, b) in [(p[0][axis], p[1][axis]), (p[3][axis], p[2][axis])] {
            for t in [left, right] {
                let v = (a + (b - a) * t).clamp(a.min(b), a.max(b));
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        (lo, hi - lo)
    };
    let (x, w) = extent(0);
    let (y, h) = extent(1);
    [x, y, w, h]
}

fn ctc_words(
    runs: &[Emission<'_>],
    active: f32,
    height_steps: f32,
    polygon: Quad,
    line: u32,
) -> Vec<OcrWord> {
    // CTC spikes are anchors, not ink boundaries. Share blank steps with
    // adjacent emissions (including spaces), but don't absorb wide gutters.
    let reach = height_steps * 0.25;
    let mut words = Vec::new();
    let mut spans = Vec::new();
    let mut separated = true;
    let mut units = 0usize;
    for (i, run) in runs.iter().enumerate() {
        let start = run.start as f32;
        let end = run.end as f32;
        let prev = if i == 0 { 0.0 } else { runs[i - 1].end as f32 };
        let next = runs.get(i + 1).map_or(active, |r| r.start as f32);
        let left = start - ((start - prev) * 0.5).min(reach);
        let right = end + ((next - end).max(0.0) * 0.5).min(reach);
        let score = if run.score.is_finite() {
            run.score.clamp(0.0, 1.0)
        } else {
            0.0
        };
        for ch in run.token.chars() {
            units += 1;
            if ch.is_whitespace() {
                separated = true;
                continue;
            }
            if separated {
                words.push(OcrWord {
                    text: String::new(),
                    rect: [0.0; 4],
                    line,
                    score,
                });
                spans.push((left, right, units - 1, units));
                separated = false;
            }
            let word = words.last_mut().unwrap();
            word.text.push(ch);
            // A single uncertain digit matters even inside a long amount.
            word.score = word.score.min(score);
            let span = spans.last_mut().unwrap();
            span.1 = right;
            span.3 = units;
        }
    }
    // A class straddling two words has no internal timing. Likewise, an
    // emission in right padding cannot be placed by clipping to the edge.
    let timed = spans
        .iter()
        .all(|&(l, r, _, _)| l < r.min(active) && r <= active.ceil())
        && spans.windows(2).all(|pair| pair[0].1 <= pair[1].0);
    let single = words.len() == 1;
    for (word, (left, right, start, end)) in words.iter_mut().zip(spans) {
        let (l, r) = if single {
            (0.0, 1.0)
        } else if timed {
            (left / active, (right / active).min(1.0))
        } else {
            (start as f32 / units as f32, end as f32 / units as f32)
        };
        word.rect = strip_bounds(polygon, l, r);
    }
    words
}

/// The language names in the output of `tesseract --list-langs`. The first
/// line is a heading; `osd` is script detection, not a language.
pub fn parse_tesseract_languages(output: &str) -> Vec<String> {
    output
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|line| !line.is_empty() && *line != "osd" && !line.contains(char::is_whitespace))
        .map(str::to_owned)
        .collect()
}

fn tesseract_command() -> std::process::Command {
    let mut command = std::process::Command::new("tesseract");
    command.env_remove("LIBRARIAN_LOCAL_TOKEN");
    // Tesseract's OpenMP threads spin while they wait. Several processes at
    // once then starve each other, and pages time out instead of finishing.
    command.env("OMP_THREAD_LIMIT", "1");
    command
}

/// The languages for which Tesseract has data on this machine.
pub fn tesseract_languages() -> Result<Vec<String>> {
    let output = tesseract_command()
        .arg("--list-langs")
        .stdin(std::process::Stdio::null())
        .output()
        .context(
            "Tesseract could not be started. Install it, or choose the bundled Paddle engine.",
        )?;
    if !output.status.success() {
        bail!("Tesseract did not list its languages; repair the installation or choose Paddle");
    }
    // Releases differ on which stream carries the list.
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    if parse_tesseract_languages(&text).is_empty() {
        text = String::from_utf8_lossy(&output.stderr).into_owned();
    }
    let languages = parse_tesseract_languages(&text);
    if languages.is_empty() {
        bail!("Tesseract reports no installed language data");
    }
    Ok(languages)
}

/// The value to pass to Tesseract for a configured language. A value whose
/// parts are all installed is used as it is. The codes `en`, `zh` and `ja`,
/// which earlier configuration files hold, stand for `eng`, `chi_sim` and
/// `jpn`. Anything else is an error that names what is installed.
pub fn tesseract_language(configured: &str, installed: &[String]) -> Result<String> {
    let has = |name: &str| installed.iter().any(|i| i == name);
    if !configured.is_empty() && configured.split('+').all(has) {
        return Ok(configured.to_owned());
    }
    let earlier = match configured {
        "en" => Some("eng"),
        "zh" => Some("chi_sim"),
        "ja" => Some("jpn"),
        _ => None,
    };
    if let Some(name) = earlier.filter(|name| has(name)) {
        return Ok(name.to_owned());
    }
    bail!(
        "Tesseract has no language data for '{configured}'. Installed: {}. Choose one in Setup, under Processing defaults.",
        installed.join(", ")
    )
}

fn resolved_tesseract_language(configured: &str) -> Result<String> {
    static INSTALLED: std::sync::OnceLock<std::result::Result<Vec<String>, String>> =
        std::sync::OnceLock::new();
    match INSTALLED.get_or_init(|| tesseract_languages().map_err(|e| format!("{e:#}"))) {
        Ok(installed) => tesseract_language(configured, installed),
        Err(message) => bail!("{message}"),
    }
}

/// One recognized word: text, box (x, y, width, height) in image pixels with
/// the height of its line, the number of its line, and a score from 0 to 1.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OcrWord {
    pub text: String,
    pub rect: [f32; 4],
    pub line: u32,
    pub score: f32,
}

/// Legacy estimate for stored lines without CTC timing or word scores.
/// For fresh Paddle evidence use `Paddle::recognize_with_words` instead.
pub fn words_from_lines(lines: &[OcrLine]) -> Vec<OcrWord> {
    let mut words = Vec::new();
    for (number, line) in lines.iter().enumerate() {
        let xs = line.polygon.iter().map(|p| p[0]);
        let ys = line.polygon.iter().map(|p| p[1]);
        let (left, right) = (
            xs.clone().fold(f32::MAX, f32::min),
            xs.fold(f32::MIN, f32::max),
        );
        let (top, bottom) = (
            ys.clone().fold(f32::MAX, f32::min),
            ys.fold(f32::MIN, f32::max),
        );
        let parts: Vec<&str> = line.text.split_whitespace().collect();
        let units: usize = parts.iter().map(|p| p.chars().count() + 1).sum();
        if units == 0 || right <= left || bottom <= top {
            continue;
        }
        let unit = (right - left) / units as f32;
        let mut x = left;
        for part in parts {
            let width = unit * part.chars().count() as f32;
            words.push(OcrWord {
                text: part.to_owned(),
                rect: [x, top, width, bottom - top],
                line: number as u32,
                score: line.score,
            });
            x += width + unit;
        }
    }
    words
}

/// Tesseract's own word boxes, read without an async runtime. Each word takes
/// the top and height of its line, so that words of a line share a baseline.
pub fn tesseract_words(image: &Path, language: &str) -> Result<Vec<OcrWord>> {
    let language = resolved_tesseract_language(language)?;
    let mut child = tesseract_command()
        .arg(image)
        .args(["stdout", "-l", &language, "tsv"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .context("Tesseract could not be started")?;
    // Read on another thread so that a full pipe cannot stall the program.
    let mut pipe = child.stdout.take().context("Tesseract has no output")?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut pipe, &mut text).map(|_| text)
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            bail!("Tesseract timed out");
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    };
    let text = reader
        .join()
        .map_err(|_| anyhow::anyhow!("Tesseract output could not be read"))??;
    if !status.success() {
        bail!("Tesseract failed; check installation and language data");
    }
    let mut words: Vec<(OcrWord, [u32; 4])> = Vec::new();
    for row in text.lines().skip(1) {
        let c: Vec<_> = row.splitn(12, '\t').collect();
        if c.len() != 12 || c[0] != "5" || c[11].trim().is_empty() {
            continue;
        }
        let key = [c[1].parse()?, c[2].parse()?, c[3].parse()?, c[4].parse()?];
        words.push((
            OcrWord {
                text: c[11].trim().to_owned(),
                rect: [c[6].parse()?, c[7].parse()?, c[8].parse()?, c[9].parse()?],
                line: 0,
                score: (c[10].parse::<f32>()? / 100.0).clamp(0.0, 1.0),
            },
            key,
        ));
    }
    let mut bounds = std::collections::BTreeMap::new();
    for (word, key) in &words {
        let next = bounds.len() as u32;
        let (_, top, bottom) =
            bounds
                .entry(*key)
                .or_insert((next, word.rect[1], word.rect[1] + word.rect[3]));
        *top = top.min(word.rect[1]);
        *bottom = bottom.max(word.rect[1] + word.rect[3]);
    }
    Ok(words
        .into_iter()
        .map(|(mut word, key)| {
            let (line, top, bottom) = bounds[&key];
            word.line = line;
            word.rect[1] = top;
            word.rect[3] = bottom - top;
            word
        })
        .collect())
}

pub async fn tesseract(image: &Path, language: &str) -> Result<OcrResult> {
    let language = resolved_tesseract_language(language)?;
    let language = language.as_str();
    let mut command = tokio::process::Command::from(tesseract_command());
    command
        .arg(image)
        .args(["stdout", "-l", language, "tsv"])
        .kill_on_drop(true);
    let output = tokio::time::timeout(std::time::Duration::from_secs(120), command.output())
        .await
        .context("Tesseract timed out")??;
    if !output.status.success() {
        bail!("Tesseract failed; check installation and language data");
    }
    let text = String::from_utf8(output.stdout)?;
    let mut grouped: std::collections::BTreeMap<[u32; 4], OcrLine> =
        std::collections::BTreeMap::new();
    for row in text.lines().skip(1) {
        let c: Vec<_> = row.splitn(12, '\t').collect();
        if c.len() != 12 || c[0] != "5" || c[11].trim().is_empty() {
            continue;
        }
        let key = [c[1].parse()?, c[2].parse()?, c[3].parse()?, c[4].parse()?];
        let x = c[6].parse::<f32>()?;
        let y = c[7].parse::<f32>()?;
        let w = c[8].parse::<f32>()?;
        let h = c[9].parse::<f32>()?;
        let score = c[10].parse::<f32>()? / 100.0;
        let line = grouped.entry(key).or_insert(OcrLine {
            text: String::new(),
            score,
            polygon: [[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
        });
        if !line.text.is_empty() {
            line.text.push(' ');
        }
        line.text.push_str(c[11]);
        line.score = line.score.min(score);
        line.polygon[1][0] = x + w;
        line.polygon[2][0] = x + w;
        line.polygon[2][1] = (y + h).max(line.polygon[2][1]);
        line.polygon[3][1] = line.polygon[2][1];
    }
    let lines: Vec<_> = grouped.into_values().collect();
    let findings = if lines.is_empty() || lines.iter().any(|l| l.score < 0.8) {
        vec!["OCR contains uncertain or missing text".into()]
    } else {
        vec![]
    };
    Ok(OcrResult {
        lines,
        findings,
        engine: "tesseract-external".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The language passed to Tesseract is one it has data for, and values
    /// from earlier configuration files still select the language they meant.
    #[test]
    fn tesseract_language_is_checked_against_installed_data() {
        let installed = parse_tesseract_languages(
            "List of available languages in \"/usr/share/tessdata/\" (4):\nchi_sim\ndeu\neng\nosd\n",
        );
        assert_eq!(installed, ["chi_sim", "deu", "eng"]);
        assert_eq!(tesseract_language("deu", &installed).unwrap(), "deu");
        assert_eq!(
            tesseract_language("eng+deu", &installed).unwrap(),
            "eng+deu"
        );
        assert_eq!(tesseract_language("en", &installed).unwrap(), "eng");
        assert_eq!(tesseract_language("zh", &installed).unwrap(), "chi_sim");
        for absent in ["ja", "auto", "fra", "eng+fra", ""] {
            let error = tesseract_language(absent, &installed)
                .unwrap_err()
                .to_string();
            assert!(error.contains("chi_sim, deu, eng"), "{error}");
        }
    }
}
