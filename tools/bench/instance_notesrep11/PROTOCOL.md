# Independent parent note replication

This replication retains the two consecutive page design and the two physical account probes of [the initial study](../instance_notes11/PROTOCOL.md). Each new bank report supplies one parent slice and one consolidated slice. The cash statement occupies page two in each slice. The first page contains the parent qualifier for each parent case. Treat company, reporting scope, signed value, account, period, printed scale and amount location as separate evidence. Preserve missing and withheld outcomes in the denominators.

## Source selection

I screened archived print for parental qualifiers and an adjacent cash statement and sought the corresponding consolidated statement. The purposive selection requires the issuer name, a parent qualifier, printed years and scale, net income and operating cash flow. [Selection](selection.json) fixed the three reports and all six page pairs after the heading screen, before building the amount references. Its SHA256 is 40c429f6da375ba6fe3b08f53de535ed9a3cbc11d8f0764ba85e29521d76fb39. No reader predictions entered selection or keying. [Verification](verify.py) checks every enrollment against the original source and page numbers. All six pairs remain in the study.

| Report | Archive | Parent pages | Consolidated pages | Reason for inclusion |
| --- | --- | --- | --- | --- |
| Timberland Bancorp | A 95 | 125,126 | 82,83 | September year-end, three periods, Note 18 on the preceding page. The second page repeats the group name in its running header. |
| 1st Colonial Bancorp | B 1 | 44,45 | 9,10 | Two periods, Note 19 on the preceding page. The statement caption is a sentence with inline dates. |
| First National Corporation | A 105 | 99,100 | 53,54 | Two periods, repeated parent-only title on the second page. This is a local positive control. |

The two preceding-page cases print the issuer as part of a group name at the top of the first page. The note qualifies the parent and the reference marks the issuer substring separately. Consolidated controls use the printed group title or company name and the consolidated statement heading. Grade attribution independently. The controls share issuer, scale and period with each parent schedule, and every matched net income value is identical across reporting scopes. All seven matched operating totals differ. Parent statements contribute 14 amounts, consolidated statements another 14. The [source checks](verification.json) cover 12 account rows on six cash statement pages.

The public reports came from [archive A](../instance_dots9/acquisition.json) and [archive B](../instance_dotrep9/acquisition.json). The earlier archives were screened for unrelated features. The [overlap checks](overlap.json) found zero matching issuer CDN numbers, source hashes or source URLs across 29 preceding registration files. The page signatures for the six slices had zero exact matches on file hash, normalized tokens or thumbnail hash against 297 financial PDFs, 200 DP inputs and 1,010 ParseBench files. The observations sample three new banking issuers with related templates. Treat the issuer as the independent unit.

## Source validation and reproduction

The [reference builder](prepare.py) and [input manifest](inputs.json) use the initial study's anchor checks. A first preparation stopped at a repeated date on 1st Colonial's narrative heading. The period search now starts one text line tolerance (3.5 points) below the title origin. This removes the title itself from the column year search, including rounding variance in its top coordinate. The full title is checked separately. All 12 source and slice page rasters agreed exactly under Poppler. Independent preparation with the same source files reproduced the slice bytes and private key bytes. Each marked amount has a label and aligned printed period. Each statement uses thousands. The manifest contains geometry and hashes. Keep the references, PDF bytes and individual values private.

Use Python 3.12, PyMuPDF 1.26.6, blake3, curl and Poppler as in the initial study. Run from the repository root with a private fresh WORK directory. Optional preselected originals go under WORK/raw using the manifest filenames. Give the reader the contents of WORK/pdfs. Keep the key and registration out of the reader environment.

```sh
set -eu
umask 077
P=tools/bench/instance_notesrep11
sha256sum -c "$P/SOURCE.sha256"
python -B "$P/prepare.py" "$WORK"
python -B "$P/verify.py" "$WORK" | cmp - "$P/verification.json"
bash tools/bench/forensic_witness/frozen.sh "$WORK" "$NATIVE" "$PARSER" "$PDFIUM" "$RECORDS"
```

For [overlap](overlap.py), supply the paths from the initial note study's comparison and append its eight PDF slices as one additional history directory. Use this study's WORK directory for candidate inputs. The archived comparison uses cached signatures for earlier panels and newly measured signatures for later ones.
