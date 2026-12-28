# Reproduction and safeguards

Use an external private work folder. Set E to the absolute path of this review directory and REPO to the checkout. Keep the source documents, answers, models, generated pages, per-item comparisons and candidate outputs in the private folder. The acceptance sources have been used. Do not train on their labels and then claim fresh performance.

## Inputs

The reference environment used Python 3.12, ReportLab 4.4.10, PyMuPDF 1.26.6, Poppler 25.03, Rust 1.96.0, the staged CPU engines and Linux x86_64. The three collection scripts require curl. Run outside the repository. The budget and issuer samples deliberately cover statements with repeated years, note columns and wrapped names. Review the methods and public URLs in each cohort folder before fetching.

```sh
cd "$WORK"
python3 "$E/court/rehydrate.py" court
python3 "$E/official/rehydrate.py" official
python3 "$E/finance/rehydrate.py" finance
# Transcribe the image-only block using the prompt from the preceding command.
python3 "$E/finance/rehydrate.py" finance --scan "$WORK/scan.json"
python3 "$E/paired/ledger_pilot.py" generate paired/corpus
python3 "$E/test_score.py"
python3 "$E/slices.py" court official finance
python3 "$E/glyph_test.py"
```

The scientific cohort is private. Reproduce it locally with the original two papers in papers/pdfs and the separate locked papers/truth.json. A replacement diagnostic can use a UTF-8 array of objects with keys id (PDF stem), family, page (one based) and rows (arrays containing a printed row label and the target values as strings in order). Omit references to papers, slicepapers and rasterpapers for a public run. After adding papers run slices.py papers. The image-only controls use 160 dpi grayscale pages saved as fresh PDFs. raster_subset.py selects the first annotated page of each of the first two sorted document IDs in court, official and papers for the six-page budgeted diagnostic. The derivatives stay grouped with their sources. Rebuild from fresh scratch if changing inputs.

## Executables

Use separate trees per revision, cargo build --release --locked -p librarian-cli, and copy the executables to bin/REV in WORK. Install the same trusted local engine bundle in WORK/lib/engines. Export PDFIUM as the absolute path to its libpdfium.so. No provider or account is needed. The launcher restricts PATH and uses one file worker. A failed run retains its receipt. Investigate failures before scoring. Each destination is single use. Use a new private folder for a rerun.

The primary executable pair was already available and its SHA-256 matched the receipts. The two Rust checks for the source at 9c409af and the Unicode candidate used matching cached release dependencies, direct rustc, opt-level 0 for project code, disabled debug assertions and overflow checks. The early source comparison compiled the historical core layout modules and used the same reconstruction and rendering functions with an identical positioned page stream. replay.rs is the Cargo example version of that driver. The layout comparison isolates reconstruction. It excludes native extraction differences between historic releases.

```sh
mkdir -p results
for r in 005f9d4 894abf5; do
  python3 "$E/launch.py" "$r" fast paired court official finance papers
  python3 "$E/paired/ledger_pilot.py" score paired/corpus "out/$r-fast/paired" --versus out/005f9d4-fast/paired > "results/$r-fast.json"
  python3 "$E/paired/score_records.py" paired/corpus "bin/$r" "out/$r-fast/paired" > "results/$r-default.json"
  python3 "$E/paired/score_records.py" paired/corpus "bin/$r" "out/$r-fast/paired" --check-bands > "results/$r-bands.json"
done
for mode in fast select layout standard; do
  python3 "$E/launch.py" 894abf5 "$mode" slicecourt sliceofficial slicefinance slicepapers
done
python3 "$E/raster_subset.py"
for mode in select layout; do
  python3 "$E/launch.py" 894abf5 "$mode" rastercourt rasterofficial rasterpapers
done
sh "$E/run_replay.sh" "$REPO" "$WORK" 24a91c8 e706772 240a0e8 894abf5
for r in 9c409af fixed; do
  python3 "$E/launch.py" "$r" fast glyphs papers slicecourt sliceofficial slicefinance slicepapers paired court official finance
  python3 "$E/glyph_test.py" "out/$r-fast/glyphs"
done
python3 "$E/score.py" reference 005f9d4-fast 894abf5-fast 894abf5-select 894abf5-layout 894abf5-standard 9c409af-fast fixed-fast
python3 "$E/tabulate.py" > results/pilot.json
python3 "$E/falsify.py" > results/negative.json
```

Use the selected document PDFs as the source for Poppler and PyMuPDF. Tools may report a font warning for scientific inputs. The optional probe_math.py takes the PDFium library path followed by one PDF. Inspect results with any layout and recovery warnings before reuse. JSON aggregate counts refer to each named cohort. Replay targets use the media, drawings, rules and words saved with --words. Additional full-document replays can use the same command as the slice replay on the matching public cohort directories.

## Limits on inference

The date, span and heading changes in the financial pair were evaluated together. Full historical benchmark re-scoring, individual switch ablations, hardware profiling on the Mac, alternate OCR providers, SEC data reuse and a two-document-per-publisher acceptance test remain separate work. The private documents and the licensed model weights are excluded. No historical score is counted toward this sample.

The two source builds were also run on the full public documents. In the public trial, remove the papers and slicepapers arguments from launch.py and rasterpapers from the raster call. The public branch includes no contributed PDFs or private answer keys.

```sh
python3 "$E/verify_patch.py" > results/patch.json
python3 "$E/audit_papers.py"
```

The last command requires the private paper annotations and papers/scopes.json. That file is a list parallel to the paper pages. Each entry has ranges containing the exclusive end row, minimum and maximum normalized vertical table center, and optional errata containing zero-based row and value column, original and corrected value. These annotations were made after observing failures. The script reports the original check, the corrected key alone and the manually constrained table region. No information from it enters the parser.

The tested PDFium shared library SHA-256 was 7670b3c597b02dfa3f98b23b49c3bb52536312f1ea686b739321731b6011f5a9. Local source builds used project codegen units 32 for 9c409af and 8 for the Unicode change. Production validation should build both normally from the same toolchain. The 894abf5 layout replay reproduced the primary associations of that executable on these targets. Receipt memory is a host process reading, not a combined process tree.
