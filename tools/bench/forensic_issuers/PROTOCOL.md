# Comparative cash-flow statements

The preparer chose four accessible public company reports and transcribed the original native PDF pages independently of the tested readers. The study retains all five chosen pages. Two schedules share a company and report. Each statement shows 2023, 2022 and 2021 in millions. The sample emphasizes dense accounting parentheses and comparative years. It cannot estimate population rates. Source availability affected selection. Several requested annual reports failed to download.

| ID | Annual report | Physical page | Eligible | Negative |
|---|---|---:|---:|---:|
| c000 | [Polaris](https://www.annualreports.com/HostedData/AnnualReportArchive/p/NYSE_PII_2023.pdf) | 49 | 116 | 51 |
| c001 | [Berkshire Hathaway consolidated](https://www.berkshirehathaway.com/2023ar/2023ar.pdf) | 98 | 105 | 45 |
| c002 | [Berkshire Hathaway parent](https://www.berkshirehathaway.com/2023ar/2023ar.pdf) | 145 | 57 | 25 |
| c003 | [Wells Fargo](https://www.wellsfargo.com/assets/pdf/about/investor-relations/annual-reports/2023-annual-report.pdf) | 98 | 95 | 42 |
| c004 | [JPMorgan Chase](https://www.jpmorganchase.com/content/dam/jpmc/jpmorgan-chase-and-co/investor-relations/documents/annualreport-2023.pdf) | 208 | 116 | 52 |

## Reference and freeze

The input manifest records source SHA-256s, physical crop bounds for scoring and a lock on the complete answer ledger. Each reader receives the whole single-page PDF with identical MuPDF rendering to the original page. Only the evaluator sees the answer key, column cuts and row ranges. The preparer set these coordinates from the printed reports. PyMuPDF supplies the position and text of each amount. Poppler must independently reproduce every selected complete row in order including label, punctuation, signs, currency and dash markers after whitespace normalization. The printed account and amount must share a line. Source transcription can inherit errors in the native text layer common to both libraries. This measures fidelity to the printed statement. There is no separate external audit of the underlying figures.

The five pages contain 546 signed figures under labeled lines within the selected ranges. The unlabelled extra total beneath the consolidated Berkshire reconciliation is outside the ranges. The main endpoint includes 489 amounts, of which 215 are negative. Repeated row labels account for 57 unscored figures. Each of 18 dash positions under unique row labels is monitored separately. Never use the answers for reader selection. Freeze tools and arms before inspecting any scores. Later changes turn these cases into regression material.

The [overlap screen](overlap.json) found no matching file, page token multiset or 96-pixel grayscale digest among the 200 DP-Bench and 1,010 ParseBench documents. Altered derivatives and similar templates can survive these checks.

## Scoring

The primary measure divides exact signed decimal assignments by eligible targets. A key is the source page, unique normalized row label and fiscal year. Normalize labels with NFKC, case folding and retention of ASCII letters and digits, preserving note numbers. Each column path must identify exactly one distinct four-digit year within the three displayed years. Other path text is allowed. Currency, scale and complete heading hierarchy are outside this endpoint. The year-alone diagnostic measures a path consisting of one normalized year.

Wrong, multiple, exact and unassigned partition the denominator. Multiple claims fail the key even when one is accurate. Outside claims, amounts at dash slots and duplicate extras remain visible. Physical diagnostics independently test cited digit centers against MuPDF amount rectangles. A located claim can disagree with the physical amount or flip its sign even when its declared owner is incomplete. Unlocated claims receive no physical interpretation. Exact_supported additionally requires unique word references and reconstruction of the signed number from cited words in its expected rectangle within one point. Synthetic mutations in verify.py exercise these counters independently from the experimental readers.

## Replay

Use Python 3.12 with PyMuPDF 1.26.6, blake3 1.0.12, Poppler 25.03 and curl. Retain archives, single-page inputs, keys, logs and projections privately. An original PDF may be supplied in WORK/raw under the manifest filename. Verify digest agreement. Use the common native Fast layout and records projection contract. The second arm shares the first arm's exact layout directory.

```sh
umask 077
T=tools/bench/forensic_issuers
sha256sum -c "$T/SOURCE.sha256"
python -B "$T/prepare.py" "$WORK"
python -B "$T/verify.py" "$WORK"
python -B "$T/overlap.py" "$WORK" "$DP" "$PARSEBENCH"
"$EXE" --library "$LIBRARY" parse "$WORK/pdfs" --plain --words --furniture \
  --jobs 2 --pdfium "$PDFIUM" --create-output -o "$LAYOUTS" --json > "$WORK/parse.log"
python -B "$T/score.py" "$WORK" --arm base "$LAYOUTS" "$BASE" --arm candidate "$LAYOUTS" "$TEST"
```
