//! Open the requested reader only for a placement that needs recognition.
//! Offline import, native-only PDFs and edits do not need an OCR installation.
use crate::{
    ocr::{Observation, OcrWord, Paddle},
    parse::{ReadRaster, Reader},
};
use anyhow::{Context, Result};
use image::DynamicImage;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    #[default]
    Auto,
    Paddle,
    Tesseract,
    TesseractWith(librarian_core::studio::TesseractLanguages),
    #[cfg(target_os = "macos")]
    Vision,
    #[cfg(target_os = "macos")]
    VisionFast,
    #[cfg(target_os = "macos")]
    VisionDetect,
}

impl Engine {
    pub(super) fn languages(self) -> Option<librarian_core::studio::TesseractLanguages> {
        if let Self::TesseractWith(languages) = self {
            Some(languages)
        } else {
            None
        }
    }
    pub(super) fn recorded(self) -> Result<librarian_core::studio::OpticalReader> {
        use librarian_core::studio::OpticalReader;
        Ok(match self {
            Self::Auto => anyhow::bail!("Automatic OCR must resolve before recording its reader"),
            Self::Paddle => OpticalReader::Paddle,
            Self::Tesseract | Self::TesseractWith(_) => OpticalReader::Tesseract,
            #[cfg(target_os = "macos")]
            Self::Vision => OpticalReader::Vision,
            #[cfg(target_os = "macos")]
            Self::VisionFast => OpticalReader::VisionFast,
            #[cfg(target_os = "macos")]
            Self::VisionDetect => OpticalReader::VisionDetect,
        })
    }
}

enum Active {
    Standard(Reader),
    #[cfg(target_os = "macos")]
    Apple(super::vision::Vision),
}

/// One serial import sequence with a fixed reader choice. Only the primary
/// Vision process can outlive a document, never its session or scan partner.
pub struct ImportBatch {
    choice: Engine,
    #[cfg(target_os = "macos")]
    idle: Option<super::vision::Vision>,
}

impl ImportBatch {
    pub fn new(choice: Engine) -> Self {
        Self {
            choice,
            #[cfg(target_os = "macos")]
            idle: None,
        }
    }

    pub(super) fn session<'a>(&mut self, root: &'a Path, scan_limit: u8) -> Session<'a> {
        let mut session = Session::new(root, self.choice);
        session.scan_limit = scan_limit;
        #[cfg(target_os = "macos")]
        {
            session.idle = self.idle.take();
        }
        session
    }
}

pub(super) struct Session<'a> {
    #[cfg(target_os = "macos")]
    idle: Option<super::vision::Vision>,
    root: &'a Path,
    choice: Engine,
    active: Option<Active>,
    scan_limit: u8,
    paired: bool,
}

impl<'a> Session<'a> {
    pub fn new(root: &'a Path, choice: Engine) -> Self {
        Self {
            root,
            choice,
            #[cfg(target_os = "macos")]
            idle: None,
            active: None,
            scan_limit: 1,
            paired: false,
        }
    }

    pub(super) fn into_batch(self) -> ImportBatch {
        ImportBatch {
            choice: self.choice,
            #[cfg(target_os = "macos")]
            idle: match self.active {
                Some(Active::Apple(worker)) => Some(worker),
                Some(Active::Standard(_)) => None,
                None => self.idle,
            },
        }
    }

    pub(super) fn workers(&self) -> u8 {
        u8::from(self.active.is_some()) + u8::from(self.paired)
    }

    /// Use the already selected local reader. Neither ordinary imports nor
    /// the reading cache participate in this private, whole-page retry.
    pub(super) fn observe_visible(
        &mut self,
        image: &DynamicImage,
        retry: &mut Option<crate::ocr::EmptyRetry>,
    ) -> Result<Observation> {
        if let Some(Active::Standard(Reader::Paddle(engine))) = &mut self.active {
            return engine
                .observe_with(
                    image,
                    super::host::check,
                    crate::ocr::DetectionMode::Recovery(retry),
                )
                .map(|(_, observation)| observation);
        }
        self.observe(image)
    }

