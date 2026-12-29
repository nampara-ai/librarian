//! The local OCR engine, started by the first picture that needs it. Most PDF
//! files hold their own text, and loading the models takes longer than parsing.
use super::{ReadRaster, Reader, Recruit};
use crate::ocr::{Observation, OcrWord, Paddle, Vision};
use anyhow::{Context, Result, ensure};
use image::DynamicImage;
use std::path::{Path, PathBuf};

const ENGINES: [&str; 3] = ["onnxruntime", "det", "rec"];

pub struct Standby {
    engines: PathBuf,
    language: String,
    paddle: bool,
    multilingual: bool,
    vision: Option<Vision>,
    started: Option<Reader>,
}

impl Standby {
    /// The bundled engine when its files are installed, otherwise Tesseract
    /// when the program is installed.
    pub fn find(library_root: &Path, language: &str) -> Option<Self> {
        let engines = library_root.join("engines");
        let ready = |folder| crate::assets::pinned(&engines, folder).is_ok();
        let paddle = ENGINES.into_iter().all(ready);
        (paddle || Reader::find(library_root, "tesseract", language).is_some()).then(|| Self {
            engines,
            language: language.to_owned(),
            paddle,
            multilingual: false,
            vision: None,
            started: None,
        })
    }

    pub fn enable_multilingual(&mut self) -> Result<()> {
        ensure!(
            self.paddle,
            "Multilingual OCR requires the bundled Paddle engine"
        );
        crate::ocr::recovery::check()?;
        self.multilingual = true;
        Ok(())
    }

    pub fn consult(&mut self, vision: Vision) -> Result<()> {
        ensure!(
            self.paddle,
            "Careful reading needs the bundled OCR engine; run librarian engines install --careful"
        );
        self.vision = Some(vision);
        Ok(())
    }

    /// The name that goes into the record of a parsed file.
    pub fn name(&self) -> &'static str {
        match (self.paddle, self.multilingual) {
            (true, true) => "paddle+tesseract",
            (true, false) => "paddle",
            _ => "tesseract",
        }
    }

    fn reader(&mut self) -> Result<&mut Reader> {
        if self.started.is_none() {
            let reader = if self.paddle {
                match Paddle::load(&self.engines) {
                    Ok(engine) => self.equip(engine)?,
                    Err(fault) => {
                        // The files are there and do not load.
                        let root = self.engines.parent().unwrap_or(&self.engines);
                        let other = Reader::find(root, "tesseract", &self.language);
                        let other = other
                            .filter(|_| !self.multilingual && self.vision.is_none())
                            .ok_or(fault)
                            .context("The local OCR engine did not start. Run `librarian engines install`")?;
                        self.paddle = false;
                        other
                    }
                }
            } else {
                Reader::Tesseract(self.language.clone())
            };
            self.started = Some(reader);
        }
        self.started.as_mut().context("No OCR engine")
    }

    fn equip(&self, mut engine: Paddle) -> Result<Reader> {
        engine.multilingual = self.multilingual;
        if let Some(vision) = &self.vision {
            engine.consult(vision.again()?);
        }
        Ok(Reader::Paddle(Box::new(engine)))
    }
}

impl ReadRaster for Standby {
    fn crew(&mut self) -> Option<(Recruit, &mut (dyn ReadRaster + Send))> {
        let more = Self {
            engines: self.engines.clone(),
            language: self.language.clone(),
            paddle: self.paddle,
            multilingual: self.multilingual,
            vision: self.vision.as_ref().and_then(|vision| vision.again().ok()),
            started: None,
        };
        let recruit: Recruit = Box::new(move |threads| {
            Ok(Box::new(if more.paddle {
                more.equip(Paddle::staffed(&more.engines, threads)?)?
            } else {
                Reader::Tesseract(more.language.clone())
            }))
        });
        Some((recruit, self))
    }

    fn observe(&mut self, image: &DynamicImage) -> Result<Observation> {
        self.reader()?.observe(image)
    }

    fn glance(&mut self, image: &DynamicImage) -> Result<Vec<OcrWord>> {
        self.reader()?.glance(image)
    }

    fn rest(&mut self) {
        self.started = None;
    }
}
