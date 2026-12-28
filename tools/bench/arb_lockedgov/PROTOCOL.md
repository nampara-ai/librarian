# Direct investment release holdout

The [2023 Q3 PDF](https://www.bea.gov/sites/default/files/2023-12/trans323.pdf) and [workbook](https://www.bea.gov/sites/default/files/2023-12/trans323.xlsx) cover an earlier release. The [2025 Q3 PDF](https://www.bea.gov/sites/default/files/2026-01/trans325.pdf) and [workbook](https://www.bea.gov/sites/default/files/2026-01/trans325.xlsx) cover the later release issued January 14, 2026. These are newly acquired releases of the same BEA series. The source preparer worked without access to reader predictions. A Q2 2023 pair was acquired as a reserve. Selecting the two Q3 releases fixed the same quarter of the year and put one release on each side of the existing test interval.

Each release contributes both complete Table 6 pages of U.S. International Financial Transactions for Direct Investment. Each has 86 numbered accounts and nine columns in millions of dollars. All nonwithheld positions on both pages are scored. The [manifest](sources.json) fixes pages, source digests and the compact canonical label digest 285774b673745c9c7ea1ad419cc8c115a70ab240f602543a63062e8bec3eabf6.

| Release | Physical pages | Signed targets | Negative | Withheld |
|---|---|---:|---:|---:|
| Q3 2023 | 17 and 18 | 744 | 169 | 30 |
| Q3 2025 | 16 and 17 | 734 | 179 | 40 |
| Total | 4 pages | 1,478 | 348 | 70 |

## Checks and limitations

Apply the [original scoring contract](../arb_economic/PROTOCOL.md). The exact scorer and three-arm paired transition tool are byte-identical to that study. The original fixed header crop omitted the final “to” token in the wider 2023 grid, failing source validation. The [preparer](transactions.py) now measures column spacing from the centers of the two printed Change headings, which lie six pitches apart. It checks quarter locations and parent year centers, the caption character inventory, both printed line IDs, the full row transcription, all signed workbook amounts and suppressions, cell coordinates, page numbers and rendering equivalence. Both source pairs passed. The [oracle checks](check_score.py) include deliberately incorrect signs, missing years, duplicate labels, swapped token evidence and false claims on withheld amounts.

[Exact overlap screening](overlap.json) found zero matches on file, page-token or grayscale-rendering digests among 17 previous groups including the temporal study, totaling 1,376 files and 1,951 pages. [Fact recurrence](recurrence.json) compares the source key with the four original direct investment releases. It matches normalized account, printed line and full period path. Of 1,478 figures, 738 have new keys, 246 have different amounts at earlier keys and 494 repeat a prior amount at the same key. All 494 repeats occur in Q3 2025. Q3 2023 has 578 new keys and 166 changed amounts. Report each release separately. Both use a familiar publication design and correlated economic series.

To reproduce the recurrence audit, run `python -B tools/bench/arb_lockedgov/recurrence.py "$WORK" "$PRIOR"` with the original arb_economic preparation root as PRIOR.

## Replay

Use Python 3.12, openpyxl 3.1.5, PyMuPDF 1.26.6, blake3 1.0.12, lxml 6.1.1, Poppler 25.03 and curl. Run from the repository root using fresh private locations. Preserve the original PDFs, workbooks, sliced pages, labels, source layouts and reader outputs outside the checkout.

```sh
umask 077
T=tools/bench/arb_lockedgov
sha256sum -c "$T/SOURCE.sha256"
python -B "$T/transactions.py" "$WORK"
python -B "$T/check_score.py" "$WORK"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture --jobs 2 \
  --pdfium "$PDFIUM" --create-output -o "$LAYOUT" --json
python -B "$T/score.py" "$WORK" --arm native "$LAYOUT" "$N" --arm finance "$LAYOUT" "$F" --arm decision "$LAYOUT" "$D"
python -B "$T/econ_pair.py" "$WORK" --arm native "$LAYOUT" "$N" --arm finance "$LAYOUT" "$F" --arm decision "$LAYOUT" "$D"
```

The optional overlap screen compares file, normalized page word and grayscale pixel digests with the prior groups listed by overlap.py. Exact screens can miss related sources and revised copies.