    pub fn used(&self) -> Option<Engine> {
        match self.active.as_ref()? {
            Active::Standard(Reader::Paddle(_)) => Some(Engine::Paddle),
            Active::Standard(Reader::Tesseract(_)) => Some(match self.choice {
                choice @ Engine::TesseractWith(_) => choice,
                _ => Engine::Tesseract,
            }),
            #[cfg(target_os = "macos")]
            Active::Apple(worker) => Some(worker.engine()),
        }
    }

    pub(super) fn read_lines(&mut self, images: &[DynamicImage]) -> Result<Vec<Vec<OcrWord>>> {
        if images.len() > 1 {
            self.ensure_started()?;
            if let Some(Active::Standard(Reader::Tesseract(language))) = self.active.as_ref() {
                return crate::ocr::studio_lines(images, language);
            }
        }
        images.iter().map(|image| self.read_line(image)).collect()
    }

    /// Read a narrow strip without populating the full-page observation cache.
    pub(super) fn read_line(&mut self, image: &DynamicImage) -> Result<Vec<OcrWord>> {
        self.ensure_started()?;
        if let Some(Active::Standard(Reader::Tesseract(language))) = self.active.as_ref() {
            crate::ocr::studio_tesseract(image, language, crate::ocr::TextRegion::Line)
        } else {
            Ok(self.observe(image)?.words)
        }
    }

    pub(super) fn ensure_started(&mut self) -> Result<()> {
        if self.active.is_none() {
            self.active = Some(self.start()?);
        }
        Ok(())
    }

    fn start(&mut self) -> Result<Active> {
        // An idle helper counts only when this document requests OCR.
        #[cfg(target_os = "macos")]
        if let Some(worker) = self.idle.take() {
            return Ok(Active::Apple(worker));
        }
        if super::diagnostics::restricted() {
            match self.choice {
                Engine::Tesseract | Engine::TesseractWith(_) => anyhow::bail!(
                    "Tesseract is not available in restricted Studio. Use the full librarian command for Tesseract or use --ocr off"
                ),
                #[cfg(target_os = "macos")]
                Engine::Auto | Engine::Vision | Engine::VisionFast | Engine::VisionDetect => {
                    let worker = super::vision::Vision::start(self.choice)
                        .context("Studio requires the sibling librarian-vision helper for Apple OCR and Automatic. Restore the helper or use --ocr off")?;
                    return Ok(Active::Apple(worker));
                }
                #[cfg(not(target_os = "macos"))]
                Engine::Auto => {}
                Engine::Paddle => {}
            }
            let engines = super::diagnostics::engines_path(self.root)?;
            // Paddle::load resolves these same manifest entries again. Check
            // containment before it can load the runtime or open model sessions.
            super::diagnostics::check_staged_paddle(&engines)?;
            let paddle =
                Paddle::load(&engines).context("Cannot load the staged Paddle OCR engine")?;
            return Ok(Active::Standard(Reader::Paddle(Box::new(paddle))));
        }
        // Prefer the sibling helper on macOS. Resolve once per session so
        // the receipt and observation cache identify the reader actually used.
        #[cfg(target_os = "macos")]
        if self.choice == Engine::Auto
            && let Ok(worker) = super::vision::Vision::start(Engine::Vision)
        {
            return Ok(Active::Apple(worker));
        }
        let reader = match self.choice {
            Engine::Auto => Reader::find(self.root, "paddle", "eng")
                .context("No offline OCR engine. Install the local engines or use --ocr off")?,
            Engine::Paddle => Reader::Paddle(Box::new(
                Paddle::load(&self.root.join("engines"))
                    .context("Cannot load the bundled Paddle OCR engine")?,
            )),
            Engine::TesseractWith(languages) => {
                let installed = crate::ocr::tesseract_languages()?;
                for requested in languages.as_str().split('+') {
                    anyhow::ensure!(
                        installed.iter().any(|l| l == requested),
                        "Tesseract pack '{requested}' is missing. Installed packs: {}",
                        installed.join(", ")
                    );
                }
                Reader::Tesseract(languages.as_str().to_owned())
            }
            Engine::Tesseract => Reader::find(self.root, "tesseract", "eng")
                .context("Tesseract needs to be installed locally with English language data")?,
            #[cfg(target_os = "macos")]
            Engine::Vision | Engine::VisionFast | Engine::VisionDetect => {
                return Ok(Active::Apple(super::vision::Vision::start(self.choice)?));
            }
        };
        Ok(Active::Standard(reader))
    }
}

