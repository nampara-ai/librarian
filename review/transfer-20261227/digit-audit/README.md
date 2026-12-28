# Offline checks for printed digits

The `audit-digits` command compares a PDF's native characters with its visible ink. Findings give a page, character index, top-left point coordinates, bounding box, raw character, proposed digit and support count. The output is review evidence. The command writes JSON to standard output and leaves the PDF, default parser, layout, Markdown and financial records alone.

```sh
librarian --library "$LIB" audit-digits report.pdf --pdfium "$PDFIUM"
librarian --library "$LIB" audit-digits report.pdf --pdfium "$PDFIUM" --private-use --page 9
librarian --library "$LIB" audit-digits report.pdf --pdfium "$PDFIUM" --shifted
```

Run one mode per invocation. Page numbers start at 1. Read the coverage for every page. A page can have no text layer, no legible samples, a skip reason, or insufficient corroboration. An empty list cannot certify the page. On large reports start with the suspect page.

## Native shape check

The grid compares shapes after rescaling. Its width calculation uses the printed ink of each reference face. The default reader also checks the ink and tight glyph box at their original aspect ratios. It withholds a digit conflict when each ratio fits a reference for the original digit within a factor of 1.5 and neither fits any face for the proposed digit within that factor. Repeated pixels in the same face can repeat the same normalization error. Withheld comparisons stay in the count used to judge support and cast no vote. The decisive count describes grid comparisons before this check. The shifted, private-use, amount and cell readers keep their existing evidence rules. Historical results below belong to their recorded revisions.

## What broke on Galileo's financial pages

In some subset fonts, printed decimal digits appear in order at shifted character codes. For example the same font can report punctuation for several digits and a plausible wrong number for the rest. The shifted mode checks visible graphic ASCII. A candidate base is the reported character code minus the visually recognized digit value. It needs four distinct values, two of them repeated. A second qualifying base in the same page and font disqualifies the run. The checker requires each reported glyph to pass the visual test on its own. It never fills an unseen position using the inferred offset.

The [seven additional pages](subset/README.md) came from the already exposed financial development group. A separate reviewer transcribed 56 cells from renderings without seeing predictions. The native Fast parser had 36 unreadable and 20 malformed cells. At the final revision the ordinary audit alone supplied two complete digit strings. Shifted mode placed a flag in all 56 cells and supplied **52 complete digit strings**. Four incomplete strings came from the same page. On the earlier three named development pages, shifted mode had 41 of 42 cells with flags and 27 complete strings. Each comparison concatenates proposals in a known rectangle. It gives no credit for row labels, period alignment, grouping marks or signs.

Across the [165 financial development pages](../font-mapping/development/DEV.md), shifted mode flagged all 24 pages classified as high control and raised 9,342 flags there. It raised no flags in the other categories. Twelve rotated pages were skipped. This screen measures which pages attract attention. Only a small subset of the individual glyphs received independent labels.

**Preserve the sign uncertainty.** Nine of eleven parenthesized cells in the additional group had every numeral proposed correctly. None of the eleven native readings retained both outer parentheses. One of 23 cells with a printed grouping comma had any comma in native text. Automatic replacement could silently turn an expense into income. The [full counts](results/expanded/subset.json) separate those facts. A reviewer needs the original crop, the proposed digits and the surrounding row and column headers.

## Transfer results

These are controlled interventions. Each altered copy preserved the rendered page. The scorers align suggestions to authored positions or fixed visual windows and retain clean controls. The original and altered variants reuse amounts and pages. These rates describe these panels. Natural prevalence, full-document precision, table construction and unattended financial accuracy remain unmeasured.

* [Four public pages](public/README.md) from four publishers had 96 independently read signed amounts. All 96 originals matched at baseline and the clean pages had zero flags. Swapping two digit destinations damaged 67 cells. The audit correctly proposed all 99 affected digits. Replacing all ten destinations damaged all 96 cells. The audit flagged all 96, correctly proposed 550 of 587 affected digits and supplied complete numeral strings for 73. The [whole-page check](results/expanded/whole.json) also compared with MuPDF reading the original pages. It agreed on all 1,980 suggestions across 2,080 altered positions, including the visually labelled ones. This second check uses an extractor as its reference.
* [Embedded TrueType trial](synthetic/README.md) used three layouts with four maps each. The expanded version flagged all 133 damaged placements and made 536 correct proposals for 564 damaged digits. They would restore 113 of those amounts if applied. There were zero flags on 740 sound digits. Default parsing stayed at 107 of 240 exact. The hypothetical total is 220.
* [Private-use trial](private/README.md) used eight files with 64 source amounts repeated across four variants. The expanded version reached 157 of 165 damaged placements, with 657 correct suggestions on 754 private-use digits. No sound digit or private-use letter was flagged. The hypothetical total is 204 of 256 including 91 intact amounts. The earlier eight-face version reached 159 placements, 690 digits and 222 hypothetical matches. This regression costs 33 digit suggestions and 18 complete amounts. We kept one reference sheet and the original margins across the modes and retained the negative result.
* [Shifted trial](shifted/README.md) used two new templates and five maps each. The dedicated mode reached all 145 affected amounts with consistent shifts and made 833 correct suggestions out of 880 altered digits there. It supplied every required proposal on 115 of those amounts. The scattered maps produced zero detections for 58 damaged amounts containing 349 altered digits. Across the full panel there were zero flags on the intact digits, symbols or labels.

