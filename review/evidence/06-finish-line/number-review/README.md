# Local number review for searchable PDFs

Run this optional command on a PDF when a second reading of amounts, dates or identifiers is worth the time. It compares the invisible text layer with OCR of the printed page. It writes a JSON report to standard output. It leaves the source PDF and Librarian output unchanged. The ordinary parser does not run this check.

## Quick start

The tested environment was Linux, Python 3.12, PyMuPDF 1.26.6, pypdfium2 5.13.0 and Pillow 13.0.0. Install the Librarian CLI, a matching PDFium library, and Librarian's local Paddle OCR assets. Supply absolute paths in the three environment variables. Run the commands from this directory.

```sh
umask 077
python review.py input.pdf --binary "$LIBRARIAN_BIN" --library "$PADDLE_LIBRARY" > review.json
```

Use a fresh output pathname. Check that the process exited successfully and inspect notices and coverage before relying on the report. Keep the temporary directory and reports on protected storage. Rendered page images and intermediate OCR files contain source material. The default JSON omits the transcript and OCR strings. Use `--show-values` to reveal them to an authorized reviewer. Restrict diagnostic logs and any report with revealed values.

Add `--strict` when you want every original warning, including probable label damage. This mode is appropriate for high-consequence fields and unusual codes that can resemble ordinary words. The raw warnings remain visible in every profile.

Add `--recheck` for an extra read of low-confidence exact agreements. It needs Tesseract on PATH and the English data pack with TSV support. This applies to at most eight crops per page. The crop step costs additional time. An unavailable engine at startup fails the command when this option is selected. A timeout, unreadable crop, low-confidence crop, exhausted budget or differing value leaves a warning. Combining both options keeps every original warning with the additional evidence.

## Check numbers missing from the hidden layer

Add `--check-omissions` to compare in both directions. It reuses the same page OCR. Ordinary comparisons start from hidden numbers. This option also starts from each numeric box detected in print. An OCR box with no overlapping hidden candidate is marked `possible_missing_hidden_number`, even if the print reading has low confidence. The match uses position, so repeated values on separate rows can be reviewed independently. An overlapping value that already produced a forward disagreement receives a single forward warning.

The additional records appear in each page's `omissions` list. `flags` combines `forward_flags` and `omission_flags`. `raw_flags` includes both original warnings and any omission warnings. By default the extra check is off, the omission count is zero and the original warnings keep their meaning. Each unmatched box has a page location, review reason and OCR confidence. Value strings remain hidden unless you deliberately select `--show-values`.

```sh
python review.py input.pdf --binary "$LIBRARIAN_BIN" --library "$PADDLE_LIBRARY" --check-omissions > two-way.json
```

All modes now report `limitations`, document-level page counts by status and `coverage` on each page. `unavailable` means a usable pair of OCR words and hidden candidates was absent. Some of these pages can still have printed-only warnings. `limited` indicates notices that warrant a manual coverage check. `review` indicates a pending forward warning on a page without those notices. `partial` describes agreement within the sampled scope. Every status requires human judgment for critical numbers. Count and aspect checks are supplemented by a page-number check where available. Conflicting page ordinals abort comparison.

The omission scan can flag several boxes for one split amount. A single box can overlap several text slots. A displaced value can be flagged twice, once in each direction. On an image-only page the option can flag every printed number, since there is no hidden layer to corroborate the print. Individual OCR fragments can escape detection. If both layers omit a number, or an unrelated candidate overlaps exactly the same location, this method can miss it. The option checks positions and detector coverage. It does not verify field ownership.

## Review workflow

1. Read the top-level `flags`, `raw_flags` and each page's `notices`. A page with no hidden numbers, no usable OCR text, unsupported text directions or rotation needs a separate coverage check. A zero count alone cannot establish accurate transcription.
2. Inspect comparisons where `review` is true. The four entries of `bounds_pt` are left, top, right and bottom in PDF points from the top left of the displayed page. The `origin` describes the hidden text source. Use the original document image or another authoritative record to resolve each discrepancy.
3. The original reason is always retained. `different_digits` marks a digit mismatch. `different_symbols` marks a sign, punctuation or letter mismatch. `missing_print_digits` marks a position without readable print digits. `low_ocr_confidence` marks an exact agreement where the lowest available overlapping confidence is under 0.50. `agrees` means the two normalized readings match without that warning.
4. For complete visibility, inspect all comparisons whose `reason` differs from `agrees`. The `disposition` field explains why a raw warning has been set aside. A `probable_label` is an apparent alphabetic word with a pattern of damaged characters. A `corroborated_agreement` shows two OCR readings and the transcript agree after normalization. A `crop_check` records the optional crop outcome. No comparison edits the document.

