use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::Path;

mod detect;
mod gather;
mod paddle;
pub(crate) mod recovery;
mod spacing;
mod strip;
mod support;
mod vision;
pub use paddle::Paddle;
pub(crate) use paddle::{DetectionMode, EmptyRetry};
pub use vision::{ROOM as VISION_ROOM, Service, Vision};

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
    command.env("OMP_THREAD_LIMIT", "1");
    command
}

/// The languages for which Tesseract has data on this machine.
pub fn tesseract_languages() -> Result<Vec<String>> {
    Ok(inventory()?.0)
}

fn inventory() -> Result<(Vec<String>, bool)> {
    let output=process(tesseract_command().arg("--list-langs"),10,1024*1024)
        .context("Cannot list local Tesseract packs. Check the installation or choose the bundled Paddle engine.")?;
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
    Ok((languages, text.lines().any(|l| l.trim() == "osd")))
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

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OcrWord {
    pub text: String,
    pub rect: [f32; 4],
    pub line: u32,
    pub score: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "upright")]
    pub turn: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reread: bool,
}

/// Measurements from one selected reading, in the input crop's pixels.
/// None means the reader supplied no rejection information.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Observation {
    pub words: Vec<OcrWord>,
    pub rejected: Option<Vec<[f32; 4]>>,
}

impl From<Vec<OcrWord>> for Observation {
    fn from(words: Vec<OcrWord>) -> Self {
        Self {
            words,
            rejected: None,
        }
    }
}

fn upright(turn: &u32) -> bool {
    *turn == 0
}

// A portable TESSDATA_PREFIX may contain only traineddata files. The
// positional "tsv" asks for configs/tsv and can silently produce plain
// text when that file is missing. Select the renderer directly instead.
fn tsv_args(language: &str) -> [&str; 5] {
    ["stdout", "-l", language, "-c", "tessedit_create_tsv=1"]
}

fn tsv_rows(text: &str) -> Result<impl Iterator<Item = &str>> {
    let mut rows = text.lines();
    let header = concat!(
        "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\t",
        "left\ttop\twidth\theight\tconf\ttext"
    );
    if rows.next() != Some(header) {
        bail!(
            "Tesseract did not return its word coordinates. Check TSV support in this installation."
        );
    }
    Ok(rows)
}

/// Tesseract's own word boxes, read without an async runtime. Each word takes
/// the top and height of its line, so that words of a line share a baseline.
pub fn tesseract_words(image: &Path, language: &str) -> Result<Vec<OcrWord>> {
    let language = resolved_tesseract_language(language)?;
    let text = invoke(image, &tsv_args(&language), 180)?;
    parse_tsv(&text)
}

pub(crate) enum TextRegion {
    Page,
    Divider,
    Line,
}

/// The Studio session already validated these exact names. Do not send
/// them through the older alias and process-wide inventory resolver.
pub(crate) fn studio_tesseract(
    image: &image::DynamicImage,
    language: &str,
    region: TextRegion,
) -> Result<Vec<OcrWord>> {
    let file = tempfile::Builder::new().suffix(".png").tempfile()?;
    image.save_with_format(file.path(), image::ImageFormat::Png)?;
    let mut args = tsv_args(language).to_vec();
    let seconds = match region {
        TextRegion::Page => 180,
        TextRegion::Divider => {
            args.extend(["--psm", "10", "--dpi", "300"]);
            30
        }
        TextRegion::Line => {
            args.extend(["--psm", "7"]);
            30
        }
    };
    parse_tsv(&studio_tsv(file.path(), &args, seconds)?)
}

fn studio_tsv(path: &Path, args: &[&str], seconds: u64) -> Result<String> {
    let output = recognize(path, args, seconds)?;
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    if diagnostic.contains("Failed loading language")
        || diagnostic.contains("Error opening data file")
        || diagnostic.contains("Could not initialize tesseract")
    {
        bail!("Tesseract could not load all requested language data. Check the selected packs.");
    }
    Ok(String::from_utf8(output.stdout)?)
}

// Keep one DPI per invocation. Each frame is one line from this page,
// and the second scale always starts a fresh process. The private file
// lives only for this call, just like an individual PNG crop.
pub(crate) const LINE_BATCH: usize = 4;

pub(crate) fn studio_lines(
    images: &[image::DynamicImage],
    language: &str,
) -> Result<Vec<Vec<OcrWord>>> {
    anyhow::ensure!(
        (2..=LINE_BATCH).contains(&images.len()),
        "Unexpected crop count"
    );
    let mut file = tempfile::Builder::new().suffix(".tif").tempfile()?;
    {
        let mut encoder = tiff::encoder::TiffEncoder::new(file.as_file_mut())?;
        for image in images {
            let data = image.as_rgb8().context("Expected an RGB number crop")?;
            encoder.write_image::<tiff::encoder::colortype::RGB8>(
                data.width(),
                data.height(),
                data.as_raw(),
            )?;
        }
    }
    let mut args = tsv_args(language).to_vec();
    args.extend(["--psm", "7", "-c", "classify_enable_learning=0"]);
    let tsv = studio_tsv(file.path(), &args, 30)
        .context("Could not read grouped crops. Check TIFF support or select one number.")?;
    line_pages(&tsv, images)
}

