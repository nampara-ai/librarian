# Workstream: forms

Read S/COMMON.md and AGENTS.md first. Worktree: `git -C /home/user/librarian worktree add S/wt-forms -b work/forms claude/sleepy-galileo-wvmojh`.

ParseBench 2 `forms` (500 pages, form_bench: public forms of many countries, blank and synthetically filled) and
`fillable_forms` (100 PDFs with AcroForm widgets), metric `forms_v2`. LlamaParse Agentic Plus 0.892, LightOnOCR-3 0.816.
Our native baseline (dev): see S/runs/b2n/{forms,fillable_forms}/pages.json. The scorer's docstring
(S/bench/parsebench-code/src/parse_bench/evaluation/metrics/parse/forms_v2.py) says how fields are read from Markdown:
critical errors are wrong values, values in the wrong field, invented values, flipped boxes. Nearly all pages have native
text (233 of 235; every fillable PDF has widgets), so words, drawn boxes, underlines, check marks and widgets are GIVEN.

Goal: a form engine: from native words, drawn cells, rules, dotted leaders, combs (one box per character), checkbox
glyphs and drawn squares with their marks (cross strokes, ticks, filled squares, ZapfDingbats), AcroForm widgets (field
names, tooltips, values, states, radio groups, choice options) to a FORM MODEL: fields with caption, value, kind, state,
box, section; grids kept as tables. Then Markdown that a person and a language model read without doubt (caption: value;
☒/☐ before the option label; blank fields shown as blank; tables stay grids; order of the page), and the same model in the
JSON output (schematized: field list with name, caption, value, type, bbox). `librarian parse` has existing form support
and PR 123 brought "form inspection"; build on them.
General rules only: caption association by geometry (drawn cell > same line left > above > right for boxes), learned if it
helps (a small model trained on external or synthetic data; never the benchmark). Consider a synthetic generator
(Chromium-rendered HTML forms, and filled AcroForms) to test and train association with exact ground truth.
