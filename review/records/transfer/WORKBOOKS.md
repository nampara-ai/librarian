# Native workbook audit

The unit here is a field in an actual SEC Financial_Report.xlsx file. This is a separate experiment from [the HTML study](FILINGS.md). Librarian opens the entire workbook. The accompanying HTML and XBRL stay outside its input. The parser runs locally, without OCR or a model. Both record readers operate on the same saved worksheets. The independent Python reader uses openpyxl and cached numeric cells.

## Failure and intervention

Freeze E matched 9,962 of 32,250 unique keys. It supplied supported figures for 9,880. The [original reader](data/workbooks-before.json) matched the same 9,962 fields with 9,241 supported figures. We first saw group counts for the 90 workbooks at this point.

An aggregate inspection of Fir and Larch found 5,038 misses where the printed label, date and amount remained in a table at the chosen unit. A common worksheet had one title at the top left extending down two rows. A duration heading extended right above two or three dates. The two rows had entered the body of the table, so a client asking for any of those columns by date got an empty result.

A preliminary shape rule recovered 7,095 of the 7,408 unique fields on Fir and Larch. We tightened the date test and required a spanning parent or descriptive heading. The final reader was frozen before we ran it against the other 66 books. Those books contributed previously viewed baseline counts and their HTML counterparts were already in use. An additional set of 18 workbooks came from the [first HTML trial](../EXTERNAL.md). They were first scored as native workbooks after freeze F. They are separate from the 90. Issuer history, common filing software and shared templates constrain both experiments.

The general rule in [roles.rs](../../../crates/librarian-core/src/records/roles.rs) applies to a table whose earlier reading yielded zero header rows. It requires a two-row merged text stub, a text parent next to it, a contiguous strip of single-column dates with distinct printed forms, and at least two labeled rows with numeric body evidence in the next sixteen. It keeps both original heading anchors wherever a parent covers the leaf. It accepts numeric and English month forms in common orders. It reads neither ticker nor template identity. It retains the printed text, calendar order, unit and physical positions. The day and month checks recognize plausible shapes. They leave calendar validation to the consumer.

## Workbook-wide unique keys

The independent selector takes sheets with an explicit dollars-in-millions or dollars-in-thousands marker in the first cell according to the fixed group. The six new groups and the extra control use the same scale rules as the earlier experiments. It reads English abbreviated text dates in the first four rows and takes numeric cached values below a dated column with a label in the first column. The diagnostic compares normalized label and full end date within the workbook at a selected scale. It excludes any key occurring twice in that reference, regardless of value. It requires a unique candidate in the output, with a matching unit somewhere in that grid and exactly one recognizable date in the returned path. An exact signed number can be reconstructed from text even when the reader withholds a figure.

The stronger score requires a declared label and an emitted decimal whose parts reproduce the displayed amount under the corresponding heading. The workbook-wide metric leaves sheet identity, column duration, repeated names and location unchecked. Extra predictions outside the selected keys remain unscored. Workbook formulas use saved results. Variations in display scaling and rounding can change the comparison. Dates stored as spreadsheet serials or ISO strings are outside this selector. The original workbooks stay outside version control.

| Group | Books contributing | Unique keys | E matched | F matched | E supported | F supported |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fir | 11 | 4,248 | 1,180 | 4,068 | 1,158 | 4,037 |
| Larch | 12 | 3,160 | 997 | 3,027 | 982 | 3,012 |
| Spruce | 11 | 1,238 | 639 | 1,110 | 635 | 1,103 |
| Thousand | 17 | 6,410 | 2,536 | 6,198 | 2,528 | 6,175 |
| Retro | 19 | 9,740 | 2,333 | 9,249 | 2,314 | 9,225 |
| Archive | 16 | 7,454 | 2,277 | 7,105 | 2,263 | 7,085 |
| All 90 | 86 | 32,250 | 9,962 | 30,757 | 9,880 | 30,637 |
| Separate 18 | 18 | 8,196 | 2,226 | 7,769 | 2,213 | 7,754 |

Across the 66 books outside Fir and Larch, matched fields rose from 7,785 to 23,662 of 24,842. Supported figures rose from 7,740 to 23,588. The corresponding figures for the separate 18 were 2,213 and 7,754. The two comparisons each preserved every previous unique match and supported figure. Within the 90, the final reader left 1,493 unique fields missing. In the 18, it left 425 missing and two ambiguous.

## Physical addresses including repeated labels

For the post hoc positional check, retain every selected occurrence, including repeated and identical values. Verify against the independent first pass that the source multiset is identical. Require one table on the worksheet page and the unit in its top left cell. Require the original row and column, the first label cell at column zero, the original date at its worksheet address, that date in the heading path, exactly one emitted decimal using that header as its leaf, a single contributing column and agreement with both the original signed numeric cell and the printed amount. No shifting or best-match search takes place. Multiple tables on a sheet or compaction of blank rows can lose credit. A coincidentally identical set of cells cannot establish provenance independently of the saved layout.

