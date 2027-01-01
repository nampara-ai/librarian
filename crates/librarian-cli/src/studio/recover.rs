//! Separate, private recovery. Write counts to stdout and keep review
//! evidence, source identity and individual words in the new folder.
use super::{LocalReader, emit, progress_writer, render_worker};
use anyhow::Result;
use clap::Args;
use librarian_native::studio::recover;
use serde_json::json;
use std::{
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Args)]
pub struct Recover {
    /// One original PDF. Never changes a project.
    source: PathBuf,
    /// A new private folder for recovery.json and page evidence.
    #[arg(short, long)]
    output: PathBuf,
    /// Physical PDF page, repeatable. Read all pages if omitted.
    #[arg(long, value_name = "N")]
    page: Vec<u32>,
    /// Choose a local OCR engine. This command reads only rendered pixels.
    #[arg(long, value_enum, default_value_t = LocalReader::Auto)]
    reader: LocalReader,
    /// Installed Tesseract packs in priority order. Requires --reader tesseract.
    #[arg(long, requires="reader", value_name="PACKS", hide=librarian_native::studio::restricted())]
    ocr_language: Option<librarian_core::studio::TesseractLanguages>,
    /// Send one text-free progress record per attempted page to stderr.
    #[arg(long)]
    progress: bool,
}

impl Recover {
    pub(super) async fn run(self, root: &Path) -> Result<u8> {
        let choice = self.reader.with_language(self.ocr_language)?;
        let root = root.to_owned();
        let progress = self.progress;
        let result = render_worker(move |_| {
            // render_worker installs the interrupt for host::check(). This writer
            // also checks for host loss and a stalled progress pipe.
            let mut send = progress_writer(None);
            recover::read(
                &root,
                &self.source,
                &self.output,
                choice,
                &self.page,
                |page, done, total| {
                    if self.progress {
                        send(&json!({"phase":"recover","page":page,"done":done,"total":total}))?;
                    }
                    Ok(())
                },
            )
        })
        .await?;
        let partial = result.recognized != result.requested;
        if emit(&result).is_err() {
            if !progress {
                let _ = writeln!(
                    std::io::stderr().lock(),
                    "Recovery folder saved. Cannot write the summary."
                );
            }
            return Ok(if partial { 2 } else { 1 });
        }
        Ok(if partial { 2 } else { 0 })
    }
}