#[cfg(target_os = "macos")]
impl ReadRaster for super::vision::Vision {
    fn inspect_missing_lines(&self) -> bool {
        self.accurate()
    }
    fn observe(&mut self, image: &DynamicImage) -> Result<Observation> {
        super::vision::Vision::read(self, image).map(Into::into)
    }
}

impl ReadRaster for Session<'_> {
    #[cfg(target_os = "macos")]
    fn inspect_missing_lines(&self) -> bool {
        matches!(self.used(), Some(Engine::Vision | Engine::VisionDetect))
    }

    fn companion(&mut self) -> Result<Option<Box<dyn ReadRaster + Send>>> {
        if self.scan_limit < 2
            || self.paired
            || !std::thread::available_parallelism().is_ok_and(|n| n.get() >= 4)
        {
            return Ok(None);
        }
        #[cfg(target_os = "macos")]
        if matches!(
            self.choice,
            Engine::Auto | Engine::Vision | Engine::VisionFast | Engine::VisionDetect
        ) {
            // Resolve Auto exactly once. Both helpers must use the same reader.
            self.ensure_started()?;
            if let Some(Active::Apple(_)) = &self.active {
                let partner = super::vision::Vision::start(self.choice).context(
                    "Cannot start the second Vision reader. Retry with --scan-workers 1",
                )?;
                self.paired = true;
                return Ok(Some(Box::new(partner)));
            }
        }
        Ok(None)
    }

    fn observe(&mut self, image: &DynamicImage) -> Result<Observation> {
        self.ensure_started()?;
        match self.active.as_mut().context("OCR did not start")? {
            Active::Standard(Reader::Paddle(engine)) => Ok(engine.observe(image, || Ok(()))?.1),
            Active::Standard(Reader::Tesseract(language)) => {
                crate::ocr::studio_tesseract(image, language, crate::ocr::TextRegion::Page)
                    .map(Into::into)
            }
            #[cfg(target_os = "macos")]
            Active::Apple(engine) => engine.observe(image),
        }
    }
}

/// Reuse is deliberately limited to readers whose executable and language
/// assets we can identify. The system Tesseract installation may change
/// its dictionaries or build in place.
fn reader_id(session: &Session<'_>) -> Result<Option<String>> {
    let engine = session.used().context("No active reader")?;
    let mut hash = blake3::Hasher::new();
    hash.update(b"librarian.read.v1");
    hash.update(std::env::consts::ARCH.as_bytes());
    hash.update(std::env::consts::OS.as_bytes());
    hash.update(&serde_json::to_vec(&engine)?);
    // Older detection observations did not confirm the effective mode.
    #[cfg(target_os = "macos")]
    if engine == Engine::VisionDetect {
        hash.update(b"detected_v1");
    }
    match engine {
        Engine::Auto | Engine::Tesseract | Engine::TesseractWith(_) => return Ok(None),
        Engine::Paddle => {
            let Some(Active::Standard(Reader::Paddle(reader))) = &session.active else {
                anyhow::bail!("No active Paddle reader");
            };
            // Bump this tag when scan observations change without new assets.
            // Old keys omitted detector settings and optional readers.
            hash.update(b"paddle-observations-v2\0");
            let required = super::diagnostics::paddle_files()
                .into_iter()
                .map(|(_, folder, name)| (folder, name));
            let optional = reader
                .optional_folders()
                .flat_map(|folder| super::diagnostics::RECOGNIZER_FILES.map(|name| (folder, name)));
            for (folder, name) in required.chain(optional) {
                let digest = crate::assets::verified_sha256(reader.engines(), folder, name)?;
                hash.update(&serde_json::to_vec(&(folder, name, digest))?);
            }
        }
        #[cfg(target_os = "macos")]
        Engine::Vision | Engine::VisionFast | Engine::VisionDetect => {
            let mut file = |path: &Path| -> Result<()> {
                let digest = crate::export::stream_digest(&mut super::storage::regular(path)?)?;
                hash.update(digest.as_bytes());
                Ok(())
            };
            file(&std::env::current_exe()?.with_file_name("librarian-vision"))?;
            file(Path::new(
                "/System/Library/CoreServices/SystemVersion.plist",
            ))?;
        }
    }
    Ok(Some(hash.finalize().to_hex().to_string()))
}

