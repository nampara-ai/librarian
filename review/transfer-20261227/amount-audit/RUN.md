# Reproduce the accounting audit

Use Linux x86-64 with the pinned PDFium and fonts for comparable pixels. Read the preparation notes for [wave one](public/README.md), [wave two](second/public/README.md), [wave three](third/public/README.md), [unmodified controls](untouched/README.md) and the three [first](synthetic/README.md), [second](second/synthetic/README.md) and [third](third/synthetic/README.md) generators. The last public preparation writes two proofs. A color profile omitted during page isolation affected the comparison with the full source on one report. Both isolated variants were identical in each renderer. The extra source comparison disables color management on all pages.

## Local tools

The run used Python 3.12, PyMuPDF 1.26.6, fontTools 4.61.1 and curl with Poppler pdftoppm 26.05.0 and pdftotext 25.03.0. Use Python without optimization. Set E to the absolute path of this directory and DATA to a scratch directory outside the repository. Prepare public PDFs with the scripts below or populate their caches first. Only the acquisition step uses the network. Check publisher rights before distributing full documents.

```sh
set -eu
export PYTHONDONTWRITEBYTECODE=1
export FIRST="$DATA/public1" NEXT="$DATA/public2" FINAL="$DATA/public3"
export FAKES="$DATA/set1" EXTRA="$DATA/set2" LAST="$DATA/set3" CONTROL="$DATA/control"
python3 "$E/public/prepare.py" "$FIRST"
python3 "$E/second/public/prepare.py" "$NEXT"
python3 "$E/third/public/prepare.py" "$FINAL"
cmp "$E/public/proof.json" "$FIRST/proof.json"
cmp "$E/second/public/proof.json" "$NEXT/proof.json"
cmp "$E/third/public/proof.json" "$FINAL/proof.json"
cmp "$E/third/public/proof-color.json" "$FINAL/proof-color.json"
mkdir -p "$CONTROL"
(cd "$CONTROL" && python3 "$E/untouched/prepare.py")
generate_set() {
    python3 "$1/generate.py" "$E/../digit-audit/synthetic/generate.py" "$2"
    python3 "$1/verify.py" "$2"
    cmp "$1/truth.json" "$2/truth.json"
    cmp "$1/proof.json" "$2/proof.json"
}
generate_set "$E/synthetic" "$FAKES"
generate_set "$E/second/synthetic" "$EXTRA"
generate_set "$E/third/synthetic" "$LAST"
```

## Run from an empty working directory

Set BASE and BIN to absolute baseline and candidate CLI paths, LIB to an isolated local library and PDFIUM to the local shared object. Use the same environment for both. Use the repository's ordinary Rust build for each revision. Our Linux measurement used rustc 1.96.0 against cached dependencies and unchanged core and app libraries. The native library and CLI were compiled directly with eight code generation units and optimization level zero. No whole-workspace Cargo or macOS claim is made. A help paragraph moved between the second native build and its CLI link. There was no change to the audit code.

```sh
(cd "$E" && python3 -B -m unittest -q test_score test_bounds)
mkdir "$DATA/measurement"
cd "$DATA/measurement"
sh "$E/reproduce.sh"
```

For the initial build unset NEXT and FINAL. For the second build unset FINAL. The shell script runs the same commands as the measured batches and standardizes directory names. The first measurement used b5c703e and 0fae55b, the second used b5c703e and the reader at 2a1b7c7, and the last used b5c703e and 6b53850. The scorer checks the locked hashes, exact inventories, and original and proposed spellings. The command harness verifies page and finding totals plus unique changes. The comparison covers Markdown bytes, document, pages, outline and fonts. It excludes timings and other run metadata.

* PDFium SHA-256 `7670b3c597b02dfa3f98b23b49c3bb52536312f1ea686b739321731b6011f5a9`
* Baseline binary `45f832b346b00e42e562eb24b9a058d549d8d66071e5055ac6d6945817b3d488`
* First binary `4a90e6f7a8d2826ba1997047e023b4aeb2360db5ec354080597ce054ca6e569c`
* Second binary `a437e56bd24545917dfcdefe3e23383333868087718c904f573629361c1a877e`
* Last binary `8f0ec7ac000f3cb276f10b5793f81fb957dbedff4fafe7fc42cb816599845167`

## Artifacts

The first public and synthetic results live in results/. The second build's replay of wave one is in replay/ and its transfer result is in second/results/. The final build outputs are in final/ with subdirectories first, second and third. All folders use the same arm labels. The table lists the files under the corresponding measurement directory.

| Run file | Content |
| --- | --- |
| scores.json | Totals by test arm, publisher or design and mapping mode. Absent counter keys represent zero. |
| work.json | Page coverage, proposed runs, outside alerts and skips by document. |
| signoriginal.json | Ordinary amount audit on clean public pages. |
| signaltered.json | Ordinary amount audit on intervened public pages. |
| signblind.json | Ordinary amount audit on generated pages. |
| shifted.json | Shifted amount audit on every generated page. |
| bounds.json | Retrospective filter using known rectangles and margin pixels. |
| automatic.json | Retrospective filter using Fast cells, raw spelling agreement and margin pixels. |
| centers.json | Retrospective filter using Fast cells, raw spelling agreement and change centers. |

Each cell row is [PDF stem, zero-based target index, outcome, Fast reading, list of source and proposal pairs]. Character and word centers use top-left PDF points. A clean alert can arise on a locally intact cell next to a changed neighbor. Empty proposals on damaged cells are misses. A source mismatch or a conflicting, partial, multiple, out-of-bounds or incorrect suggestion counts as an error. Whitespace and U+2212 normalization apply throughout. Fast word matching concatenates nonhidden, nonexcluded words with centers inside the reference box, sorted horizontally. Audit matching uses the proposal center and checks that each changed character center lies in the same rectangle. Outside findings never earn credit. Inspect the image before using any amount.

Optional development runs use the earlier digit-audit inputs and the isolated page 19 of s050. Run the ten previous financial pages through run.py with --shifted and s050 through --private-use. Put all eleven JSON files in one folder. Run `python3 -B "$E/development.py" "$FINANCIAL_TABLES" "$FOLDER"` for proposal-only diagnostics. There is no independent raw map for these naturally broken sources.
