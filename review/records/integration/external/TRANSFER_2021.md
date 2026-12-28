# 2021 annual filing transfer test

**Result.** The baseline and candidate recovered the same fields on every paired measure. On this sample the candidate preserved the baseline's performance. The peer comparison measures a capability common to both builds.

We selected 20 SEC 10-K filings with reporting periods ending in 2021 and verified all 20 companion workbooks. Each CIK was absent from the 108 prior trial issuers. We fixed the issuer list and unit rule before obtaining the annual filing pairs. Before predictions we hashed the original files, expected values, extracted HTML regions and scoring modules. Independent preparation reproduced both sets of HTML answer keys and the workbook occurrence digest. All 20 workbooks and 19 issuers' eligible HTML regions contributed to the denominators. One annual report had zero selected HTML fields. The issuer list includes it.

## Supplied HTML table regions

Both tools received the same original table regions. A logical hit requires a unique normalized label, applicable section, complete header path and signed displayed amount. The second reader shared the first reader's receipt-checked Librarian layouts. A separate control removed inline XBRL, masked input names and preserved text, order and cell spans across 70,920 cells. The candidate and the pinned TableXtract checkout each reproduced their own decoded table output on all 510 regions after that change.

| Metric | Eligible | First | Second | TableXtract |
| --- | ---: | ---: | ---: | ---: |
| Logical fields, USD millions | 8,889 | 7,844 | 7,844 | 5,395 |
| Logical fields, USD thousands | 1,540 | 1,347 | 1,347 | 1,334 |
| Logical fields combined | 10,429 | 9,191 | 9,191 | 6,729 |
| Regions with all logical fields | 510 | 427 | 427 | 298 |
| Logical fields corroborated by workbook | 7,454 | 6,645 | 6,645 | 4,935 |
| Strict row, slot, sign and path | 10,429 | 9,273 | 9,273 | n/a |
| Strict position and emitted figure | 10,429 | 9,197 | 9,197 | n/a |
| Logical, strict position, figure and declared label | 10,429 | 9,126 | 9,126 | n/a |

The pooled logical rates were 88.13% for either Librarian reader and 64.52% for TableXtract. The field-weighted difference of 23.61 percentage points was concentrated in USD millions. Librarian recovered 2,874 fields the peer missed. TableXtract recovered 412 fields Librarian missed. Both missed 826 and recovered 6,317 in common. At the issuer level Librarian led on 8, tied on 2 and trailed on 9. The USD-million group yielded a 27.55 point pooled advantage across 15 eligible issuers, with an issuer resampling range of 7.94 to 49.40 points. The four USD-thousand issuers yielded a 0.84 point difference, with a range of -6.50 to 8.59 points. The ranges are descriptive 95% bootstrap intervals from 10,000 resamples of whole issuers within each group.

All 10,429 eligible signed amounts appeared at the expected row and slot in both Librarian readers. Full header paths were correct for 9,340 and strict matches including required section identity reached 9,273. Both readers had 103 ambiguous logical fields and zero wrong values at uniquely resolved logical keys. For 65 logical matches the emitted figure failed the additional support requirement. A downstream client requiring all four checks could use 9,126 fields, or 87.51%. Of 266 arithmetic checks, 51 had nonzero residuals. The readers marked 143 tables with unchecked totals. Those checks remain review signals.

## Native workbook audit

Both readers recovered the same 25,563 of 26,191 selected numeric cells at their physical addresses, or 97.60%. These included 16,681 of 17,015 occurrences with repeated label and date keys, or 98.04%. The 628 unsuccessful cells comprised 605 lacking a confirmed label or heading and 23 lacking a single figure. The scoring script stopped at the first failed condition per cell. No additional cell reached an explicit value mismatch.

In a separate lookup by workbook-wide unique label and end date, both readers matched 8,925 of 9,176 keys. The other 251 were missing. Each reader supported 8,882 matches with a declared label and strict figure. The two workbook measures overlap.

## Scope

This targeted comparison covers selected USD financial fields from supplied HTML tables and complete native workbooks. Each workbook and annual report share an underlying submission. Eighteen source headers contained a Workiva marker, one contained ActiveDisclosure and one remained unidentified. The sample tests period and issuer transfer with substantial template reuse. The scores leave extra predictions, table discovery, scans, OCR, PDF reconstruction, latency and unselected fields unmeasured. The data support a field-weighted comparison on these specific inputs. They do not establish superiority across issuers or general business documents.

[The machine-readable report](results.json) contains paired counts by group and both binary digests. See [the locked protocol](PROTOCOL.md), [selection](selection.json), [reference counts](preparation.json) and [reproduction commands](REPLAY.md). No raw filings, extracted records or per-issuer predictions are included.
