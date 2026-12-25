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
