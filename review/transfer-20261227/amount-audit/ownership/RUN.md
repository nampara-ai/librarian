# Replay

Use isolated Linux builds and a common PDFium. Run the scripts with Python assertions enabled. Work from this directory. The reader takes the prepared PDFs, an ordinary workspace and the options shown below. Measurements, corrections and positional audits run separately. Raw third-party PDF files stay local.

## Executables

Use the CLI at each Git revision. Export or set the five executable variables listed below. The comparison uses the same local Rust 1.96.0 compiler, cached external dependencies, common core and app, and rebuilt native and CLI crates on x86-64 Linux. This is a functional check with unoptimized code. The run did not include a full workspace Cargo build or a macOS build. Here are the SHA-256 digests of the local artifacts. Normal release builds may have different digests.

| Variable | Revision | Digest |
| --- | --- | --- |
| BASE | bcd14f0 | 8f0ec7ac000f3cb276f10b5793f81fb957dbedff4fafe7fc42cb816599845167 |
| ONE | a9bd0c1 | 0aa0a6963edcba36ed659073925d78b84cf19168d087bd785770c2e64f7feda0 |
| TWO | 5523da5 | cc07f853704f6c7b2e141c778e58c1576498e1a79cf7ff71714268beb90b44f5 |
| THREE | 600a586 | 4ba2904948adcd5430a8c0b1ae2012b22da417d24c2f3c089780e992d59d7ca8 |
| FOUR | 94afdc5 | d1802620ec5b4ea9c2e65b34b720b85b6f3bc284c97a9d8072c6fdb8c8153b18 |
| PDFIUM | shared | 7670b3c597b02dfa3f98b23b49c3bb52536312f1ea686b739321731b6011f5a9 |

Export LIB as the absolute path to a working Librarian library and PDFIUM as the shared library path. Set W to a fresh work directory. See each input directory for tool and font versions and publisher caching options. A retry of p010 in the first panel encountered HTTP 503. The pinned original was already available and verified. Keep a copy of public inputs when possible. Recipes reject changed sources.

## Inputs

```sh
set -eu
export PYTHONDONTWRITEBYTECODE=1
for root in . transfer edges edges/public ink
do
  (cd "$root" && sha256sum -c SHA256SUMS)
done
writer=../../digit-audit/synthetic/generate.py
for root in . transfer edges
do
  dest="$W/in/$root"
  mkdir -p "$dest"
  python "$root/public/prepare.py" "$dest/public"
  if test -f "$root/control/prepare.py"
  then
    python "$root/control/prepare.py" "$dest/control"
  fi
  python "$root/synthetic/generate.py" "$writer" "$dest/synthetic"
  python "$root/synthetic/verify.py" "$dest/synthetic"
done
```

## Initial outputs, second pass and subsequent replays

```sh
panel() {
  input="$W/in/$1"
  shift
  python measure.py "$1" "$input/public" "$input/synthetic" "$input/control" "$W/$2" ${3:+"$3"}
}
compare_panel() {
  input="$W/in/$1"
  shift
  python score.py "$input/public" "$input/synthetic" "$input/control" "$W/$1" "$W/$2" "$W/$3" ${4:+"$4"}
  python check_indices.py "$input/synthetic" "$W/$2"
}
panel . "$BASE" base1
panel . "$ONE" one1 --cells
panel . "$TWO" two1 --cells
panel . "$THREE" three1 --cells
panel transfer "$BASE" base2
panel transfer "$TWO" two2 --cells
panel transfer "$THREE" three2 --cells
compare_panel . base1 one1 first
compare_panel . base1 two1 replay
compare_panel . base1 three1 replay1
compare_panel transfer base2 two2 second --transfer
compare_panel transfer base2 three2 replay2 --transfer
python transfer/outside.py transfer/public/truth.json "$W/in/transfer/public" "$W/two2/altered"
python recheck.py "$W/base2" "$W/two2" "$W/three2" "$W/visual.json"
python neighbors.py "$W/in/synthetic" "$W/first/authored.json" "$W/first/neighbors.json"
python neighbors.py "$W/in/transfer/synthetic" "$W/second/authored.json" "$W/second/neighbors.json"
```

