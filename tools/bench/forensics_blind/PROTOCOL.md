# Matched financial statements

This prospective synthetic panel measures financial attribution and consistency
review. The generator writes the PDFs and a private key from authored values and
page coordinates. PyMuPDF checks every printed slot. The key SHA-256 is
`03952d4c0509a01ecbe27824f10c38bc02671c4ac9e4af81ad48915a319fe90c`.
Freeze the trial, scoring code and reader arms before viewing results. Use all
pages and variants. A later reader revision makes this a development panel.

## Design

Six fictitious issuers each have four periods and five signed contributions
plus their total. Three designs use flat annual labels and three use quarters
under years. Each group includes full grids, horizontal rules and open tables.
Amounts include commas, decimal places, minus signs and accounting parentheses.
The last page of a continuation inherits the first page's columns. The trial
has 60 PDFs, 108 pages and 2,448 printed amounts including 408 negatives.
The repeated numbers, pages and related variants are deliberate. The six
designs provide limited transfer evidence. They cannot establish error rates
in customer documents.

| Case | Material per issuer | Expected review behavior |
| --- | --- | --- |
| single | One balanced table | Four correct sums |
| bad_total | One altered total | One sum conflict |
| repeat | Identical full statements | All ordinary pairs match |
| changed | One revised contribution on page two | One repeated fact and one sum conflict |
| offset | Two opposing revisions on page two | Two repeated facts conflict and all sums balance |
| new_years | Same labels and different periods | No ordinary repeat or conflict |
| new_entity | Same periods and different issuer | No ordinary repeat or conflict |
| scaled | Identical economic values in USD and thousands of USD | No conflict |
| reordered | Same facts with moved rows and column groups | All ordinary pairs match |
| continued | One statement split after the third row | Four sums spanning two pages |

The interventions alter printed data. A correct extractor retains even an
inconsistent signed amount. Repeated facts are located by physical source
slot on both pages. Scoped repeat targets are the four cases with the same
issuer, units and periods and complete statements. They produce 558 agreements
and 18 conflicts. Changes in scale are a separate control. A scale-aware match
on that control falls outside the ordinary-pair key. Report it separately
from the conflict alarms. Each complete column gives one sum target with all
five inputs and the total. There are 396 correct sums and 12 conflicts.
One copy of the statement provides the reference. The reader has no
authorization to select which side of a disagreement is correct.

## Attribution

The scorer reads the report for each PDF and the verified native layout.
Each non-null emission contributes to the denominator. Require its complete
set of source word IDs to agree with one authored amount rectangle by word
center. Word order follows horizontal position. Require the source string
to preserve the printed sign and punctuation. Compare the stated signed value
as an exact decimal. Compare the stub and each ordered path level after NFKC,
case folding and removal of separators. The strict endpoint preserves level
boundaries. A secondary flattened score permits joining levels. One printed
fact with several claims earns zero exact credit. A source-free claim counts
toward emissions and cannot earn credit. Missing slots remain in the target
denominator.

Use exact divided by targets for strict recall and exact divided by emitted for
strict precision. An empty denominator yields undefined precision. Account for
multiple claims, missing, untraced emissions, altered amounts, unsupported
printed strings, incomplete ownership and wrong owners. The ownership metric
checks the stub and header text in the physical amount's context. It does
not certify the independently extracted title, units or row-label provenance.
The entity and scale controls test review behavior under those changes.

## Consistency

An event counts as supported once per unique expected participant set and
status. The primary strict check also requires exact ownership and amount
extraction for every participant. Reversal means an assertion on the right
addresses with the opposite status. Unsupported means any other participant
set, including duplicate claims, unknown addresses, partial sums or a link
between different scopes. Report redundant evidence separately. Ambiguous
checks earn zero credit. Missed counts use the supported endpoint. Subtract
exact from expected to obtain strict misses. For each family use exact
conflicts divided by all emitted conflicts for strict precision. Keep
unsupported conflicts visible even on control documents. An unsupported
match on the scale control can be legitimate after unit conversion.
The uncovered-emission count includes incomplete and unverifiable claims.
It measures coverage by these two conflict families. Other human review
mechanisms are outside this test.

## Replay

Use Python 3.12, ReportLab 4.4.10, PyMuPDF 1.26.6 and blake3 1.0.12.
Run from the repository root. Use private fresh directories. Set WORK for
the trial, LAYOUTS for one native parse and REPORTS for one reader arm.
The generator produces identical inputs for every arm. The verification
command constructs perfect records from the key and PyMuPDF geometry, then
tests swapped periods, duplicate and unsupported emissions, altered amounts,
repeated addresses and reversed findings. These checks evaluate the scorer.

```sh
umask 077
TEST=tools/bench/forensics_blind
sha256sum -c "$TEST/SOURCE.sha256"
python -B "$TEST/make.py" "$WORK"
python -B "$TEST/verify.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture \
  --jobs 2 --pdfium "$PDFIUM" --create-output -o "$LAYOUTS" --json > "$WORK/parse.log"
```

Use the reader to write one JSON report per input to REPORTS with matching
source basename, source_blake3, tables and checks. Reports must occupy a
separate directory containing that exact JSON set. Each table supplies id,
one-based page, columns as ordered string paths and rows with label, decimal
strings or nulls in values, and per-value word_ids. Source words use zero-based
indices within a page. Check kinds are repeat and arithmetic or arithmetic
with an underscore suffix. Use match, conflict or ambiguous for status.
Each entry of cells is a table ID, zero-based body row and zero-based amount
column. Preserve the layout directory and native parse log. Run the following
per arm. Retain aggregate counts and hashes. Keep source data private.

```sh
python -B "$TEST/score.py" "$WORK" "$LAYOUTS" "$REPORTS"
```