For the public and first TrueType interventions together, 296 of 296 damaged amount placements contained a correctly flagged digit. The final version correctly proposed 1,185 of 1,250 wrong digits and supplied complete numeral strings for 253 of 296 damaged placements. The two trials share seven underlying layouts. The synthetic private-use, shifted, and standard-face challenges have separate denominators.

## Finance Bro's counterexample

[Finance Bro's independent audit](https://github.com/nampara-ai/librarian/blob/8428fae2cd43ce8bdddfa603d129646879c63d63/review/records/rules/FONTS.md) found 100 false alarms in a fare statement repeated across five encodings. We reproduced his counters on d37c9a4. A repeated misreading of Courier Bold Oblique 1 as 2 caused all 100 alarms and affected 44 clean amounts. Completing the standard Latin reference set cleared those alarms and increased correct proposals from 486 to 597 of 597. The fare sample became a development case.

An independent [crossover](crossover/README.md) then varied the twelve standard Latin faces at three sizes with the same ten amounts, clean and deliberately altered. The eight-face sheet misread 32 sound digits across the pair, all in Courier Bold Oblique, and correctly proposed 784 of 864 wrong digits. The twelve-face sheet had zero false alarms, 863 correct proposals, and one miss in 9-point Courier. Complete support rose from 254 to 323 of 324 affected amount placements. The repeated strings and point sizes are correlated. Read the [first](results/cross-before.json) and [expanded](results/cross-after.json) scores by face and size.

A separate error persists on the development pages with stems `ppt` and `pptsparse`. Four visually verified threes in NeuzeitGro-Lig still received proposals of five. A shared typeface can repeat the same error throughout a page. Repetition alone cannot establish correctness.

## Natural controls and diagnostics

The [untouched group](untouched/manifest.json) was selected by source hash from 12 additional hosts before inspecting audit output. It has 309 publisher pages. With the initial sheet, the default and private-use audits each made 41,917 decisive observations on 46,160 native decimal positions. Fourteen pages had no decisive observations. One of them was rotated and skipped. All three modes produced zero flags. This measures review load. There is no exhaustive visual ground truth on those pages. The group is a regression check for the later reference expansion. The [expanded default and private-use audits](results/expanded/context.json) each made 43,935 decisive readings and produced zero flags. This includes 14 pages without any decisive observation. The shifted mode considers other graphic ASCII characters as well. It made 139,026 decisions across 494,660 sampled glyphs and also produced zero flags.

In the unmodified Meridian Energy report, a private-use character followed by zero represents the day 30 in four repeated captions. Private-use mode correctly proposed 3 at all four positions. This is one underlying error. On the earlier credit union page the audit produced 136 suggestions within 140 labelled digit positions and 24 complete numeral strings in 28 cells. A prototype overlapped 14 nondigit OCR word boxes. Local numeric context removed those overlaps on the 73 boxes checked. OCR boxes are an imperfect screen. Both reports helped design this mode. The 287 suggestions on the credit union page extend beyond the 28 labelled cells.

## Interaction with grouped headings

The [joint experiment with Brunel](groups/README.md) used disposable copies of synthetic page layouts. Brunel's exact grouped associations returned from 0 to 88 out of 88 on three targeted layouts after applying complete optical words. On a separately authored four-design trial both layout revisions reached 50 of 133 under that same rule. A post-score diagnostic preserving known-good separators reached 105 of 133. No production path performs these substitutions.

## Mechanism and limits

[The Rust implementation](../../../crates/librarian-native/src/parse/witness.rs) renders a small standard-font reference document locally in PDFium. It compares normalized 12 by 16 ink samples and aspect ratios. The winning cost must be at most 0.18. The runner-up must be at least 0.03 worse and exceed 1.35 times the winning cost. A candidate needs at least 80 percent agreement among decisive observations for that character and font name on the page. Exact duplicate origins cannot supply corroboration.

* Default mode requires two distinct supporting positions and checks raw native ASCII digits.
* Private-use mode includes the default checks. A private character needs a visually confirmed neighboring digit or repeated support plus evidence from a run of three distinct digit shapes and local adjacency.
* Shifted mode performs the separate offset check described above. It can inspect letters as well as punctuation. It costs more on dense text. Mixed, nonconsecutive maps and missing glyphs can escape.

The command works offline without OCR or a provider. It compares against raw PDFium, independent of the earlier named-glyph repair. Rotation, hidden text, very small glyphs, low contrast, tight crops, aliases between font subsets and sparse occurrences can all restrict coverage. Raster size is capped at 3,600 pixels on the long axis. Limits apply to text length, candidate characters and total findings. A page marked skipped can carry partial counters. The command does not verify punctuation or signs.

## Integration guidance

Keep the original extraction available for comparison. Present a page crop, the raw character and proposed digit together in review. Group related findings by source and shift so a reviewer can inspect a whole affected font. Check signs, decimal points and group separators separately. Preserve empty cells and disputed group headings. The false alarms and failed controls here rule out silently substituting these values into financial records.

Read [reproduction instructions](RUN.md), the [initial plan](PLAN.md), [private-use plan](PRIVATE-PLAN.md), [shift plan](SHIFT-PLAN.md), [reference expansion plan](FACES-PLAN.md), and the separate [replay of Root's schedule work](schedules/schedule.md).
