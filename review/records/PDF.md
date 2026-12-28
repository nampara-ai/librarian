# Native financial record checks

## Scope fixed before reserved runs

The [generator and scorer](../../tools/bench/record_pdf.py) produce 12 development pages and 12 reserved pages. Within each half three table families appear in two typography variations and two orders of drawing the same text. These are correlated examples from one generator. The two halves use six table designs in total. The reference file includes the SHA-256 of each PDF. Before parsing either half, the author corrected the expected grand total's section membership. No PDF changed. The script pins the corrected answer file and each PDF.

The primary PDF test measures exact signed text, row label, row and column association, complete parent-to-leaf header path and the centers of PDF source words inside the printed row and column. The scorer checks explicit blanks separately. A missing or split table loses all its credit. A record projection must preserve its input file digest, element identities, dimensions, text, spans, geometry and word references. It also receives a separate total and section score. The decimal check requires the same association plus a matching signed two-place string, unit symbol, digit column, part list and leaf header reference. It counts decimal and integer fields, including fields that the interpreter abstains from parsing. Percentages stay in the primary score. Captions, units printed outside the table and note transcription are outside these scores.

For the [common JSON comparison](../../tools/bench/record_pdf_peer.py), each prediction must match the exact stub heading and row label, header path, value including sign and punctuation, total flag and enclosing section. Each reference can count once. The published peer's JSON lacks the cell-level evidence used by the primary test, so this comparison covers the reported associations. It ignores empty amounts and the ordering of distinct records. The forms have unique column paths. A rotated interpretation or ambiguous keys receive no credit. Tablextract runs against the original PDFs with its own detector, model and PDF.js patch. Both programs run locally. Their model weights stay unchanged. Shared source families, routine layouts and repeated pages limit generalization. No direct performance, legal accuracy or unseen training data claim follows.

The [eight source controls](../../tools/bench/record_pdf_checks.py) use separate native PDFs. They print a balanced table, a uniquely balancing transposition, two possible transpositions, an incorrect cent, two opposing changes that cancel, different currency codes, a repeated header and a generated-key collision (Cash, Cash, Cash (2)). A residual can signal a disagreement even when it cannot locate the error. A perfectly balanced sheet can still contain multiple transpositions. Any automatic edit fails the exact source checks.

