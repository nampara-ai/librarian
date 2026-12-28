# Fiscal transfer on exceptional layouts

The [primary fiscal acquisition](../arb_fiscal/PROTOCOL.md) yielded 20 public reports. This separate extension covers the six issuers that the existing transcription protocol could not represent. The reference author used source documents alone. Freeze all arms and this panel before examining predictions. Keep every page, including empty outputs.

| ID | Issuer | PDF page | Eligible | Negative | Reference challenge |
|---|---|---:|---:|---:|---|
| w000 | Loews | 104 | 76 | 38 | Two empty slots before a single amount |
| w001 | JELD-WEN | 72 | 102 | 45 | Three baselines, one account |
| w002 | PACCAR | 52 | 98 | 50 | Fractional debit and blank |
| w003 | Assurant | 83 | 56 | 17 | Displaced account and amounts |
| w004 | Deere | 51 | 107 | 47 | Seven empty slots |
| w005 | Darden Restaurants | 54 | 81 | 43 | Full month and day headers |

The [manifest](inputs.json) provides publisher URLs, SHA-256 digests, source pages, years, horizontal cuts, vertical ranges, two manually identified joins and a fingerprint of the complete reference. Each parser gets the entire selected page. Loews and Assurant continue on following pages. The Darden answer range covers the main cash flow statement above a separate reconciliation. Fiscal years on all pages run from 2025 to 2023.

## Evidence

The [preparer](prepare.py) requires every monetary line, including the complete account, to match up to three successive nonempty lines from Poppler in source order after whitespace normalization. The displaced JELD-WEN and Assurant rows use explicit joins between successive PyMuPDF baselines. Each printed number, minus convention, dash or empty position must separately agree between the two libraries at that physical column. A second pass using Poppler word coordinates checks the individual positions, including vacancies, within five points vertically of the digit centers. That check ignores isolated dollar signs. The previous whole-line check includes them. Both transcriptions can inherit a defective text layer. Every selected single page retains identical Poppler 72 dpi grayscale pixels and reference text with boxes. Repeated preparation reproduced byte-identical inputs and keys.

The prior [scoring contract](../forensic_issuers/PROTOCOL.md) and scoring code apply. The amount helper accepts a fractional spelling with an implicit leading zero, including PACCAR's parenthesized debit. A genuine vacancy is encoded as an absent value with empty evidence. The reference records separate blank indexes. The inherited fields dash_slots and at_dash count both true blanks and printed dashes. Of the 32 monitored positions, 22 are printed dashes and 10 are blank. The verifier injects claims at all ten blanks, then at all 32 absences, and requires exact detection. It also tests sign reversal, duplicate claims and ambiguous years.

The 202 monetary rows contain 572 signed amounts. Repeated normalized stubs exclude 52 from the primary denominator. Report exact and exact_supported out of all 520 eligible amounts, including 240 negatives. Report unassigned, wrong, multiple, physical polarity and value errors, out-of-key and unlocated claims. These six selected pages represent difficult comparative layouts. Their results should remain separate from the primary study.

[Screening](overlap.json) found no exact matches by file digest, normalized token multiset or grayscale thumbnail against 200 DP-Bench, 1,010 ParseBench and 157 other finance files, including the primary study. The checks cannot establish independence of report templates.

## Replay

Use the [previous setup](../forensic_final/PROTOCOL.md) with a new private directory and the earlier PDF input directories named below. Keep the reports, keys and individual projections private. Use identical native layouts for each arm.

```sh
umask 077
F=tools/bench/arb_hard
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL"
python -B "$F/score.py" "$WORK" --arm base "$LAYOUTS" "$BASE" --arm candidate "$LAYOUTS" "$TEST"
```