The first 90 workbooks contained 112,529 eligible numeric occurrences. A total of 80,279 involved a repeated label and end date across a workbook. In these files physical scoring retained all 37,595 baseline matches, added 66,822 and left 8,112 outside the supported set. Every one of the 86 issuers with eligible numeric occurrences improved. The remaining four contributed no eligible occurrences. Among the misses, 4,891 lacked the required recorded label or heading, 3,205 lacked a single proposed figure and 16 lacked the required leaf or contributing cell. The score keeps physically repeated labels in the test. It cannot resolve the semantic meaning of two rows that share a name.

| 90 selected workbooks | Eligible | E exact | F exact |
| --- | ---: | ---: | ---: |
| Unique label and date | 32,250 | 9,872 | 30,629 |
| Repeated label and date | 80,279 | 27,723 | 73,788 |
| All eligible positions | 112,529 | 37,595 | 104,417 |

The unique-position count is eight lower than the workbook-wide supported count. The stricter test checks the exact date anchor, and the workbook-wide score also has a separate prediction uniqueness rule. This illustrates why a complete physical address matters to a downstream consumer.

The additional 18 workbooks yielded 21,411 of 23,897 exact original positions, up from 6,452. All 18 improved and every previous physical match survived. Repeated occurrences rose from 4,239 to 13,655 of 15,701. Among unique keys the positional test credited 7,756 and the workbook-wide supported score credited 7,754. Two keys were ambiguous across the returned workbook. A physical address can remain useful under ambiguity.

Pooling these two regression sets gives 44,047 to 125,828 of 136,426 eligible positions (32.29% to 92.23%). That is 81,781 gains and zero prior positional matches lost at this step. The label and date repeat subset covers 95,980 positions, increasing from 31,962 to 87,443. A total of 104 companies contributed positions. Treat these as regression counts on a selected SEC format. The separate figures above preserve the sequence in which the results became known.

## Limits and negative controls

The [controls](data/calendar-controls.json) repeat one four-amount example in HTML, Word, PowerPoint and Excel with reversed columns, different calendar spellings and year-like amounts. Every format preserved the four explicit amounts and both heading levels for abbreviated, reversed and ISO date columns at F. One extra workbook stored actual date cells. Four signed figures retained the expected ISO date positions. The workbook selector would exclude both the ISO and native datetime examples. Word, PowerPoint and Excel in this constructed example already found the headings at E. The unmarked HTML example gained the support at F.

On unmarked HTML, balances of 1,930, 1,910, 2,010 and 1,980 expressed without separators left the two body rows looking like years. The corner rule stayed silent there. The HTML test also stayed silent on bare years, two identical printed dates and phase labels. It accepted two differently punctuated versions of the same date and dates such as February 31. A printed string can be copied faithfully and still describe an invalid interval. Do not infer dates, units or the legal meaning of a printed amount from this signal alone.

The SEC numbers concern the selected numeric cells. No unrelated workbooks, scans, formulas requiring recalculation, multilingual date suites or client matters entered this evaluation. High coverage here can coexist with failures on documents from different producers.

## Repeat

Use the [six manifests](METHOD.md) and the first trial's three sets of workbooks. Place originals in two directories, each containing the named files from its own manifests. Use Python 3.12.16, openpyxl 3.1.5, lxml 6.1.1, blake3 1.0.12, python-docx 1.2.0 and python-pptx 1.0.2. Use a fresh private work directory. Set E and F to the optimized builds specified in [validation](VALIDATION.md), BENCH to the absolute tools/bench directory, PDFIUM to its shared library, INPUT to the 90 original files and EARLY to the 18 extra workbooks.

```bash
set -eu
umask 077
for dir in books priorbooks
do
  source_dir="$INPUT"
  extra=()
  if [ "$dir" = priorbooks ]; then
    source_dir="$EARLY"
    extra=(--earlier)
  fi
  python3 "$BENCH/record_workbooks.py" "$dir" "${extra[@]}" --prepare "$source_dir"
  "$E" --library "$PWD/$dir/lib" parse "$PWD/$dir/input" --pdfium "$PDFIUM" \
    --words --furniture --jobs 4 --create-output -o "$PWD/$dir/raw" --json >"$dir/parse.jsonl"
  for audit in record_workbooks record_workbook_addresses
  do
    python3 "$BENCH/$audit.py" "$dir" "${extra[@]}" --first "$E" --second "$F" >"$dir-$audit.json"
  done
done
python3 "$BENCH/record_calendar_controls.py" controls --first "$E" --second "$F" --pdfium "$PDFIUM"
```

The [workbook results](data/workbooks.json) include separate counts and pairwise overlaps. The scoring scripts verify originals, parse receipts and input digests. The date-heuristic controls use freshly serialized Office packages and compare their output to the expected grid. Container timestamps may vary.
