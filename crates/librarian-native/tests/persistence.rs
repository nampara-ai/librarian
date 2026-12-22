use librarian_native::{config::Config, pipeline, store::Library};
use std::sync::{Arc, atomic::AtomicBool};

// This exercises the real parser, planner, SQLite journal, publisher and recovery
// path. A long unbroken Unicode token crosses both transport and edit boundaries;
// checking the output byte-for-byte catches dropped, duplicated or inserted text.
#[tokio::test]
async fn long_unicode_survives_chunking_and_recovery_without_duplicate_publication() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source.txt");
    let destination = temp.path().join("destination");
    let root = temp.path().join("library");
    let text = format!(
        "sentinel {} end\n\nA second paragraph.",
        "aé界🦀e\u{301}".repeat(30_000)
    );
    std::fs::write(&source, &text).unwrap();
    let mut config = Config::default();
    config.processing.edit = false;
    config.processing.classify = false;
    config.processing.vision = false;
    config.processing.chunk_bytes = 512;
    config.output.frontmatter = false;
    config.output.title = false;
    config.output.summary = false;
    config.output.review_notes = false;
    let library = Library::open(&root).unwrap();
    let id = pipeline::queue(&library, &source, &destination, &config, false, true).unwrap()[0];
    pipeline::run_queue(&library, Arc::new(AtomicBool::new(false)))
        .await
        .unwrap();
    let job = library.job(id).unwrap();
    assert_eq!(job.status, "complete", "{:?}", job.error);
    let output = job.output.unwrap();
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        format!("{text}\n")
    );

    // The crash window is after the file rename but before finishing the job and
    // indexing it. Source changes after ingestion must not change a resumed job.
    std::fs::write(&source, "The external source changed after ingestion.").unwrap();
    library
        .db
        .execute(
            "UPDATE jobs SET status='running',stage='exporting',output=NULL WHERE id=?",
            [id],
        )
        .unwrap();
    library
        .db
        .execute("UPDATE publications SET state='prepared' WHERE job=?", [id])
        .unwrap();
    library
        .db
        .execute("DELETE FROM search_index WHERE job=?", [id])
        .unwrap();
    drop(library);
    let library = Library::open(&root).unwrap();
    pipeline::run_queue(&library, Arc::new(AtomicBool::new(false)))
        .await
        .unwrap();
    let recovered = library.job(id).unwrap();
    assert_eq!(recovered.status, "complete", "{:?}", recovered.error);
    assert_eq!(recovered.output.as_deref(), Some(output.as_str()));
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        format!("{text}\n")
    );
    let publications = std::fs::read_dir(&destination)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|e| e == "md"))
        .count();
    assert_eq!(
        publications, 1,
        "Recovery must reuse the committed publication"
    );
    assert!(
        !library.search("sentinel", 10).unwrap().is_empty(),
        "Recovery must restore the searchable index"
    );

    // A control action acknowledged before publication must not revive the job.
    library
        .db
        .execute("UPDATE jobs SET status='paused' WHERE id=?", [id])
        .unwrap();
    assert!(librarian_native::export::publish(&library, id, &config).is_err());
    assert_eq!(library.job(id).unwrap().status, "paused");
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        format!("{text}\n")
    );
}

