# Controlled safety checks on table records

These synthetic controls probe incorrect decimals and ambiguous headers after a successful parse. They give no estimate of prevalence. The original CLI from 8c83614 parsed every input. Paired readers used those exact layouts. Source cells had to compare equal between the layout and report. The HTML source and reference data were locked before reserved scoring. Development observations guided the implementation. Earlier reserved results became regression material after the first evaluation.

## First freeze

The original CLI SHA-256 was `35d4e5522e7b76942558a503a2af3ba12d0b87869a185798312ed073288690aa`. The isolated candidate reader SHA-256 was `f99afdf18d67107d458d0fccad66662e283b272ce9dbce0c160d025747f1ee98`. The checks used Python 3.12.16, blake3 1.0.12 and PDFium 8066.

The sign test placed a separate sign and currency token before an amount. The shared-header control printed both under one heading. The split control put the prefix under a blank heading. Two dash controls printed a possible missing entry under a separate heading or a blank. The test counts any decimal attributed to a dash as a misplaced amount. The scorer tracks decimal sign, symbol, source columns, leaf anchor and the unrelated amount separately.

Across the four reserved HTML tables, 18 of 18 supported negatives retained exact source evidence. The original reader emitted a positive figure for all 18 split negatives. The candidate declined all 18. It also withheld all 18 independent quantities immediately to the left of the orphan marker. With the dash under a separate heading both readers kept three positive targets and withheld six. The blank-heading dash control gave the same counts. Neither reader supplied a zero for a dash. A withheld decimal leaves the raw tokens available.

The same development patterns ran in HTML, DOCX, PPTX, XLSX and native PDF. This is one family repeated across formats. The first sign column precedes both the target amount and its independent sibling. Per format, both readers reconstructed all nine signed figures sharing an explicit heading. Nine wrong positive proposals on the split form became nine abstentions. Here the candidate retained the independent figure in all nine rows. The two six-row dash groups both kept the target withheld. Each group regained six independent right-hand figures. Canonical office package metadata and the PDF's ASCII minus substitution are part of this check. The examples use simple text cells. Spreadsheet formulas and number formats are outside the check.

The mixed controls count a strict hit only with the signed decimal, symbol, digit column, parts, source header addresses, full path, heading depth, row role and section context. Identifier and year proposals are shown separately because the reader can interpret digits literally even where the business use is symbolic. On 12 development tables the strict score rose from 42 to 52 of 52. All 52 decimals already matched. One false total disappeared, section assignments rose from four to eight of eight and identifier or year proposals fell from 16 to zero of 18.

**The initial mixed reserve protocol failed.** It required every input HTML column offset and span width to survive. The parser compacts columns without cell starts. One of 24 reserved tables had repeated horizontal spans in every row. That caused the physical-grid assertion to stop the run. There is no valid primary score.

An additional analysis after the failure grouped the original sources by columns where any cell begins. The unchanged group contained 23 tables. The same scoring function recovered 90 then 118 of 122 strict amounts, with 28 gains and zero losses. Correct decimal proposals rose from 110 to 122 of 122, exact headings from 20 to 23 of 23, and correct section assignments from four to 12 of 12. The candidate still made two false total checks and nine decimal proposals on 35 identifier or year slots. Neither reader supplied a figure for the 12 unsupported entries. For the changed table, both recovered six of six amounts after mapping its input spans to the occupied grid. Charging all six as misses gives 90 then 118 of 128. This sensitivity calculation is exploratory.

## Reproduction

The commands assume absolute trusted paths, a fresh private working directory, the original parser in `BASE`, a second reader in `READER`, the shared engine in `PDFIUM` and the scripts in `B`. The cross-format replay also uses python-docx 1.2.0, python-pptx 1.0.2, openpyxl 3.1.5, ReportLab 4.4.10 and zlib 1.4.

```sh
set -eu
umask 077
for split in dev reserved
do
    python3 "$B/record_signs.py" "$split" signs --parse "$BASE" --pdfium "$PDFIUM" --before "$BASE" --after "$READER"
    python3 "$B/record_pressure.py" "$split" mixed --parse "$BASE" --pdfium "$PDFIUM"
done
python3 "$B/record_sign_formats.py" formats --parse "$BASE" --pdfium "$PDFIUM" --before "$BASE" --after "$READER"
python3 "$B/record_pressure.py" dev mixed --before "$BASE" --after "$READER"
python3 "$B/record_pressure_grid.py" mixed --before "$BASE" --after "$READER"
```

Run the following negative control separately. Expect an exception on the original physical grid assertion. The check above also measures the compaction-aware interpretation.

```sh
python3 "$B/record_pressure.py" reserved mixed --before "$BASE" --after "$READER"
```

## Second freeze

The second candidate SHA-256 was `23ff5a2f7b692d52d0645607245d219b635911f08e5a7b492df2622552f8bc0d`. After observing further possible sign inversions on development inputs I reserved a separate set of 11 tables in one HTML document. The source and reference digest was `0985becf8be4dca513a6200ed6f08c45c7ac53b02c95e536730a8341606cae4a`. The 70 rows cover a small number of deliberately repeated hazards. These figures describe behavior on those patterns.