// Split by validated page headers, never by a count of recognized words.
// An empty page must still consume its position in the request.
fn line_pages(text: &str, images: &[image::DynamicImage]) -> Result<Vec<Vec<OcrWord>>> {
    let mut pages = Vec::<Vec<&str>>::with_capacity(images.len());
    for row in tsv_rows(text)? {
        let mut fields = row.splitn(12, '\t');
        let level = fields.next();
        let number: usize = fields.next().context("Missing OCR page number")?.parse()?;
        if level == Some("1") {
            let image = images.get(pages.len()).context("Extra OCR page")?;
            let width: u32 = fields.nth(6).context("Missing OCR page width")?.parse()?;
            let height: u32 = fields.next().context("Missing OCR page height")?.parse()?;
            anyhow::ensure!(
                (width, height) == (image.width(), image.height()),
                "OCR page size differs from the requested crop"
            );
            pages.push(Vec::new());
        }
        anyhow::ensure!(number == pages.len() && number > 0, "OCR page out of order");
        if level == Some("5") {
            anyhow::ensure!(fields.count() == 10, "Incomplete OCR word record");
            pages[number - 1].push(row);
        }
    }
    anyhow::ensure!(pages.len() == images.len(), "OCR omitted a requested crop");
    pages.into_iter().map(parse_tsv_rows).collect()
}

fn recognize(image: &Path, args: &[&str], seconds: u64) -> Result<std::process::Output> {
    let output = process(
        tesseract_command().arg(image).args(args),
        seconds,
        128 * 1024 * 1024,
    )?;
    crate::parse::usage::record("tesseract");
    anyhow::ensure!(
        output.status.success(),
        "Tesseract failed. Check installation and language data"
    );
    Ok(output)
}

fn invoke(image: &Path, args: &[&str], seconds: u64) -> Result<String> {
    Ok(String::from_utf8(recognize(image, args, seconds)?.stdout)?)
}

// Read both streams concurrently. A partially loaded language list can
// produce usable TSV and a successful exit status. Never print stderr,
// which may contain document text, or treat that case as an exact read.
fn process(
    command: &mut std::process::Command,
    seconds: u64,
    limit: u64,
) -> Result<std::process::Output> {
    use std::{
        io::Read,
        process::Stdio,
        time::{Duration, Instant},
    };
    const MAX_DIAGNOSTIC: u64 = 1024 * 1024;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Tesseract could not be started")?;
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let drain = |pipe: Box<dyn Read + Send>, cap: u64| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new().spawn(move || {
            let mut bytes = Vec::new();
            let read = pipe.take(cap + 1).read_to_end(&mut bytes).map(|_| bytes);
            let _ = tx.send(read);
        })?;
        Ok::<_, std::io::Error>(rx)
    };
    let output = (|| -> Result<_> {
        let stdout = drain(
            Box::new(child.stdout.take().context("Tesseract has no output")?),
            limit,
        )?;
        let stderr = drain(
            Box::new(
                child
                    .stderr
                    .take()
                    .context("Tesseract has no diagnostic stream")?,
            ),
            MAX_DIAGNOSTIC,
        )?;
        let status = loop {
            if let Some(done) = child.try_wait()? {
                break done;
            }
            anyhow::ensure!(Instant::now() < deadline, "Tesseract timed out");
            std::thread::sleep(Duration::from_millis(20));
        };
        let stdout = stdout
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .context("Tesseract output did not close")??;
        let stderr = stderr
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .context("Tesseract diagnostics did not close")??;
        anyhow::ensure!(
            stdout.len() as u64 <= limit && stderr.len() as u64 <= MAX_DIAGNOSTIC,
            "Tesseract output exceeds its size limit"
        );
        Ok(std::process::Output {
            status,
            stdout,
            stderr,
        })
    })();
    if output.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    output
}

fn parse_tsv(text: &str) -> Result<Vec<OcrWord>> {
    parse_tsv_rows(tsv_rows(text)?)
}

fn parse_tsv_rows<'a>(rows: impl IntoIterator<Item = &'a str>) -> Result<Vec<OcrWord>> {
    let mut words: Vec<(OcrWord, [u32; 4])> = Vec::new();
    for row in rows {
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
                ink: None,
                turn: 0,
                reread: false,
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
            // Keep the original glyph extent for stroke and size measurements.
            // The expanded line box remains available for matching native text.
            word.ink = Some(word.rect);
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
        .args(tsv_args(language))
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
    for row in tsv_rows(&text)? {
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
