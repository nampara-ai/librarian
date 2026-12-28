# Kepler · PDF font mapping trial · 27 December 2026

**Use the named-digit repair for review. Keep local OCR available for anonymous subsets.** The four development pages with tabular digits went from 0/64 to 64/64 exact printed values. On eleven fresh original pages, the fast reader stayed at 273/303. The new code fixed 60/84 amounts after a controlled corruption of three fresh pages. It left 24 plausible wrong amounts on the third page. That is the current limit of the evidence for transfer.

[Decision record](PLAN.md) · [Reproduction](RUN.md) · [Scores](results/scores.json) · [OCR](results/ocr.json) · [Regression](results/regression.json) · [Run receipts](results/receipts.json)

## What changed

The bank PDF has an explicit list of character codes and named glyphs in the Type 1 font's Differences array. Its ToUnicode map uses a different numbering. A glyph named two.tnum prints 2 and can extract as punctuation. The example mortgage opening row now reads 259, 349, 580, 1,188, 220, 306, 455, 981 in eight separate cells. The negative figures retain parentheses.

[The native probe](../../../crates/librarian-native/src/parse/named_digits.rs) needs all ten distinct decimal names with a unique assignment per code. The parser recognizes ordinary names, a limited set of figure-style suffixes and single ASCII Unicode glyph names. PDFium expands object streams into a disposable in-memory copy. The reader follows its canonical cross-reference offsets, adds temporary ToUnicode streams for the eligible fonts and asks PDFium to label the codes. A second marker range verifies that a label came from the probe. The original supplies the character indices, glyph boxes, paint and document. Changes require the same origin, positive tight box, font name and an unambiguous position. The implementation writes no PDF. The native words it changes carry reread=true in the words export. That marker records a second reading. The input PDF remains the source for inspecting a conflict.

A complete, consistently misnamed digit set could still mislead this approach. The geometry checks establish which printed glyph is being described. Glyph names provide the semantics. The code has no independent shape classifier. An ASCII digit disagreement can be overridden. Treat the flagged values as candidates for verification before financial use. An unflagged value may also be wrong.

## Trial results

| Fixed panel | Base | Candidate | Interpretation |
| --- | ---: | ---: | --- |
| Four Scotiabank development pages | 0/64 | 64/64 | 48 amounts or rates and 16 references. All 13 negatives exact. |
| Ten fresh original reports, 411 pages, 253 labelled cells | 223/253 | 223/253 | Equal results in the full files and the ten one-page projections. |
| Additional original report, one page | 50/50 | 50/50 | Novartis 2024, including 17 tabular readings. The panel also contains Novartis 2025. |
| Remove seven ToUnicode references on three fresh pages | 84/84 | 84/84 | The baseline already handled the missing maps. |
| Give those maps plausible wrong digits | 0/84 | 60/84 | Julius Baer and Novartis recovered 30/30 each. The British Columbia audit page stayed wrong on 24/24. |
| Synthetic conflicting mappings | 0/360 | 216/360 | All covered plain, tabular and lining names recovered. Opaque names and Unicode names with an unsupported alternate suffix remained wrong. |
| All 78 synthetic variants | 720/1,872 | 936/1,872 | Zero lost correct values. 144 wrong amounts and 792 unreadable placements remain. |

The rows overlap. The repeated placements come from three synthetic text sets and one layout. The synthetic intervention held the printed pixels fixed in both MuPDF and Poppler. Each public-page intervention preserved its source raster at 144 dpi in MuPDF. The controlled wrong-map arm was added after the removal test with the parser frozen. It changes 128 digit destinations across the same seven CMaps. Its result cannot estimate the prevalence of broken maps. The search for the main natural panel tried 178 URLs and obtained 92 distinct PDF hashes. It found two usable .tab sources and one .w source with valid maps. It found no .tnum example. Suffixes and the ten-digit requirement stayed fixed after opening the panel.

The two unresolved Nestlé values share scoring windows with adjacent printed numbers. Each window contained two numbers and failed the exact single-value requirement. The other 28 unresolved positions come from one Newfoundland and Labrador statement with a Type 0 map that produces private-use characters.

## Galileo's second failure mode

The 165-page ParseBench 2 development comparison changed Markdown and page evidence on five pages. Four belong to one Scotiabank report. The fifth is a partial repair on a Liebherr report. Its bold font names all ten digits with the .tf suffix. The regular font declares nine and remains damaged. An independent visual check of the extra page found 610, negative 43, negative 83 and 7,869 in the repaired positions. These retrospective checks are excluded from the 64. The remaining 160 pages were unchanged. A diagnostic screen found 28 pages with broad or local subset faults alongside the four tabular pages. Galileo's original list of 32 has not been verified. The official holdout stayed closed.

The anonymous Type 0 examples still require a different reading. For the three selected development examples including Galileo's Home Depot phrase, the fast baseline gave 0/42 values at their positions. Existing selective OCR gave 41/42 values and 5/26 explicit rows. Standard OCR with all structure models gave 41/42 values and 21/26 explicit rows. In one Teck cell a printed dollar sign became an 8 with OCR confidence 0.979. It appeared after 986 in the preceding column. All 42 values can be found somewhere in the Markdown. A text search would have missed this fault.

On the fresh broken statement, existing selective OCR recovered all 28 values in both builds. The first scorer counted the retained, excluded private-use records alongside OCR words and failed all 28. The follow-up visible-only scorer drops excluded and hidden evidence. Both results appear in [the diagnostic record](results/ocr.json). The two Nestlé cells still failed. These post hoc OCR checks cover two selected pages. The native comparison above uses the frozen all-word scorer.

## Cost and scope

The first lock at 87dc40f raised peak RSS on the eight-file official regression batch from 142,024 to 1,203,824 KiB. A separate PDFium save of the 248-page report reached 1,152,112 KiB. The small compressed file declared 97,816 objects. The hardened version at 428391b screens the source trailer before invoking the serializer. The batch then peaked at 145,924 KiB. These are individual shared-host observations. Wall times vary greatly. No speedup claim follows.

The file-based path considers regular PDFs up to 16 MiB and 256 pages with an apparent trailer size of 1 through 8,192 objects. The writer caps its serialized copy at 16 MiB. PDFium's internal allocations have no hard bound from this code. Each candidate page has a character limit and an 8,192-position marker budget. Unsupported, incomplete, ambiguous or oversize cases retain the original extraction. The public pdf_input helper with an already-open document has no file preflight and retains its former behavior. The change targets the file parser used by the CLI.

After the initial score the code gained the preflight, allocation limits, two-range marker check and reread flag. There was no change to the accepted glyph names or decimal coverage rule. Every scored primary outcome matched the first run. The earlier 74-file transfer set and three Unicode checks retained identical Markdown, page evidence, document layout, fonts and outlines on 724 pages. Four focused Rust tests and three synthetic scorer checks passed. The runs used Linux and local CPU engines. Full-workspace Cargo tests and Mac measurements remain outstanding.

**Root handoff.** Review both native commits together. Use a fresh independent visual witness for digit disagreements, especially fonts with opaque or incomplete names. Keep excluded glyph records distinct from visible OCR words. Measure exact signed values, their positions, and complete table rows separately before promoting this path.

[Development sources and visual checks](development/SPOTS.md) · [Fresh sources](public/methodology.md) · [Control](control/README.md) · [Synthetic design](synthetic/README.md)