pub(super) struct CachedReader<'a> {
    session: Session<'a>,
    project: &'a Path,
    source: &'a str,
    mode: super::CacheMode,
    store: Option<super::observations::Observations>,
    pub(super) cached: usize,
    pub(super) recognized: usize,
    pub(super) identity: Option<String>,
}

impl<'a> CachedReader<'a> {
    pub(super) fn new(
        root: &'a Path,
        choice: Engine,
        project: &'a Path,
        source: &'a str,
        mode: super::CacheMode,
    ) -> Self {
        Self {
            session: Session::new(root, choice),
            project,
            source,
            mode,
            store: None,
            cached: 0,
            recognized: 0,
            identity: None,
        }
    }

    pub(super) fn used(&self) -> Option<Engine> {
        self.session.used()
    }
}

impl CachedReader<'_> {
    fn ensure_active(&mut self) -> Result<()> {
        if self.session.active.is_none() {
            self.session.active = Some(self.session.start()?);
            let active = self.session.used().context("No active reader")?;
            self.identity = reader_id(&self.session)?;
            if self.mode != super::CacheMode::Off
                && let Some(id) = self.identity.as_deref()
            {
                self.store=Some(super::observations::Observations::open(self.project,self.source,id,active==Engine::Paddle)
                    .context("Cannot open the project's private OCR cache. Check permissions or use --no-cache")?);
            }
        }

        Ok(())
    }

    /// Isolated letters require single-character segmentation. Never put one
    /// of these responses into the word / line observation cache.
    pub(super) fn read_divider(&mut self, image: &DynamicImage) -> Result<Vec<OcrWord>> {
        #[cfg(target_os = "macos")]
        if self.session.active.is_none()
            && self.session.choice == Engine::Auto
            && let Ok(worker) = super::vision::Vision::start(Engine::VisionFast)
        {
            self.session.choice = Engine::VisionFast;
            self.session.active = Some(Active::Apple(worker));
            self.identity = reader_id(&self.session)?;
        }
        self.ensure_active()?;
        if let Some(Active::Standard(Reader::Tesseract(language))) = &self.session.active {
            let words =
                crate::ocr::studio_tesseract(image, language, crate::ocr::TextRegion::Divider)?;
            self.recognized += 1;
            Ok(words)
        } else {
            self.read(image)
        }
    }
}

impl ReadRaster for CachedReader<'_> {
    #[cfg(target_os = "macos")]
    fn inspect_missing_lines(&self) -> bool {
        matches!(self.used(), Some(Engine::Vision | Engine::VisionDetect))
    }

    fn observe(&mut self, image: &DynamicImage) -> Result<Observation> {
        self.ensure_active()?;
        let entry = self.store.as_ref().map(|store| (store, store.key(image)));
        if self.mode == super::CacheMode::Reuse
            && let Some((store, key)) = &entry
            && let Some(observation) = store.get(key, image)?
        {
            self.cached += 1;
            return Ok(observation);
        }
        let observation = self.session.observe(image)?;
        self.recognized += 1;
        if let Some((store, key)) = entry {
            store.put(&key, image, &observation)?;
        }
        Ok(observation)
    }
}
