# Can a second detector see the missing sign and the entire number?

This is a development diagnostic on previously graded pages. The reader under review is the locked Kepler version ea42dd8 with outcomes at 7e14067. The independent geometry comes from Brunel's [unchanged grid.rs](https://github.com/nampara-ai/librarian/blob/124e91763b1d46919a9c52f404097e770a1000a0/crates/librarian-native/src/ocr/ruled/grid.rs). The wrapper calls grid::locate directly on PDFium grayscale pixels. It supplies no text or cell coordinates to the detector. Brunel's subsequent OCR association, filtering and rereading are outside this diagnostic.

## Findings

* All five prior reserve pages produced zero bands at 288, 216 and 144 dpi. This includes the 52 withheld detached negatives and the 16 previously recovered examples. Open tables need evidence beyond this detector's printed lines.
* On the six earlier Colombian pages, the detector isolated 15 of 39 detached negatives at all three scales. All 15 were already correct, eight in f105 and seven in f315. No extra public sign can be credited from these two panels.
* On the four authored layouts it isolated 24 of 36 detached signs, including 18 of the 21 withheld ones. All six known unsafe addresses had unambiguous bands, across five encodings and three scales. Each source position counts once. Finding an isolated band does not establish the numeric transcription.
* At 288 dpi the 36 positions on ferry yielded zero bands. Appending white pixels on the right equal to half the page width, with unchanged table pixels and coordinates, yielded 18 bands. The same trial on glass, linen and orchid kept 36, 24 and 33 bands respectively. The two ferry columns are 202.5 and 187.5 points across on a 532-point page. Both exceed the detector's one-third-page width guard at the original size. This sensitivity limits conclusions about narrow crops and wide columns.

## A rejection test

All six unsafe authored readings were on orchid. Each ended with the digit 1 before a printed separator and attributed the right edge to a gap. At address 1 the reader emitted `44,461` from `44,461,349.16-`. Address 9 lost a trailing sign too. Addresses 19, 26, 31 and 33 returned fragments.

The optional veto.py diagnostic tests a conservative second look. Require one ink-bearing band touching the reading and containing all its source indices by center. Hold back the reading if that band contains another unclaimed decimal digit, sign or parenthesis. Run this check before consulting the labels.

At 288 dpi, 21 of the 22 orchid readings qualified. The check withheld the six unsafe readings. It preserved all 40 previously exact authored positions across the four designs. It checked 142 public readings on f105 and f315, withholding none. No reading on the other public pages had an eligible band. These are post hoc results. A false merger of two columns can suppress a correct amount. A missing grid affords no protection. This test makes no automatic correction.

## Replay

Use a disposable directory, a checkout of the repository and an existing Rust build with the image dependency. The run used Rust 1.96.0, image 0.25.10, pypdfium2 5.13.0 and PDFium 153.0.7999.0. Set REPO to the checkout, DEPS to its release dependencies folder, SRC to this directory, and GRID to the repository's review/transfer-20261227/amount-audit/ownership/columns/grid directory. Prepare the PDFs from the recipes there. RESERVE and PUBLIC point to the respective original PDF folders. AUTHORED points to the generated PDF folder. The three optional audit directories hold the CLI reports in that same order.

```sh
git -C "$REPO" show 124e91763b1d46919a9c52f404097e770a1000a0:crates/librarian-native/src/ocr/ruled/grid.rs >grid.rs
cp "$SRC/probe.rs" .
rustc --edition 2024 -C opt-level=2 -C strip=symbols -L dependency="$DEPS" --extern image="$(ls "$DEPS"/libimage-*.rlib)" probe.rs -o detector
python3 -B "$SRC/benchmark.py" ./detector "$GRID" "$RESERVE" "$PUBLIC" "$AUTHORED" check
python3 -B "$SRC/veto.py" ./detector "$GRID" "$RESERVE" "$PUBLIC" "$AUTHORED" "$RESERVE_JSON" "$PUBLIC_JSON" "$AUTHORED_JSON" >check/veto.json
```

The compiler example assumes one image rlib. Select the matching rlib explicitly if the cache includes multiple builds. The script checks the pinned grid source hash, source PDF hashes and agreement across the five authored encodings. The optional pass checks the original CLI digests against parity.json.

The states arrays follow the order in summary.json. Each row uses the zero-based target index from its source manifest. An isolated target has exactly one matching, ink-bearing band whose non-space source glyph centers are identical to the centers in the reference address. A partial band misses members, a foreign band includes another member, and multiple bands split or duplicate a claim. The no_ink_flag state records an otherwise exact band without sufficient ink. The absent state records zero matching bands and blank denotes an empty address. The authored-only fourth state measures the expanded right margin at 288 dpi. Band counts include unlabelled rows and empty slots.
