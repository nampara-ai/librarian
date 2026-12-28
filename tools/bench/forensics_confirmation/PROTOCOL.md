# Independent reordered financial schedules

Use this panel once for prospective confirmation. Freeze both readers before
opening predictions. Apply the same native reader settings to every input.
Keep the original reference data, parser logs and per-document outputs private.
The source manifest contains the SHA-256 fingerprints of the evaluation code
and its shared helpers. The expected key SHA-256 is
`2a8a2d7a0dfff57ae1ed937ad91fb0783e8210101d09647d871c828ccc797ea3`.
Two generations agreed byte for byte. The author checked printed tokens and
physical slots using PyMuPDF before prediction.

## Cases

Five new fictitious issuers produce six related documents apiece. Every last
page moves both the period columns and the contribution rows. The subtotal
remains last. Evaluate all 30 PDFs and 65 pages together and by case and design.
The 1,456 printed values include 273 negatives. Two additional slots per page
lack an amount. The 130 omissions include empty cells and printed markers.

| Design | Material | Periods | Contributions | Body face |
| --- | --- | ---: | ---: | --- |
| rails | Health claims | 3 months with years | 4 | Times Italic |
| panels | Grant activity | 4 half-year slots under years | 6 | Helvetica Oblique |
| bands | Premium accounts | 5 fiscal years | 7 | Courier Bold |
| dividers | Partnership distributions | 6 months under years | 3 | Helvetica Bold |
| boxed | Commercial rent roll | 3 September dates | 4 | Times Bold Italic |

Rules vary from vertical separators alone to outer frames and grouped vertical
partitions. One design uses alternating bands. Amounts vary in grouping,
decimal precision, alignment and signs, including a trailing minus. The
different forms share a generator. Typefaces, layout, periods and business
context vary together. A difference between designs cannot identify a causal
feature. Repeated facts and matched documents reduce the number of independent
observations to a small set of underlying designs. Customer prevalence,
generalization across platforms and real-world safety remain unmeasured.

| Case | Pages per PDF | Expected behavior |
| --- | ---: | --- |
| reprint | 2 | Full agreement under rearrangement |
| changed | 2 | One changed contribution on the reordered page breaks one sum |
| offset | 2 | Two compensated changes preserve the column total |
| bridge | 3 | One changed negative on page three breaks one sum. The intervening page belongs to another issuer |
| basis | 2 | Actual and forecast amounts differ for the same issuer and periods |
| currency | 2 | CAD and USD differ for the same issuer and periods |

## Measurement

The [original attribution rules](../forensics_blind/PROTOCOL.md) for physical
amount references, signed decimals, source text, full ordered header levels,
duplicates, unknown references and omissions apply unchanged. The reported
signed number must preserve what the document prints, including an anomalous
amount. Every emitted non-null value counts toward precision. Divide exact by
emitted for precision and exact by targets for recall. Leave a zero denominator
undefined. The primary endpoint evaluates ownership in the context of each
physical page. The alert checks exercise the reader's scope decisions. The
attribution endpoint alone cannot certify extraction of entity, units or basis.

The first logical period omits a contribution and its total. That period moves
with its header on the final page. No sum is expected there. Report a claim
on an omitted key whenever a non-null amount has the page, row label and
full ordered path of a missing figure. This subset cannot detect fabrication
under a malformed path. Empty word references also count as untraced. Keep
these diagnostics separate from the aggregate emission counts.

Repeat targets require equality of issuer, actual or forecast basis, unit,
stub and full period path. The oracle uses authored semantic keys and checks
the physical positions of the two cited amounts. The 448 comparable pairs
contain 428 agreements and 20 conflicts. The basis and currency cases have
zero comparable pairs. The bridge case permits comparisons between pages
one and three. The sum oracle uses all contributors plus the total for each
complete column. The 208 equations contain 198 agreements and 10 conflicts.

Report all emitted repeat and arithmetic decisions separately. A supported
event cites a complete, unique set of amount positions with the expected
verdict. The stricter exact score requires correct attribution of every
participant. A reversed verdict, unsupported participant set or redundant
event counts toward the decision denominator and earns no credit. A reference
to the same position twice fails the participant check. Cross-scope events
form a subset of unsupported repeats with known positions that cross issuer,
basis or currency. An ambiguous event receives no credit. Divide exact
conflicts by emitted conflicts for strict alert precision and by expected
conflicts for strict alert recall. The missed counts use supported events.
The uncovered-claim count describes these two alert families alone.

## Replay

Use Python 3.12, ReportLab 4.4.10, PyMuPDF 1.26.6 and blake3 1.0.12.
Run from the repository root. Use a new private directory for each input
set, native parse and arm. The verification command builds perfect reports
from the key and independently read PyMuPDF positions. It checks an invented
zero, a scope collision, an incorrect agreement and an incomplete sum.

```sh
umask 077
TEST=tools/bench/forensics_confirmation
sha256sum -c "$TEST/SOURCE.sha256"
python -B "$TEST/make.py" "$WORK"
python -B "$TEST/verify.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture \
  --jobs 2 --pdfium "$PDFIUM" --create-output -o "$LAYOUTS" --json > "$WORK/parse.log"
```

Use one matching JSON report per input in REPORTS. Follow the reader contract
in the original attribution protocol. Native parse log, source digest, layout
receipt, coverage accounting and exact input set checks are mandatory.
Retain aggregate JSON per arm.

```sh
python -B "$TEST/score.py" "$WORK" "$LAYOUTS" "$REPORTS"
```