#[tokio::test]
async fn a_published_observation_keeps_positions_even_when_values_and_image_bytes_repeat()
-> anyhow::Result<()> {
    use librarian_native::passage::{DisplayCell, Resolution};
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("shelf");
    let destination = tmp.path().join("editions");
    let source = tmp.path().join("pairs.html");
    image::RgbImage::from_pixel(3, 2, image::Rgb([14, 24, 5]))
        .save(tmp.path().join("plate.png"))?;
    std::fs::write(
        &source,
        r#"<table><tr><th colspan="2">Sample</th><th>Control</th></tr>
    <tr><td rowspan="2">July</td><td>17</td><td>217</td></tr>
    <tr><td>17</td><td></td></tr><tr><td>August</td><td>0</td></tr></table>
    <figure><img src="plate.png" alt="before"><img src="plate.png" alt="after"></figure>"#,
    )?;
    let mut config = Config::default();
    config.processing.edit = false;
    config.processing.classify = false;
    config.processing.vision = false;
    let db = Library::open(&root)?;
    let id = pipeline::queue(&db, &source, &destination, &config, false, true)?[0];
    pipeline::run_queue(&db, Arc::new(AtomicBool::new(false))).await?;
    let joined = db.passage(id, 0, Some("17"))?;
    assert!(matches!(
        joined.cell_resolution,
        Some(Resolution::Candidates)
    ));
    assert_eq!(joined.matching_cells.len(), 2);
    let cell = |row, column| {
        db.passage_at(
            id,
            0,
            None,
            Some(DisplayCell {
                line: 0,
                row,
                column,
            }),
        )
    };
    for (row, offset, value) in [(1, 1, "17"), (2, 0, "17"), (2, 1, ""), (3, 1, "0")] {
        let original = cell(row, offset)?;
        assert!(matches!(original.cell_resolution, Some(Resolution::Exact)));
        let hit = &original.matching_cells[0];
        assert_eq!(
            (hit.row, hit.column, hit.text.as_str()),
            (row, if value.is_empty() { 2 } else { 1 }, value)
        );
        assert!(hit.region.is_none());
    }
    assert!(cell(3, 2)?.matching_cells.is_empty());
    let left = db.passage(id, 1, None)?;
    let right = db.passage(id, 2, None)?;
    let a = &left.sources[0].address;
    let b = &right.sources[0].address;
    let name = a.asset.as_ref().expect("first panel image");
    assert_eq!(a.asset, b.asset);
    assert_ne!(a.element, b.element);
    let exported = destination.join("assets").join(name);
    let bytes = std::fs::read(&exported)?;
    std::fs::remove_file(&exported)?;
    db.db.execute(
        "UPDATE jobs SET status='running',stage='exporting',output=NULL WHERE id=?",
        [id],
    )?;
    db.db
        .execute("UPDATE publications SET state='prepared' WHERE job=?", [id])?;
    drop(db);
    let db = Library::open(&root)?;
    pipeline::run_queue(&db, Arc::new(AtomicBool::new(false))).await?;
    assert_eq!(std::fs::read(&exported)?, bytes);
    assert_eq!(
        db.db
            .query_row("SELECT state FROM publications WHERE job=?", [id], |r| {
                r.get::<_, String>(0)
            })?,
        "published"
    );
    assert_eq!(db.passage(id, 1, None)?.revision, left.revision);
    Ok(())
}

#[tokio::test]
async fn word_notes_and_populated_merge_continuations_survive_publication() -> anyhow::Result<()> {
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    let tmp = tempfile::tempdir()?;
    let source = tmp.path().join("measurement.docx");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&source)?);
    zip.start_file("word/document.xml", SimpleFileOptions::default())?;
    zip.write_all(
        br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:body><w:tbl><w:tr><w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr>
<w:p><w:r><w:t>June</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>23</w:t>
<w:footnoteReference w:id="0"/></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p><w:r><w:t>Observatory</w:t></w:r></w:p></w:tc>
<w:tc><w:p><w:r><w:t>9</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:p><w:r><w:t>Unverified</w:t><w:endnoteReference w:id="0"/></w:r></w:p></w:body></w:document>"#,
    )?;
    zip.start_file("word/footnotes.xml", SimpleFileOptions::default())?;
    zip.write_all(
        br#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:footnote w:id="-1" w:type="separator"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>
<w:footnote w:id="0"><w:p><w:r><w:t>Annual average.</w:t></w:r></w:p></w:footnote></w:footnotes>"#,
    )?;
    drop(zip.finish()?);
    let db = Library::open(&tmp.path().join("library"))?;
    let mut config = Config::default();
    config.processing.edit = false;
    config.processing.classify = false;
    config.processing.vision = false;
    let id = pipeline::queue(&db, &source, &tmp.path().join("out"), &config, false, true)?[0];
    pipeline::run_queue(&db, Arc::new(AtomicBool::new(false))).await?;
    let job = db.job(id)?;
    assert_eq!(job.status, "needs_review", "{:?}", job.error);
    let md = std::fs::read_to_string(job.output.unwrap())?;
    assert!(md.contains("[^fn-0]: Annual average."));
    let mark = db.passage(id, 0, Some("23"))?;
    assert_eq!(mark.matching_cells[0].text, "23[^fn-0]");
    let label = db.passage(id, 0, Some("Observatory"))?;
    assert_eq!(
        (label.matching_cells[0].row, label.matching_cells[0].column),
        (1, 0)
    );
    let missing = db.accepted(id, 1)?.unwrap();
    assert_eq!(missing.findings.len(), 1);
    assert!(missing.findings[0].contains("en-0"));
    Ok(())
}