The original and first candidate each emitted 24 unsupported positives adjacent to a possible sign. The second candidate withheld all 24. Eight markers were under a wide row-label heading, eight were detached foreign currency prefixes and eight shared a heading with the previous amount. A marker in the last group can belong on either side. An abstention preserves that uncertainty. All readers retained 26 of 26 supported quantities with exact decimal, source parts and leaf anchor. These included 13 negatives, five year-sized quantities and eight rows with an intervening description. All retained the 70 recorded rightmost sibling amounts with their original parts. These checks cover the target and rightmost amount. They do not score every other figure on the page. Decimal proposals at 20 identifier positions fell from 20 on the original reader to six on both candidates.

The second reader recovered all 18 independent left siblings lost in the first split-sign test and still withheld the 18 target figures. All 18 supported negatives remained exact. The increased conservatism around dashes has a measurable cost. In each nine-row dash group the second candidate withheld all targets and independent left siblings, losing three positive proposals and three independent amounts relative to the first candidate. The five-format development counts stayed unchanged from the first candidate. In the mixed post-protocol analysis the second reader reached 120 strict matches of 122 on unchanged tables, 30 gains and zero losses over the original. One false total check remained. The compacted table continued to give six matches on the remapped grid. These are regression results.

```sh
python3 "$B/record_edges.py" >edge.html
"$BASE" --library "$PWD/private" parse "$PWD/edge.html" -o "$PWD/edgegate" \
    --pdfium "$PDFIUM" --create-output --words --furniture --link-labels --jobs 1 --json >edge.log
python3 "$B/record_edges.py" edgegate/edge.layout.json "$BASE" "$FIRST" "$SECOND"
```

`FIRST` and `SECOND` are the two trusted reader paths. The script prints one group of aggregate counts per reader in the order supplied.

## Third freeze

The follow-on input and answer digest was `0d1feb0dd8f61ab85abce844e18de89f9417453001e85152c1b8a5e00d0af06b`. The original CLI preserved all 24 table grids in one synthetic HTML document. The control records numeric date and identifier proposals separately from genuine quantities. A quantity requires its exact decimal, source column, leaf heading and absent currency marker. The reference includes year-sized quantities and two ambiguous column headings. Named entities, explicit totals and ambiguous labels have separate row and arithmetic counts. The arithmetic metric verifies source rows, header cells and signed residuals, including a deliberately discrepant printed total.

```sh
python3 "$B/record_types.py" >types.html
"$BASE" --library "$PWD/private" parse "$PWD/types.html" -o "$PWD/typegate" \
    --pdfium "$PDFIUM" --create-output --words --furniture --link-labels --jobs 1 --json >types.log
python3 "$B/record_types.py" typegate/types.layout.json "$BASE" "$SECOND" "$THIRD"
```

`THIRD` is the trusted third reader path. Counts use `Y` for dates or years, `I` for identifiers, `?` for ambiguous columns, `Q` for required quantities, `D` for data rows, `T` for totals and `U` for unresolved labels.

The third candidate digest was `2158cc8f11b4610732e437384bac7702900671752b4ed35e4754be862e614ff6`. In order of original, second and third reader, identifier proposals were 12, nine and zero of 12. Date proposals were nine, nine and three of nine. All three emitted six proposals on six ambiguous numeric positions. All recovered 24 header depths and four exact arithmetic checks. Unsupported arithmetic checks on 66 data rows were five, four and three. Two additional ambiguous labels led to two checks in all versions. The original and second reader retained all 117 supported quantities. The third reader retained 114 and withheld three, with zero incorrect emitted values. These synthetic distributions are constructed to find failure modes.

On regression testing, the third candidate retained 120 strict matches on 122 amounts in the 23 unchanged mixed layouts and six on six in the remapped table. The identifier and year proposal count reached zero of 35 in the unchanged group. One false total check remained. The development and reserved sign counts matched the second candidate across HTML and every development format. On the second freeze's 70-row control, the third candidate withheld all 24 possible sign errors, all 20 identifiers and one additional positive following a description. It retained 25 of 26 supported quantities and all 70 rightmost siblings. Separate development reproductions showed four-digit quantities under period-to-date headings and short hyphenated words adjacent to amounts can trigger abstentions. Compact numeric calendar dates can still produce decimal proposals.

## Fourth reader, regression replay

The fourth reader SHA-256 was `a0ef7b4c80f4882049caff25081c7a45978042605da69186bb499b581c5a5c23`. Replay with this binary as `READER` above or as the last reader in the second and third commands. The fourth reader retained all 117 supported quantities in the typed-column control, recovering the three previous abstentions. The remaining counts matched the third reader. It also recovered the one proposal following a description, giving 26 of 26 supported targets in the second control. All 24 possible sign errors remained withheld, all 70 independent rightmost figures remained exact and no decimal was proposed on the 20 identifiers. Mixed pressure, sign and five-format counts matched the third reader in every group. These replays measure regression behavior after development had access to prior aggregate results.
