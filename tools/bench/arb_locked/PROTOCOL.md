# Confirmation after the arbitration code freeze

This panel tests generalization to additional publishers. Freeze the readers and arbitration rules before opening any projections. The reference author had access to the published reports and earlier protocol materials alone.

## Acquisition

The [acquisition log](acquisition.json) lists 12 annual-report URLs selected after excluding previously sampled investor-relations publisher IDs. Two files exceeded the 7.8 MB limit and three returned HTTP errors. The evaluation includes every retrieved report. Source choice and reference construction were independent of model outputs.

The panel covers the first consolidated cash flow page for each of the seven issuers. Virtu Financial and Guardant Health continue on later pages. Virtu Financial reports 2019, 2018 and 2017. The other six compare 2025, 2024 and 2023. Jacobs Solutions and Brinker International use full fiscal dates in the column headers. Guardant Health includes six accounts with multiline labels. Keep all seven pages in each arm, including empty projections. This is a small convenience sample of native statements. Its endpoint covers printed amounts on the selected pages. Document-wide completeness and scanned pages require separate studies.

| ID | Issuer | PDF page | Years, left to right | Rows | Eligible | Negative |
|---|---|---:|---|---:|---:|---:|
| j000 | ADT | 90 | 2025, 2024, 2023 | 43 | 121 | 61 |
| j001 | Green Brick Partners | 45 | 2025, 2024, 2023 | 42 | 110 | 55 |
| j002 | Jacobs Solutions | 88 | 2025, 2024, 2023 | 44 | 122 | 57 |
| j003 | Warby Parker | 80 | 2025, 2024, 2023 | 30 | 86 | 24 |
| j004 | Virtu Financial | 84 | 2019, 2018, 2017 | 43 | 102 | 45 |
| j005 | Guardant Health | 104 | 2025, 2024, 2023 | 33 | 82 | 43 |
| j006 | Brinker International | 56 | 2025, 2024, 2023 | 40 | 114 | 48 |

## Evidence and scoring

The [manifest](inputs.json) pins original bytes, source pages, cut coordinates, physical year order, six manual joins and the fingerprint of the complete reference. Each engine receives the full isolated page. The [preparer](prepare.py) follows the [replication protocol](../arb_close/PROTOCOL.md). It checks PyMuPDF accounts and amounts against successive Poppler lines and verifies individual values in each lane. Tabbed cells can use a physical Poppler crop. A fully dashed row uses printed dash centers for the vertical check. The monitor also counts genuine blank positions in the reference. The check for eligible amounts uses the original [scorer](../forensic_issuers/PROTOCOL.md) without modification.

Each single page must reproduce the source Poppler grayscale pixels and reference text with boxes. If the PyMuPDF page copy changes the raster, the preparer invokes Poppler pdfseparate and repeats every check. It assigns a stable file identifier derived from the bytes preceding the final trailer. This preserves object offsets and removes randomness from the generated page digest. Independent builds from cached sources reproduced identical pages and key bytes. Both transcriptions can inherit errors in the source text layer.

The 275 reference rows include 742 signed amounts. Repeated normalized accounts exclude 5 from the primary endpoint. Report exact and exact_supported over all 737 eligible amounts, including 333 negatives. Retain separate counts for wrong, duplicate, unresolved, unlocated, unsupported, off-key and physical polarity errors. Monitor all 82 eligible absences, including 81 printed dashes and 1 true blank. [Verification](verify.py) injects missing-position claims, sign inversions, duplicates and ambiguous years.

The [screening record](overlap.json) compares original evaluation slices by file, normalized token multiset and grayscale thumbnail against 200 DP-Bench, 1,010 ParseBench and 189 earlier finance files, including all 46 prior arbitration pages. No exact matches were found. Template and reporting-convention overlap remain possible.

## Replay

Use the [previous setup](../forensic_final/PROTOCOL.md) with a new private directory and the earlier PDF input directories named below. Keep the reports, keys and individual projections private. Use identical native layouts for each arm.

```sh
umask 077
F=tools/bench/arb_locked
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT" "$CLOSE"
python -B "$F/score.py" "$WORK" --arm base "$LAYOUTS" "$BASE" --arm candidate "$LAYOUTS" "$TEST"
```
