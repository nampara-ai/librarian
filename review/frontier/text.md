# Workstream: text and formatting

Read S/COMMON.md and AGENTS.md first. Worktree: `git -C /home/user/librarian worktree add S/wt-text -b work/text claude/sleepy-galileo-wvmojh`.

Dev numbers of the engine without OCR or models: ParseBench 1 text_content 0.737, text_formatting 0.510; ParseBench 2 text
0.576 (native pages 0.847, scans 0.160), formatting of text pages 0.642 (native 0.865), headings 0.957, underline 0.919,
strikeout 0.715. With `--ocr=careful` the earlier branch reported 0.874/0.743 on ParseBench 1. Leaders: OCRia-1 text 0.903,
LlamaParse formatting 0.945 and text 0.909 on ParseBench 2, LightOnOCR-3 text 0.888.

1. FONT DECIPHERING (new). About one native page in thirteen scores 0 because its fonts have no or false character maps
   (dev examples in S/runs/b2n/text: text_multicolumns__10k2col, text_simple__program "6otuku9ug 2epopnke",
   text_simple__spd, text_simple__contract, Indic pages text_multilang__hindi/tamil/tegulu/kannada/marathi). The text layer
   is a substitution cipher: each (font, glyph code) stands for one character or cluster. Plan: detect suspicious fonts
   (language statistics per font, private-use or missing maps, glyph names, disagreement between the glyph's rendered shape
   and its claimed character); read the page once with the installed OCR; align OCR characters with glyphs by position;
   let all occurrences of a glyph vote (also by its outline: equal outlines share votes across subsets); decode the native
   text with the voted map, falling back to OCR words where votes are weak. Exact positions and exact repetition stay
   native. Known encodings that are simply wrong (Mac Roman 0xDB is the euro sign, not the currency sign, when the glyph is
   a euro) are resolved by the same voting or by glyph shape. Without OCR installed: outline matching against reference fonts
   if feasible; at least report the page honestly. See parse/decoding.rs (`broken_fonts`) for what exists.
2. Native pages below 0.9: find the general causes (reading order in columns, line numbers, overlapping text, slides) and
   fix them. The layout workstream (S/briefs/layout.md) brings a better layout model with reading order; do not duplicate it.
3. Formatting: strikeout 0.715, bold/italic/underline/super/subscript/mark, title hierarchy: errors by kind, general fixes.
4. Scans: improve `--ocr` (the fast engine) and check what `--ocr=careful` adds per second spent.
