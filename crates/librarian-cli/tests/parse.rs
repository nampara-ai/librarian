use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn parse(source: &Path, output: &Path, more: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_librarian"))
        .arg("--json")
        .arg("parse")
        .arg(source)
        .args(["-r", "--jobs", "3", "--create-output", "-o"])
        .arg(output)
        .args(more)
        .output()
        .unwrap()
}

fn lines(output: &Output) -> Vec<serde_json::Value> {
    String::from_utf8(output.stdout.clone())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn a_folder_is_parsed_in_workers_continued_and_kept_from_conflicts() {
    let home = tempfile::tempdir().unwrap();
    let (source, output) = (home.path().join("in"), home.path().join("out"));
    fs::create_dir_all(source.join("sub")).unwrap();
    let page = "<html><body><h1>Lease</h1><p>Rent is <b>due</b> monthly.</p></body></html>";
    fs::write(source.join("lease.html"), page).unwrap();
    fs::write(
        source.join("lease.rtf"),
        r"{\rtf1 Rent is {\b due} monthly.\par}",
    )
    .unwrap();
    fs::write(source.join("sub/lease.csv"), "Unit,Rent\n1A,900\n").unwrap();
    fs::write(source.join("broken.docx"), "not a document").unwrap();
    fs::write(source.join("song.mp3"), "x").unwrap();

    let first = parse(&source, &output, &[]);
    assert_eq!(first.status.code(), Some(1));
    let results = lines(&first);
    assert_eq!(results.len(), 4);
    assert_eq!(results.iter().filter(|r| r["error"].is_string()).count(), 1);
    let read = |name: &str| fs::read_to_string(output.join(name)).unwrap();
    assert_eq!(
        read("lease.html.md"),
        "# Lease\n\nRent is **due** monthly.\n"
    );
    assert_eq!(read("lease.rtf.md"), "Rent is **due** monthly.\n");
    assert_eq!(
        read("sub/lease.md"),
        "| Unit | Rent |\n| --- | --- |\n| 1A | 900 |\n"
    );
    assert!(output.join("sub/lease.layout.json").is_file());

    fs::write(source.join("lease.html"), page.replace("monthly", "weekly")).unwrap();
    let second = lines(&parse(&source, &output, &[]));
    let kept = second.iter().filter(|r| r["already_parsed"] == true);
    assert_eq!(kept.count(), 2);
    assert!(read("lease.html.md").contains("monthly"));
    assert!(second.iter().any(|r| {
        r["error"]
            .as_str()
            .is_some_and(|error| error.contains("already contains a different result"))
    }));

    parse(&source, &output, &["--replace"]);
    assert!(read("lease.html.md").contains("weekly"));
    let left = fs::read_dir(&output).unwrap().flatten();
    assert!(
        !left
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .any(|name| name.starts_with(".librarian-parse-"))
    );
}

#[test]
fn attached_files_are_saved_parsed_reused_and_kept_from_conflicts() {
    let home = tempfile::tempdir().unwrap();
    let (source, output) = (home.path().join("in"), home.path().join("out"));
    fs::create_dir_all(&source).unwrap();
    let mail = "From: a@example.com\r\nSubject: Rent\r\nMIME-Version: 1.0\r\n\
        Content-Type: multipart/mixed; boundary=x\r\n\r\n--x\r\n\
        Content-Type: text/plain\r\n\r\nThe roll is attached.\r\n--x\r\n\
        Content-Type: text/csv\r\n\
        Content-Disposition: attachment; filename=\"roll.csv\"\r\n\r\n\
        Unit,Rent\r\n1A,900\r\n--x--\r\n";
    fs::write(source.join("letter.eml"), mail).unwrap();
    let saved = output.join("letter.attachments/roll.csv");
    let read = |name: &str| fs::read_to_string(output.join(name)).unwrap();

    let first = parse(&source, &output, &["--attachments"]);
    assert!(first.status.success(), "{first:?}");
    assert_eq!(lines(&first).len(), 2);
    assert!(read("letter.md").contains("(letter.attachments/roll.csv)"));
    assert!(read("letter.attachments/roll.csv.md").contains("| 1A | 900 |"));

    let again = lines(&parse(&source, &output, &["--attachments"]));
    assert!(
        again.iter().all(|r| r["already_parsed"] == true),
        "{again:?}"
    );

    // A saved file that somebody changed is evidence and is not overwritten.
    fs::write(&saved, "Unit,Rent\n1A,950\n").unwrap();
    let changed = parse(&source, &output, &["--attachments"]);
    assert_eq!(changed.status.code(), Some(1));
    assert!(fs::read_to_string(&saved).unwrap().contains("950"));
    let replaced = parse(&source, &output, &["--attachments", "--replace"]);
    assert!(replaced.status.success(), "{replaced:?}");
    assert!(fs::read_to_string(&saved).unwrap().contains("900"));

    fs::remove_file(&saved).unwrap();
    let mended = parse(&source, &output, &["--attachments"]);
    assert!(mended.status.success(), "{mended:?}");
    assert!(saved.is_file());
    let left = fs::read_dir(&output).unwrap().flatten();
    assert!(
        !left
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .any(|name| name.starts_with(".librarian-parse-"))
    );
}
