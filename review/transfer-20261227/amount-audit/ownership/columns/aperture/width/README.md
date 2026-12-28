# Paired width check for PR 136

This is a secondary development check on every one-page original in the prior grid reserve. The eight pages were already known. They include Garamond, Arial Narrow, Times New Roman, Myriad Pro and other fonts. The test exchanges every 1 and 7 in each page's Unicode mappings. It includes dates, identifiers and page text. The target counts use the unmodified PDFium character at the same index. The experiment measures recovery of controlled changes relative to the source text. Individual digits share font maps and the original text may itself contain errors.

The script reuses the public reserve CMap editor. For simple fonts without a map it inserts two explicit destinations. During preparation, a full WinAnsi map changed 18 other letters on u002, which prompted the sparse version before scoring. The editor verifies the unchanged PDF objects and streams. Full-page MuPDF RGB at 144 dpi must match exactly. PDFium must preserve every character index, change every 1 and 7 as specified and leave all other characters unchanged. The number of targets must match the MuPDF text trace count. The script writes the complete answer key before invoking either CLI.

## Replay

Prepare the five public and three control pages from the existing grid reserve instructions. Use PyMuPDF 1.26.6, Pillow, a local PDFium shared library and two compiled CLIs. Set LIB to a local Librarian library directory and PDFIUM to the shared library file. Supply the original one-page directories as PUBLIC and CONTROL. Run from this directory with OUT pointing to a scratch directory.

```sh
python -B width.py "$RESERVE" "$OUT" "$PUBLIC" "$CONTROL" before="$BEFORE" after="$AFTER"
cmp "$OUT/truth.json" truth.json
cmp "$OUT/before.json" before.json
cmp "$OUT/after.json" after.json
```

RESERVE is the directory review/transfer-20261227/amount-audit/ownership/columns/grid/reserve. Use the standalone native digit audit without options beyond the local paths. The older build uses ea42dd8, whose standalone witness.rs is byte-identical to the PR base 7fca363. The candidate incorporates 3b3b1c7 and the Kepler sign work. Its standalone digit implementation matches the PR head, with added unit tests. These builds also span unrelated changes elsewhere in the project. Keep the same PDFium library for both.

In each result, missing lists target indices that generated no finding. Wrong records proposals at the wrong value and outside lists findings on other indices. Coverage uses the audit's page counters. The control count includes every flag raised on the unmodified page.

## Results

The initial candidate run invoked the native witness::audit function in a local harness using the same PDFium library. Replay through the complete CLI with the command above. Both readers recovered exactly the same 759 of 1,058 changes. They recovered 482 of 694 printed ones and 277 of 364 printed sevens. Each withheld 299. Neither proposed any wrong replacements at the targets, raised any outside flags or flagged any original control. The compact score files match byte for byte.

The Arial Narrow page u002 had all 337 recovered. The Garamond page u205 had 42 of 188. Page u405 had zero of 135. These two pages account for 281 of the 299 misses. The experiment leaves genuine unknown mapping errors and performance on unfamiliar fonts open.

A follow-up check after scoring found that PDFium reports 589 of 591 native digits on u405 at 360.00001 degrees, including 134 of the 135 targets. Both standalone readers sampled two digits. The standalone angle gate excludes those near 360 degrees before shape classification. The cell reader already accepts that angle. The other seven pages had all native digits at zero. To reproduce the angle check, run this in the same shell with OUT as the scratch directory containing the eight swapped PDFs.

```sh
T="$OUT" python - <<'PY'
import ctypes as c
import math
import os
from collections import Counter
from pathlib import Path

lib = c.CDLL(os.environ['PDFIUM'])
lib.FPDF_InitLibrary()
ptr = c.c_void_p
lib.FPDF_LoadDocument.restype = lib.FPDF_LoadPage.restype = lib.FPDFText_LoadPage.restype = ptr
lib.FPDFText_GetCharAngle.restype = c.c_float
for file in sorted(Path(os.environ['T']).glob('*.pdf')):
    doc = ptr(lib.FPDF_LoadDocument(bytes(file), None))
    page = ptr(lib.FPDF_LoadPage(doc, 0))
    text = ptr(lib.FPDFText_LoadPage(page))
    for digits in ('17', '0123456789'):
        print(file.name, digits, Counter(round(math.degrees(lib.FPDFText_GetCharAngle(text, i)), 5)
              for i in range(lib.FPDFText_CountChars(text)) if chr(lib.FPDFText_GetUnicode(text, i)) in digits))
    lib.FPDFText_ClosePage(text)
    lib.FPDF_ClosePage(page)
    lib.FPDF_CloseDocument(doc)
PY
```

## Full-turn follow-up

The default native digit audit now accepts near-upright text on either side of zero, including PDFium angles near a full turn. Run the same command with an additional `turn="$FINAL"` argument and compare the output with turn.json. It recovers 134 of 135 substitutions on u405 and leaves the other seven page scores unchanged. The total becomes 893 of 1,058. No flags occurred on the eight original pages. See [the independent screen](turns/README.md) for the subsequent test with three new publishers.