## Third geometry panel

```sh
edge_run() {
  python enclosures.py "$1" "$W/in/edges/public" "$W/in/edges/synthetic" "$W/raw" "$2"
}
edge_run baseline "$BASE"
edge_run prior "$TWO"
edge_run final "$THREE"
edge_run score "$W/edges"
for run in prior final
do
  python check_indices.py "$W/in/edges/synthetic" "$W/raw/$run"
  python neighbors.py "$W/in/edges/synthetic" "$W/edges/${run}_authored.json" "$W/edges/${run}_neighbors.json"
done
```

The independent character-index audit uses pypdfium2 5.13.0. File names in parser.json map ownA and ownB to the first paired originals and alterations, ownC to the first four control extracts, ownD and ownE to the second paired originals and alterations, ownF to the four later control extracts and ownG to the final three real pages. The generated sets are ownersynth, ownermatrix and grid3 in order. For each directory run both executables using the same input path and `parse INPUT -o OUTPUT --create-output --words --json --furniture --page-markers --jobs 1 --pdfium "$PDFIUM"`. Use [compare.py](../../font-mapping/compare.py) with the two output parent directories and the group names. It compares the source digest, Markdown, document fields, pages, outlines and fonts. Timings are excluded.

## Wrapped signs and unexplained paint

The folders edges and ink retain separate evaluations. In the third trial, final denotes THREE. In the fourth, final denotes FOUR. The first geometry review found a fragment in an ungraded cell. To reproduce it, run the full-cell check against THREE and then FOUR. The reader returns an empty list for that region in FOUR.

```sh
python edges/full_cells.py edges/public/truth.json "$W/in/edges/public/original" "$W/raw/final/original"
python edges/wrapped.py "$TWO" "$THREE" "$W/wrap1" "$W/wrapped.json"
python edges/wrapped.py "$THREE" "$FOUR" "$W/wrap2" "$W/retested.json"
python ink/generate.py "$W/probe4"
python ink/verify.py "$W/probe4"
probe() {
  mkdir "$W/$2"
  for pdf in "$W/probe4/pdfs/"*.pdf
  do
    base=$(basename "$pdf" .pdf)
    "$1" --library "$LIB" audit-digits "$pdf" --amounts --cells --pdfium "$PDFIUM" >"$W/$2/$base.json"
  done
  python ink/score.py ink/truth.json "$W/$2" >"$W/$2.json"
}
probe "$THREE" prior
probe "$FOUR" final
panel . "$FOUR" four1 --cells
panel transfer "$FOUR" four2 --cells
compare_panel . base1 four1 replay4a
compare_panel transfer base2 four2 replay4b --transfer
python recheck.py "$W/base2" "$W/two2" "$W/four2" "$W/visual4.json"
mv "$W/raw/final" "$W/raw/three"
edge_run final "$FOUR"
edge_run score "$W/replay4c"
python edges/full_cells.py edges/public/truth.json "$W/in/edges/public/original" "$W/raw/final/original"
python check_indices.py "$W/in/edges/synthetic" "$W/raw/final"
```

The replay1, replay2 and replay3 files are summary.json from the corresponding runs. Some replays used the compiled Rust reader with a minimal PDFium driver. The second transfer produced identical JSON through the CLI and that driver on all 89 reports at TWO. The third panel at THREE used the CLI. At FOUR the first-panel and third-panel replays ran through the direct driver. The final CLI verified all three public pages, six new challenge pages, the five paired publisher pages in both states, the second generated panel, the second clean controls and the wrapped probes. All nine public and challenge outputs matched the direct reader. For the final Fast comparison add probe4 as the eleventh input group.
