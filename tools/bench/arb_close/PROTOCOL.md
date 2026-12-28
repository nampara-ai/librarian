# Blind cash flow confirmation

This panel tests generalization to additional publishers. Freeze the readers and arbitration rules before opening any projections. The reference author had access to the published reports and earlier protocol materials alone.

## Acquisition

The [acquisition log](acquisition.json) lists 19 report URLs from two acquisition batches after removing prior publisher IDs. Three files exceeded the 7.8 MB limit and two returned HTTP errors. Of 14 reports retrieved, two failed native reference preparation. GoDaddy and Valero annual reports have unreadable financial text in both PyMuPDF and Poppler. The log retains original digests, page counts and one-based pages where the lowercased native text with whitespace removed contains the string cashflows. The single Poppler hit for GoDaddy appears in the introductory material. Both reports remain unresolved. Their experience with an OCR path is outside this experiment.

The panel includes the first consolidated cash flow page of all 12 remaining reports. Aptiv, Great Elm and Verisk continue on a later page. Great Elm prints two years. Each other issuer prints three. Keep all 12 pages in every comparison, including empty projections. This convenience sample measures within-page native extraction. End-to-end population coverage requires separate measurement.

| ID | Issuer | PDF page | Years, left to right | Rows | Eligible | Negative |
|---|---|---:|---|---:|---:|---:|
| z000 | Aptiv | 75 | 2025, 2024, 2023 | 33 | 82 | 33 |
| z001 | C.H. Robinson Worldwide | 46 | 2025, 2024, 2023 | 42 | 114 | 52 |
| z002 | PayPal Holdings | 62 | 2025, 2024, 2023 | 43 | 110 | 50 |
| z003 | Kinsale Capital Group | 79 | 2024, 2023, 2022 | 40 | 109 | 54 |
| z004 | Agilent Technologies | 67 | 2025, 2024, 2023 | 43 | 113 | 48 |
| z005 | Great Elm Group | 32 | 2025, 2024 | 40 | 70 | 44 |
| z006 | Clearwater Paper | 47 | 2025, 2024, 2023 | 31 | 80 | 36 |
| z007 | Sensata Technologies | 58 | 2025, 2024, 2023 | 36 | 102 | 46 |
| z008 | Verisk Analytics | 55 | 2025, 2024, 2023 | 33 | 84 | 34 |
| z009 | Frontier Group Holdings | 94 | 2025, 2024, 2023 | 28 | 79 | 37 |
| z010 | Chewy | 59 | 2025, 2024, 2023 | 34 | 92 | 44 |
| z011 | LKQ Corporation | 53 | 2025, 2024, 2023 | 41 | 102 | 47 |

## Evidence and scoring

The [manifest](inputs.json) pins original bytes, source pages, cut coordinates, physical year order, four manual joins and the fingerprint of the complete reference. Each engine receives the full isolated page. The [preparer](prepare.py) follows the [replication protocol](../arb_repeat/PROTOCOL.md). It checks PyMuPDF accounts and amounts against successive Poppler lines and verifies individual values in each lane. Tabbed cells can use a physical Poppler crop. A fully dashed row uses printed dash centers for the vertical check. This covers two LKQ rows with all six positions marked absent. The check for eligible amounts uses the original [scorer](../forensic_issuers/PROTOCOL.md) without modification.

Each single page must reproduce the source Poppler grayscale pixels and reference text with boxes. Where the default PyMuPDF page copy changed Frontier's raster, the preparer used Poppler pdfseparate and repeated every check. It assigns a stable file identifier derived from the bytes preceding the final trailer. This preserves object offsets and removes randomness from the generated page digest. Independent builds from cached sources reproduced identical pages and key bytes. Both transcriptions can inherit errors in the source text layer.

The 444 reference rows include 1150 signed amounts. Repeated normalized accounts exclude 13 from the primary endpoint. Report exact and exact_supported over all 1137 eligible amounts, including 525 negatives. Retain separate counts for wrong, duplicate, unresolved, unlocated, unsupported, off-key and physical polarity errors. Monitor all 140 eligible dash positions. [Verification](verify.py) injects missing-position claims, sign inversions, duplicates and ambiguous years.

The [screening record](overlap.json) compares original evaluation slices by file, normalized token multiset and grayscale thumbnail against 200 DP-Bench, 1,010 ParseBench and 177 earlier finance files, including all 34 prior arbitration pages. No exact matches were found. Template and reporting-convention overlap remain possible.

## Replay

Use the [previous setup](../forensic_final/PROTOCOL.md) with a new private directory and the earlier PDF input directories named below. Keep the reports, keys and individual projections private. Use identical native layouts for each arm.

```sh
umask 077
F=tools/bench/arb_close
sha256sum -c "$F/SOURCE.sha256"
python -B "$F/prepare.py" "$WORK"
python -B "$F/verify.py" "$WORK"
python -B "$F/overlap.py" "$WORK" "$DP" "$PARSEBENCH" \
  "$FUTURE" "$ISSUERS" "$EXTERNAL" "$BANK" "$TREASURY" "$CANADA" "$RESERVE" \
  "$FINAL" "$REVIEW" "$HOLDOUT" "$PERIOD" "$FISCAL" "$HARD" "$REPEAT"
python -B "$F/score.py" "$WORK" --arm base "$LAYOUTS" "$BASE" --arm candidate "$LAYOUTS" "$TEST"
```
