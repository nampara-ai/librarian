# Reproduce the font experiment

Use a fresh scratch directory outside the repository. Set E to this directory
in the checkout. BEFORE and AFTER are absolute executable paths. LIB points
to the local engine library and PDFIUM to its shared library. The trial used
Linux x86_64, Python 3.12, PyMuPDF 1.26.6, Poppler, Pillow, fontTools, curl,
and the fonts with hashes in [synthetic/README.md](synthetic/README.md).
Use normal Python with assertions enabled. Run with the staged local engines.
The command lines operate on public source material and local derivatives.
Keep the generated copies and raw parser output in the scratch directory.

Baseline 546ad4e, blind lock 87dc40f, hardened 428391b. Use the same build
profile on both sides. The trial directly compiled the native and CLI crates
with Rust 1.96, opt-level 0, eight codegen units, release assertions disabled,
and the same prebuilt dependency artifacts on both sides. A conventional
build from each checkout is also possible with the pinned Cargo.lock and
a separate target directory. Rebuilding can produce a different binary hash.
The PDFium library SHA-256 was
`7670b3c597b02dfa3f98b23b49c3bb52536312f1ea686b739321731b6011f5a9`.

## Prepare

```sh
mkdir development public control synthetic
python3 "$E/development/acquire_font_dev.py" development
(cd public && python3 "$E/public/prepare.py" && python3 "$E/public/conflicts.py")
(cd control && python3 "$E/control/prepare.py")
(cd synthetic && python3 "$E/synthetic/generate.py" corpus && python3 "$E/synthetic/test_score.py")
```

The ten original reports have pinned source hashes in public/truth.json.
The first slice writer minted PDF file IDs. The replay script disables new
IDs and checks the original rendered samples and font/map digests against
public/evidence.json. Generated container hashes can therefore differ from
the original runs. The printed samples, targets and map changes must agree.
The controlled conflict arm was requested after reading the removal arm.
Both used the locked parser and the same 84 targets.

## Run and score

```sh
python3 "$E/run.py" "$BEFORE" before
python3 "$E/run.py" "$AFTER" after
python3 -B "$E/evaluate.py" before after > scores.json
```

A missing or ambiguous original layout fails the public scorer. The
synthetic scorer penalizes missing outputs. The driver also rejects
missing files before scoring. The comparison checks page evidence,
document, fonts and outline fields and compares Markdown bytes. It
ignores run paths and times. For a before/after comparison of hardening
alone, compare.py accepts --skip-reread to ignore the new provenance bit.
The previous regression groups use [the existing driver](../RUN.md).

## Secondary OCR check

Follow [the development notes](development/SPOTS.md) for the three
anonymous subset cases. For the two fresh pages with unresolved readings,
copy s050.pdf and s067.pdf from public/single into an otherwise empty
directory. Use the same native CLI flags shown in run.py with
`--ocr=selective`, then in another directory with
`--ocr=standard --structure=all`. Call the following from the scratch
directory with OCR_OUTPUT set to the desired output folder.

```sh
python3 -c 'import json; a=json.load(open("public/single.json")); json.dump([d for d in a if d["id"] in ("s050","s067")],open("ocr.json","w"))'
python3 "$E/public/score.py" --truth ocr.json --layouts "$OCR_OUTPUT" --out all.json
python3 "$E/public/score.py" --visible --truth ocr.json --layouts "$OCR_OUTPUT" --out visible.json
```

The first pass includes excluded evidence. The visible pass drops excluded
and hidden words before applying the same target rectangles. Both numbers
are retained. The visual pass is a secondary diagnostic chosen after the
initial all-word score. No native acceptance metric was changed.
