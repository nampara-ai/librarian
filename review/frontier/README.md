# Frontier log

Working notes of the branch `claude/sleepy-galileo-wvmojh`: what was measured, what was learned, what is in progress. The reference documents are in `docs/`. This folder is for whoever continues the work. `S` in the briefs stands for a scratch folder outside the repository.

## Direction (Jake, 2026-12-27)

One engine that is excellent at text, tables, charts, pictures, forms and schemas at once, faster, cheaper and simpler than the fragmented tools of today. No reward hacking and no overfitting. The rules that follow:

1. A number counts only if it comes from the same command line for every kind of document.
2. The held-out half decides. A gain that is less than half as large there is simplified or replaced by something learned from external data.
3. Cheap first: facts of the file, then small networks that are always on, then pixel models on the regions that need them.
4. Published outputs of other engines may be used to choose and to compare, never as training data or lookup.

## Starting line, 2026-12-27

Development half, measured with `tools/bench/frontier.py` on commit 69833fa of the earlier branch.

| Part | Native text only | `--ocr --structure=all` | Best published, whole collection |
| --- | --- | --- | --- |
| ParseBench tables | 0.769 | 0.863 | 0.933 (LlamaParse Agentic Plus) |
| ParseBench charts | 0.056 | 0.052 | 0.922 (LlamaParse Agentic Plus) |
| ParseBench text | 0.737 | 0.856 | 0.903 (OCRia-1) |
| ParseBench formatting | 0.510 | 0.725 | 0.855 (OCRia-1) |
| ParseBench grounding | 0.437 | 0.525 | 0.775 (Nutrient) |
| ParseBench 2 text | 0.576 | | 0.909 (LlamaParse Agentic Plus) |
| ParseBench 2 tables | 0.761 | | 0.952 for all table sets (LlamaParse Agentic Plus) |
| ParseBench 2 financial, insurance, dense tables | 0.581, 0.602, 0.596 | | the same |
| ParseBench 2 charts | 0.061 | | 0.940 (LlamaParse Agentic Plus) |
| ParseBench 2 grounding | 0.601 | | 0.911 (LlamaParse Agentic Plus) |
| ParseBench 2 forms, fillable forms | 0.713, 0.914 | | 0.892 for both (LlamaParse Agentic Plus) |

The published figures cover the whole collections, ours one half.

## Findings

* Nearly all benchmark pages carry native text, and most charts are vector drawings. The words and lines are given. What is missing is structure and roles.
* PP-DocLayoutV4 (Apache-2.0) with native words assigned to its regions scored 0.703 on grounding without OCR or tuning, against 0.525 for the present layout model with OCR.
* Many tables have nearly perfect cells and no matching record, because a title is read as a header row or a header row as data.
* On 12 of 154 native text pages the score is 0. Several have fonts whose character map is missing or false.
* A score cache wrote false zeros when only part of the pages was scored again. Fixed on 2026-12-27; a partly cached run now equals a fresh one.

## In progress

| Workstream | Idea | Local branch |
| --- | --- | --- |
| Charts | Read the values from the geometry of the drawing: calibrate the axes from the tick labels, invert the marks. No model | `work/charts` |
| Tables | A small network over native words, trained on FinTabNet.c, PubTables-1M and rendered HTML; sparse tables; printed totals as proof of a structure | `work/tables` |
| Layout | PP-DocLayoutV4 fused with native words, then a pixel-free student network | `work/layout` |
| Text | Fonts without a character map solved as a substitution cipher by voting | `work/text` |
| Forms | A form model from words, drawn boxes and widgets, in Markdown and JSON | `work/forms` |

## Ideas not started

* **A judge between readings.** MiniCPM-OCR-Jev (2B, Apache-2.0) scores how likely a reading of a region is to be correct. First measure the ceiling with `tools/bench/rivals.py` and `tools/bench/oracle.py`.
* **Schemas by pointing.** A decision model chooses, for each field of a schema, among the exact values found in the document. Nothing is generated, so nothing is invented. Candidates: Laya (149M encoder, Apache-2.0), TinyJev 0.6B (MIT).
* **A router on page geometry**, only if the ceiling measurement shows that one engine per page is worth it.