## How the filter works

A legacy OCR layer can encode several ordinary words on a page with repeated digit substitutions. The original helper treated those words as numerical values. This version builds a small per-page list of repeated character substitutions. The list is forgotten after the page is processed.

A candidate must be a 4 to 48 character mixed token containing letters and digits with interleaved classes. A number, ordinary numeric suffix or prefix, sign, currency mark or decimal separator cannot meet that condition. An overlapping print reading with any digits also excludes the candidate. The visible OCR word must have comparable width, equal character length, the same letters at the same positions and confidence at least 0.50. It must consist of alphabetic Latin characters in ordinary word case. The page must contain at least three distinct matching spellings. Every substituted character pair needs support from a second distinct spelling. Repeating the same identifier adds no support. The filter does not change warnings for two different digit strings or symbol differences between numerical readings.

The optional second check runs on exact but low-confidence agreements. It reads a small grayscale crop with Tesseract. A crop qualifies when every word confidence is at least 80 on Tesseract's scale and its compact text equals the transcript. These are different engines' confidence scales.

## Limits

This is a review queue. Dense tables, absent or shifted text, unusually placed labels, damaged images, vertical writing, rotated text, transparency and mixed identifiers can defeat matching. The initial candidate detector can omit letter-heavy identifiers and some single-character codes. Normalization ignores spacing and applies Unicode compatibility normalization. It preserves significant punctuation and signs. A real alphanumeric identifier could match the same damaged-word pattern as a label. Use strict mode for complete raw warning coverage. Manual review remains important wherever wrong values have material consequences. Both readings can share an error. The comparison does not validate arithmetic, assignment to the correct field or truth of the printed value.

## Evidence

The published earlier warning scores concern `frozen.py`, SHA-256 fc1cef7d04f047452c8b9c9af9e21c651295e40bd879c878e505d21156e2b6de. Those tests used Librarian 10efe32 with its selective reader. The corresponding legacy comparator, helper and six-pair generator remain available as `legacy.py`, `frozen.py` and `frozen_paired.py`. The current operator entry point is `review.py`, SHA-256 6e48392f135d77a83a8f1c14d52da19ad562b894fcad3c803947fefdc5b71f4b. It adds the opt-in reverse comparison and explicit coverage. Current and previous smoke receipts record exact binary hashes. No benchmark reference, customer file or externally hosted inference was used. This is an optional Python helper.

The original development diagnostic had 16 synthetic forms with three hidden-layer variants and an image-only OCR counterpart per form. On the corrupted version, the previous helper produced 301 warnings, including 96 planted conflicts. The new default produced 97 warnings, with 96 planted conflicts and one low-confidence agreement. The optional cropped reader verified that agreement, leaving 96 warnings. The default caught all 48 stale values on plausibly incorrect transcripts and produced one additional confidence warning. Rechecking left 48 warnings. The same recheck resolved the original warning on the clean forms. The damaged-label rules were developed using this diagnostic.

The separately frozen study used 16 new forms and 48 generated PDFs. It included one and two columns, fuzzy and clean type, invisible values with no visible print, dates, signs, decimal changes, corrupted labels and altered identifiers. On the 16 degraded variants, 96 of 96 planted conflicts remained flagged. Other warnings fell from 135 to six. Workload fell from 231 warnings to 102, and warning precision rose from 41.6% to 94.1%. All 192 target fields were located. All 96 discrepancies on clear-label versions were flagged without an extra warning. Those 96 discrepancies repeat the degraded versions' altered fields. A single symbol warning remained on the 176 clean fields in every mode. These are synthetic checks from one generated family. More real-file testing is needed to characterize deployment behavior.

In both studies the previous and strict warnings matched. The studies reused one OCR reading per print image across equivalent hidden-layer versions. A separate full command check on six mixed-typography pairs kept all 18 altered fields flagged, with zero flags on 54 unchanged fields. The smaller CLI smoke check identified both planted conflicts. Eleven focused tests exercised label corroboration, strict mode, numeric guardrails, bounded crop checks, redaction and coverage.

