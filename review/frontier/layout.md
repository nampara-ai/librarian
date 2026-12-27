# Workstream: page layout (visual grounding, reading order, heading and furniture roles)

Read S/COMMON.md and AGENTS.md first. Worktree: `git -C /home/user/librarian worktree add S/wt-layout -b work/layout claude/sleepy-galileo-wvmojh`.

Where we stand, dev half of ParseBench 1 `layout` (metric layout_element_rule_pass_rate; an element passes when it is
localised, has the right class AND its text matches): engine without models 0.437. Leaders: Nutrient 0.775, LlamaParse
Agentic Plus 0.754, OCRia-1 0.732. ParseBench 2 `layout2`: LlamaParse 0.911.

Finding: PP-DocLayoutV4 (PaddlePaddle/PP-DocLayoutV4_onnx on Hugging Face, Apache-2.0, 137 MB, official ONNX, sha256
47e158c877ba082674a00463e01a52aa84917f3ba5a2c77731688c85eb4b6e75, local copy S/models/ppdl4/inference.onnx with
inference.yml and README) is far better than the present Heron layout model for this. My prototype, S/proto/v4_infer.py
(inference; note outputs: [class, score, 4 corners] in pixels of the rendered page, order matrices, page deformation) and
S/proto/v4_ground.py (native words given to the smallest region that holds their centre, leftover words grouped), with no
OCR and no tuning scored 0.703 on all 226 dev pages (engine 0.437); localisation 0.907. Page-weighted loss left: text 28
(at least 12 image-only pages with no OCR text at all; charts whose content is wanted), localisation 21, class 18 (headings
called text 242, text called heading about 125, page headers called text 58). layout2 baseline of the engine: 0.601.
S/proto/cmp.py and S/proto/why.py print the comparison and the reasons for failure (loc/class/text by class). Raw
detections of dev pages are in S/proto/v4/*.json. Traps found: a box outside the page by 0.0005 zeroes the page in the
scorer (clip); image-only pages need OCR text; the ground truth of charts and pictures often carries content.

Work:
1. Port it into librarian-native as a layout model of the structure engine (install through `engines install --structure`
   like the others: pinned URL + sha256), replacing Heron where it is better on EVERYTHING we measure (grounding, text
   order, headings, tables on opendataloader-bench and ParseBench), or running it in its place only when it wins. One layout
   model at run time, not two, unless two are measurably worth it. Use its reading order (successor + precedence
   matrices; the README describes the decoder) and its page deformation output (rotated pages) if they help.
2. Fuse with what we know exactly: words are assigned to regions once and only once; boxes snap to the words (or ink) they
   hold; regions split or merge along native block evidence (font change, spacing, drawn boxes); class from the model's
   score combined with native type evidence (bold lines the model calls text that are headings, headers/footers by position
   and repetition). Every element in `.layout.json` has an honest box, role and text. Lists, captions, footnotes, page
   numbers, headers, footers, formulas, seals, charts, pictures (icons, logos) included.
3. Speed: input is 800x800; measure ms per page on 4 free threads against Heron; reuse sessions; one render per page.
4. THE BIGGER IDEA, once 1-3 are committed: distil the model into a small network over native text (no pixels): tokens =
   native lines/word runs and drawn objects with geometry, font and character-shape features; outputs = same-region
   relation, region class, next-in-order relation. Teacher labels from PP-DocLayoutV4 on a large variety of real PDFs
   (e.g. shards of pixparse/pdfa-eng-wds on Hugging Face) and human labels from docling-project/DocLayNet-v1.2 (native
   cells included). Goal: grounding close to the pixel model in a few ms per page in plain Rust, always on. The table
   agent (S/wt-tables, tools/train/tables) builds the same kind of network for tables: share the Rust inference code.
