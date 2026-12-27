# Five-language OCR transfer check

This control covers Hindi, Tamil, Telugu, Thai and Korean. Its 15 pages use public material from the [Office of the High Commissioner for Human Rights](https://www.ohchr.org/) via the [Aalto UDHR collection](https://research.ics.aalto.fi/cog/data/udhr/) and [Titus Wormer’s udhr 6.0.0](https://github.com/wooorm/udhr). The Aalto citation is Vatanen, Väyrynen and Virpioja (2010), Language identification of short text segments with n-gram models, LREC. The script pins seven downloads by SHA-256.

Four archival samples are manually selected excerpts from scanned pages. Three contain titles or section headings. The Thai sample includes the first preamble paragraph. Their labels use visually matched Unicode text, with some uncertainty from the print quality and edition. The fifth sample uses the first page of the original Korean PDF, rasterized after confirming its text against Aalto’s checked transcription. Korean contributes 605 of 914 reference characters to the archival result. That score includes Markdown syntax as generated and excludes whitespace.

Ten further sheets use rendered passages with exact labels. Each of the five prefixes and five endings appears twice. One page keeps the language throughout. A second page changes script at the panel boundary. The pair shares identical pixels for the ending. Prefixes contain 46, 49, 51, 54 or 57 lines of lower-resolution text, followed by 9 to 13 sharper lines. OCR can split and merge regions, so the observed internal batch position may vary. The score assigns every visible word to the nearest expected row by vertical center, sorts left to right and counts character insertions, substitutions and deletions after NFC normalization and whitespace removal. Each arm has 257 prefix rows and 55 ending rows.

Compare each aggregate across candidate builds on the very same generated PDFs. Adjacent pages share source material and pixel panels. Use these data for directional transfer and regression checks. The effective number of independent script changes is five. Unknown model exposure to the UDHR is possible.

## Reproduction

Use fresh private scratch folders on Linux. The original run used Pillow 13.0.0 with RAQM, PyMuPDF 1.26.6 and Debian Noto Sans and Serif fonts including CJK. The manifest records exact input and font hashes. Set CLI to the desired binary, LIB to the engine library including all five script recognizers, and use up to four permitted CPU cores. Run the same profile on each build.

```sh
set -eu
umask 077
python3 -B transfer.py make trial
mkdir -p no-tools
PATH="$PWD/no-tools" "$CLI" --library "$LIB" parse trial/input -o output \
  --pdfium "$LIB/engines/pdfium/lib/libpdfium.so" --create-output \
  --json --words --furniture --link-labels --jobs 2 --ocr=selective >private-status.jsonl
python3 -B transfer.py score trial output > aggregate.json
```

Check all 15 parser statuses and any fallback notes before using the score. Preserve the aggregate JSON only. Keep generated PDFs, labels, parser reports and output files private.