A one-logical-CPU test alternated the complete previous and new default CLI on 12 matching PDFs after warm-up, with one command per file and local OCR. Previous total 26.75 seconds. New total 25.27 seconds, median 2.05 seconds per file. The largest child peak across both versions was 338 MiB. Seven files ran faster and five ran slower. The paired 95% bootstrap interval for relative elapsed-time change spans a 13.6% reduction to a 3.1% increase. Treat this as a small shared-host timing check with uncertain speed difference. Timing excludes optional crop checks. Ordinary parser execution is unaffected.

## Additional coverage checks

The forward replay in `evidence/forward_replay.json` tested the current helper on the cached synthetic image-only layouts from 10efe32. Default, strict and optional crop modes each reproduced every previous forward comparison and decision across 780 candidates on 48 PDFs. Enabling the reverse pass left forward decisions unchanged. There were no new omission alerts on these already-populated layers. The previously reported precision and elapsed times remain tied to the earlier helper.

In the matching diagnostic, one extracted hidden candidate was masked in memory at a time. This simulated 192 omissions across the same 16 clean forms. Every omission produced at least one warning overlapping the withheld position. No added warnings landed elsewhere. The 192 masks generated 236 box warnings. Twenty-eight masked fields triggered multiple fragments. This is a controlled comparator check with repeated sources. The source PDFs were unchanged.

The separate one-page CLI check uses a newly generated scan with one actual hidden entry missing. The same amount is printed on a different row, allowing an independent check of spatial matching. Another entry has a different reference number. The new helper located both issues with exactly two warnings and no leaked value strings. The operator helper hash and tested panel binary hash are in `evidence/omissions_smoke.json`. Twenty-three focused tests passed, including repeated values, offsets, missing print, shared boxes, an unavailable transcript, confidence, redaction and ordering errors.

The earlier frozen checker ran three further CLI smoke cases on the same panel binary. It detected two altered fields, exposed absence of coverage on a blank PDF, and returned an error on a non-PDF with a PDF filename. The latter emitted a Python traceback on standard error and no JSON. Treat a failed command or absent report as unverified input. Cleartext paths can occur in diagnostics. Rendering and primary OCR lack an overall timeout and can use substantial temporary space on large documents. Apply external time and resource limits before running unattended. See `evidence/frozen_release_smoke.json`.

## Reproduction

The supplied aggregate results live under `evidence/`. Use a fresh working copy of this directory for each complete reproduction. Keep private outputs and real-world values outside version control. The tests require ReportLab 4.4.10, Tesseract with English data, Linux and the listed Python libraries. The development generator also uses Liberation and DejaVu fonts at the locations in `legacy_corpus/generate.py`. The font and input hashes are pinned. Exact results depend on the tested assets and versions. The generated files belong to the workspace, and the test programs refuse to overwrite existing studies. Keep Python assertions enabled.

```sh
python -m unittest -v test_review test_omissions
python omissions_smoke.py --binary "$LIBRARIAN_BIN" --library "$PADDLE_LIBRARY" --output omissions.json
python cli_release_check.py --binary "$LIBRARIAN_BIN" --library "$PADDLE_LIBRARY" --review frozen.py --output smoke.json
python self_test.py --binary "$LIBRARIAN_BIN" --library "$PADDLE_LIBRARY" --recheck
python paired.py --binary "$LIBRARIAN_BIN" --library "$PADDLE_LIBRARY"

python replay.py --binary "$LIBRARIAN_BIN" --library "$PADDLE_LIBRARY"
python diagnose.py predict
python diagnose.py score
python verify_unchanged.py --output forward.json
python mask_replay.py --output masks.json

python prepare_audit.py
python audit.py predict --binary "$LIBRARIAN_BIN" --library "$PADDLE_LIBRARY"
python audit.py score

taskset -c 0 python timing.py --binary "$LIBRARIAN_BIN" --library "$PADDLE_LIBRARY"
python relative_time.py timing.json
```

These commands exercise the current helper. To reproduce the earlier published scores in a separate fresh scratch copy, restore `frozen.py` as `review.py` and `frozen_paired.py` as `paired.py`. Run the earlier paired, replay and audit commands without the new omission-specific commands. The earlier standalone hashes and timings in evidence refer to those frozen files. Changing the release or layout version can alter generated hashes.

Select an available CPU number for taskset. The measured study used CPU 8. Each prediction step seals the generated cases and output decisions before the score step opens truth. The repeated CLI timing requires the regenerated predictions from the second study. `legacy.py` is the earlier comparator, included for reproducibility. The operator entry point is `review.py`. The numeric tests create temporary local scans and redacted comparison records. The kit excludes external engines, original images, raw predictions and ground truth files.