The [U.S. Bureau of Labor Statistics transfer check](../../tools/bench/record_pdf_bls.py) compares the June 2025 [Employment Cost Index PDF](https://www.bls.gov/news.release/archives/eci_07312025.pdf) with its [HTML companion](https://www.bls.gov/news.release/archives/eci_07312025.htm). All 13 numbered tables on pages 4 through 20 contribute 426 published rows and 4,055 measurements. The reference comes from the agency's data spans and links between each value and its column headings. Each measured row needs an exact vector, including decimal precision and signs. The two stricter scores additionally require the printed stub and then its ordered column labels, including period and measure. Each row can match once in report order within its table. Whitespace and Unicode formatting are normalized. Labels also ignore case and trailing dot leaders. Footnote typography or editorial wording can prevent a match. The metric is row recovery. It does not penalize unrelated extra rows or verify nested row groups. The HTML and PDF are two editions of one publication.

## Results on 2026-12-27

Linux debug binaries, one CPU per command, one parser worker, PDFium 8066, native text, OCR off. The benchmark checks associations and source fidelity. No throughput was measured. The parser and records binary SHA-256 values were `f86dbc6a311b74aeef81e690057f075bf0f6913a788ce8acd58e343045f50452` and `25cc1d6d8d64d5c17ac028ceda94346ce4ae31e3caf7842ad87ab7f61ba1a7e8`. The raw table geometry remained fixed. The projection recovered previously missing header associations.

| Exact test | Development | Reserved |
| --- | ---: | ---: |
| Original amount, stub and position | 200/200 | 260/260 |
| Original with header path | 200/200 | 196/260 |
| Projection with header path, role and section | 200/200 | 260/260 |
| All positions and blanks on a page, original | 12/12 | 8/12 |
| All positions and blanks on a page, projection | 12/12 | 12/12 |
| Explicit blanks retained | 32/32 | 8/8 |
| Projected role and section | 92/92 | 88/88 |
| Total rows identified | 16/16 | 16/16 |
| Spurious total rows | 0 | 0 |
| Exact source-linked decimal | 200/200 | 232/232 |
| Common JSON, Librarian | 200/200 | 260/260 |
| Common JSON, Tablextract 8e5d296 | 200/200 | 132/260 |

The common JSON scorer found 12 complete pages per program in development. It found 12 complete Librarian pages and eight complete Tablextract pages in the reserved half. The scorer counted 260 eligible predictions from Librarian and 132 from Tablextract in that half. It excludes incompatible orientations and ambiguous column keys from the prediction count. All six development pairs and all six reserved pairs rendered identically within each pair at 108 dpi using pdftoppm. Each half has three distinct source templates. The table above gives counts across their variants.

The seven arithmetic controls retained all source cells. Five cases raised a discrepancy, including the one-cent difference. One swap suggestion identified the unique balancing pair. The ambiguous, mixed-currency and repeated-heading examples received no swap suggestion. The clean and cancelling-error cases both balanced. The separate key collision control preserved all 12 unique amounts and flagged duplicate headers. The peer's returned cells contained eight of the 12.

### Official statistical release

| Ordered row recovery | Original | Projection | Tables complete in both runs |
| --- | ---: | ---: | ---: |
| Whole value vector | 298/426 | 298/426 | 9/13 |
| Plus stub | 241/426 | 241/426 | 2/13 |
| Plus every column path | 45/426 | 45/426 | 0/13 |

The stricter source labels remain a major transfer failure. The reference uses the BLS HTML edition. This test mixes differences between editions with parsing and header errors. The two readers gave identical aggregate scores. A timeout in the outer benchmark wrapper interrupted the first BLS parse. The complete repeat used a fresh output directory. Both complete parses read all 20 pages on the first attempt.

Across the two synthetic halves and this public report, the 25 Markdown files matched byte for byte across parser builds. The corresponding JSON objects matched after excluding `summary.timing_ms`. The [sparse ledger challenge](CHALLENGE.md) covers the separate geometry check.

## Reproduce

Use Python 3.12 with ReportLab 4.4.10, zlib 1.4, blake3 1.0.12 and lxml 6.1.1. Use fresh scratch paths outside the checkout. Set absolute paths to the reviewed scripts (`B`, the repository's `tools/bench` directory), the original parser (`BASE`), the candidate (`APP`), the PDFium 8066 shared library (`PDFIUM`) and the peer checkout (`PEER`). In the external [peer checkout](https://github.com/context-dot-dev/tablextract/tree/8e5d29663fef26ef8d7f3cb032656dd9105bdc09), use Node 24.24.0, run `npm ci --ignore-scripts` then `node --experimental-strip-types pipeline/pdf/patch-pdfjs.ts`. Keep all source files, answers and extracted records private.

```sh
set -eu
parse_pdf_cases() {
    "$1" --library "$PWD/library" parse "$2" -o "$3" --pdfium "$PDFIUM" \
        --create-output --words --furniture --jobs 1 --json >"$3.jsonl"
}
for split in dev reserved; do
    python3 "$B/record_pdf.py" "$split" "$split"
    parse_pdf_cases "$BASE" "$split/pdfs" "$split-before"
    parse_pdf_cases "$APP" "$split/pdfs" "$split-after"
    python3 "$B/record_pdf.py" "$split" "$split" --layouts "$split-before"
    python3 "$B/record_pdf.py" "$split" "$split" --layouts "$split-after" --records "$APP"
    python3 "$B/record_pdf_peer.py" "$split" "$split" --layouts "$split-after" --records "$APP" --peer "$PEER"
done
python3 "$B/record_pdf_checks.py" controls
parse_pdf_cases "$APP" controls diagnostic
python3 "$B/record_pdf_checks.py" controls --layouts diagnostic --records "$APP" --peer "$PEER"
```

Save the linked BLS files as `public/eci.pdf` and `public/eci.htm`. Provide just the PDF to the parser.

```sh
parse_pdf_cases "$BASE" public/eci.pdf bls-before
parse_pdf_cases "$APP" public/eci.pdf bls-after
python3 "$B/record_pdf_bls.py" public bls-before/eci.layout.json
python3 "$B/record_pdf_bls.py" public bls-after/eci.layout.json --records "$APP"
```
