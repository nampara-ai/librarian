# Kepler and Brunel, one pipeline under controlled conditions

[Brunel's grouped-table change](https://github.com/nampara-ai/librarian/commit/9f46974688e91df9c73b4c7a87b23127f45dc417) recovers parent spans by combining plausible divider locations across rows. It requires enough consistent numeric observations. We tested how a bad native map affects each stage.

## Frozen secondary test

An independent preparer generated [four additional layouts](blind/README.md) after the first examples below. Each clean, shifted pair had identical rasters in both MuPDF and Poppler. The requested challenge included grouped headings, horizontal rules, sparse values and a single consistent shift of digits into letters for each font. The test is synthetic. We knew what the mechanisms were expected to do. The preparer had no access to the algorithm or the first results.

[Both layout revisions](blind/scores.json) scored 133/133 with clean maps, 0/133 with shifted maps and 50/133 after applying complete, source-matching words in private scratch. Neither revision produced a fully correct grid on the last arm. The independent cases showed no measurable incremental benefit from Brunel's patch. Their clean headers already worked on the parent. The four clean controls had zero flags.

The [frozen rule](PLAN.md) rejected a word if the complete sequence of raw characters did not match the ordered reports. This left 409 glyph proposals unused, including all 330 in the decimal tables. Two counts-only designs recovered 31/45 and 19/33. The rule never consults gold labels. It copies no characters from the clean layouts.

**After scoring** we tested preserving periods and commas that the generator had left unchanged. The [diagnostic result](blind/punctuation.json) was 105/133 associated, two exact grids and all 13 blanks preserved on both revisions. The 55 additional matches came from the two decimal designs. The remaining 28 cells still contained letters. This assumes intact separator metadata, which fails on the real financial development pages. Keep this result separate from the frozen score.

## First targeted examples

After inspecting Brunel's test, we authored three sparse schedules with 2+2, 2+3 and 3+2 value columns under centered parent titles, one blank in each row and 88 four-digit values in total. The clean and shifted versions had identical 144 dpi MuPDF rasters. PDFium extracted the shifted amounts as letters. The audit flagged all 352 changed digits and none on the clean controls.

In the [initial replay](targeted.json), the parent had 0/88 strict associations even with clean values because it lost the required group structure. Brunel matched 88/88 on clean layouts, 0/88 on altered layouts and 88/88 when we copied the complete suggestions into scratch. All 24 blanks survived on the last arm. This is an example of the mechanisms working together under specific conditions. It demonstrates why a detector can matter before table reconstruction. The independent trial limits how widely that benefit can be claimed.

In these metrics, an association requires the expected parent title and span starting at the right column, leaf label, row label and exact amount. A nonempty mismatch at a named position with valid headings increments `wrong_amount`, including a residual string of letters. Incomplete tables and absent rows lose credit. Exact grids also require all blank positions, table dimensions and heading text. The checker consumes the JSON table, including explicit spans.

See also the [independent regression replay](brunel/brunel.md) and [supplement](brunel/supplement.md). All 1,368 stored page projections retained the same Markdown. The sole reconstructed-document change involved table metadata in a paper.

## Reproduce

Use an empty scratch directory with Python, PyMuPDF and Poppler as in the [preparation notes](../RUN.md). Export V, LIB, PDFIUM and EXPANDED. Build PARENT and BRUNEL as absolute paths to the [layout replay](../../replay.rs) at 2ea807b and 9f46974. The scratch copies are synthetic experiment inputs with original source hashes retained. They must stay outside the product and any customer's library.

```sh
set -eu
mkdir targeted
(cd targeted && python3 -B "$V/groups/paired.py")
python3 -B "$V/groups/blind/generate.py" blind
cmp blind/truth.json "$V/groups/blind/truth.json"
for trial in targeted blind; do
    (
        cd "$trial"
        "$EXPANDED" --library "$LIB" parse pdfs -o parse --create-output --words --json --furniture --page-markers --jobs 1 --pdfium "$PDFIUM"
        python3 -B "$V/run.py" "$EXPANDED" pdfs audit --shifted
        python3 -B "$V/groups/replay_groups.py" parse "$PARENT" "$BRUNEL" > scores.json
    )
done
cmp targeted/scores.json "$V/groups/targeted.json"
cmp blind/scores.json "$V/groups/blind/scores.json"
(cd blind && python3 -B "$V/groups/punctuation.py" parse "$PARENT" "$BRUNEL" > punctuation.json)
cmp blind/punctuation.json "$V/groups/blind/punctuation.json"
```
