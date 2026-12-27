# Public trial balances

This small external diagnostic tests placement in sparse debit and credit columns using six complete public PDF pages from two publications. Source choice was deliberate and followed discovery of a problem in synthetic ledgers. Selection and labels preceded the comparison runs. The evidence is diagnostic and template-specific. No private firm or customer documents are used. Preserve original publication links and keep downloaded PDFs outside the source tree.

* [National Institute of Open Schooling, Accountancy, lesson 10, Trial Balance](https://cdn.nios.ac.in/cms/documents/2020/Jun/29/320EL10.pdf), PDF pages 8, 16, 18 and 20. The trial balances on 8, 18 and 20 have vertical rules with no rules separating consecutive entries. They have 42 named rows and 43 amounts. Page 16 has a label with no visible amount, so its nine rows and eight amounts form a separate control. These are published teaching examples.
* [Philippine Social Security System, 3rd Quarter 2024 Financial Statement and Trial Balance](https://www.sss.gov.ph/wp-content/uploads/2024/11/3rd-Qtr-2024-Financial-Statement-and-Trial-Balance.pdf), PDF pages 5 and 6. The report of actual public financial activity uses a borderless body. It contains 97 account rows with 96 amounts and an intentionally preserved empty pair of numeric cells.

An evaluator transcribed the printed cells by eye from rendered originals. Names are represented by the first 20 hex characters of the SHA-256 digest of NFKC case-folded alphanumeric text. Both sides of every trial balance sum to the printed total. The lesson totals are 211500, 100000, 203400 and 157300. The two-page report totals 1321032357249 on each side. This check cannot catch every label or row transposition. A second human review would strengthen the transcription. Empty printed cells remain empty. Final balance lines, including the last line on lesson page 20, are used solely for reconciliation.

Scoring examines all three-column tables on each page. Each expected label must occur exactly once as the first cell of an unmerged three-cell row. A repeated or unrecognized label receives zero. Exact-row credit requires the two numeric cells to agree, including blank positions. Amount credit requires the correct amount in the correct column with the correct label. Well-formed western thousands commas are optional. Parentheses remain significant. Wrong-side counts require the exact amount on the opposite side with the requested side differing. Other mistakes can also cause loss of credit. This is a targeted recall measure. It leaves extra unrelated rows, headers and global reading order unscored. Adjacent tables may contribute duplicate candidate labels. Page copying preserves original page content and coordinates. Cross-page context is outside this test.

## Private labels

Store the key outside Git. It contains one section per page in the source order listed above. Use an ASCII bracketed heading for each page, consisting of the source key and the two-digit page number, e.g. `[nios08]`. Each following line holds the normalized label digest, one space and the two amounts separated by a slash in debit/credit order. Omit grouping commas, retain parentheses and leave each blank side empty. Use Unix line endings and a final newline. The scorer checks the whole-file digest and both balance totals. Download and page preparation work independently of scoring.

## Repeat

Use Python 3.12 with PyMuPDF 1.26.6, curl and an empty scratch folder. B points to the absolute path of public_ledgers.py, with ledger_keys.txt in the scratch working directory. APP, LIB and PDFIUM point to the executable, library and engine.

```sh
umask 077
python3 -B "$B" --prepare pdfs
taskset -c "$CPU" "$APP" --library "$LIB" parse "$PWD/pdfs" -o "$PWD/out" --pdfium "$PDFIUM" --create-output --words --furniture --link-labels --jobs 1 --json > status.jsonl
python3 -B "$B" --score out > aggregate.json
```

Set CPU to an available logical CPU number. Repeat with `--ocr=standard --structure=all` appended to the parse command. Use a different output directory per build and mode. Keep the raw inputs, exports and per-file logs private. Preserve the source digests and report the ruled, blank-row and borderless groups separately. Reusing these pages to tune the parser changes their status to regression controls.
