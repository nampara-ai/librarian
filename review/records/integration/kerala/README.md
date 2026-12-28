# Grouped-column transfer check

One prospective page, selected by visual inspection of public sources for enclosed rules, two three-column groups and a complete table of numeric records. The source is the [Kerala Directorate of General Education, Special School 2025-26, PDF page 38](https://education.kerala.gov.in/wp-content/uploads/2026/11/special-school-report-04112026.pdf#page=38). The adjacent chart remains on the page. This purposive example establishes a specific failure shared by both frozen builds. It supplies no estimate of population accuracy.

Both produced the same table, 17 rows by 8 columns with 120 cells. The source has 16 rows by 8 columns with 121 distinct printed cells. The four labels in the upper band collapsed into one two-row, eight-column heading. The following six labels became body cells. Both builds scored 0/2 parent groups, 0/2 vertically spanning stubs and 0/6 leaf headers. Both accounted for all 127 page words without duplication.

The denominator is 121 physical cells. Each is counted once, including a merged cell. There are ten header cells, 13 district rows of eight cells, and seven cells in the total row. Exact agreement requires the zero-based row and column, both spans, header flag and whitespace-normalized text. Both builds matched 4/121, including four coincidentally matching numbers at the shifted positions. The other 116 emitted cells failed the exact check. Extra predictions are recorded separately.

After scoring, a diagnostic checked the observed displacement. All 111 body and total cells matched one row later with the original columns, spans, header state and text. This explains the low exact count. The original score stands. The missing group associations remain consequential for downstream interpretation.

## Evidence and replay

The original local lock was recorded at 2026-12-27T23:48:39Z. The baseline and candidate each ran once at 23:48:45Z on Linux logical CPU 8 using one job and the same PDFium. Both used native text. Each used zero model calls, zero OCR pages and zero structure pages.

The original-lock.sha256 file preserves the original private run manifest. Its digests refer to the original paths, including the private manual transcription, private scorer and private launcher. The public replay reads selectable source words within fixed hand-specified cell rectangles. It reproduces the exact pre-run reference file hash. The full PDF, extracted page, reference text, layouts and detailed mismatches stay local. Both private score payload hashes in results.json were independently reproduced by this replay script against the saved layouts. The post-run diagnostic has its own field. Layout file hashes can depend on local paths.

Use Python 3.12, PyMuPDF 1.26.6, curl, Linux taskset, the two release binaries and the pinned PDFium library. The original executable digests appear in original-lock.sha256. Rebuilds can differ. The replay records supplied binary hashes and requires the pinned PDFium. Run the following from this directory, supplying absolute paths to the binaries. Use a disposable directory outside the repository.

```sh
scripts=$PWD
work=$(mktemp -d)
cd "$work"
curl --fail --location --proto '=https' --proto-redir '=https' \
  -o kerala.pdf https://education.kerala.gov.in/wp-content/uploads/2026/11/special-school-report-04112026.pdf
bash "$scripts/replay.sh" /path/to/rootplus /path/to/candidate /path/to/libpdfium.so
cat replay-results.json
```

The preparation step checks the publication, extracted PDF and reference digest. It also compares the complete source page and extraction as 144 DPI RGB images. The scored table is the one with greatest overlap covering at least half the printed frame. An absent table earns zero matches. Source coordinates and reference text stay outside parser decisions.
