# Single-line optical reader

This experimental C11 reader accepts a padded crop of one horizontal line or token. Its output is evidence for review. It has a fixed alphabet of printable ASCII and estimates spaces from geometry. Blurred scans, small punctuation, kerning, ligatures, atypical fonts, straight stems and overlapping characters can cause silent errors. Preserve the source crop and the original transcription.

## Local use

Use a C11 compiler called `cc`, Python 3.12, NumPy and Pillow. Run these commands from the repository root. Use a fresh output directory outside the tree. The example uses the local Linux font defaults listed in `train.py` and `evaluate.py`.

```sh
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 OMP_THREAD_LIMIT=1
model="$(mktemp -d)"
python tools/meridian/optical/train.py "$model"
python tools/meridian/optical/evaluate.py "$model" > "$model/controls.json"
python tools/meridian/optical/compare.py "$model" > "$model/paired.json"
```

Each script accepts the model directory followed by an optional list of font file paths. For example, append `/path/to/regular.ttf /path/to/bold.otf` to the training command. Supply disjoint font families for evaluation and comparison. Both scripts reject duplicate test file hashes and overlap with the training hashes. The optional comparison needs a local Tesseract 5 shared library and English traineddata. Linux x86-64 is the tested environment.

Training creates `optical.so`, `parameters.npz` and `identity.json`. Load a trusted local build since the binding executes compiled code. The manifest includes hashes of training fonts and source files. Keep fonts, derived parameters, binaries and run results outside the repository.

```python
from PIL import Image
from tools.meridian.optical import Reader

reader = Reader("/absolute/path/to/local/model")
with Image.open("cropped-line.png") as crop:
    evidence = reader.read(crop)
print(evidence["text"], evidence["margin"])
for glyph in evidence["glyphs"]:
    print(glyph["box"], glyph["text"], glyph["alternatives"])
```

Pass a visible grayscale or RGB image between 1 and 4,096 pixels wide and 1 and 512 pixels high. Leave a background border. The wrapper composites ordinary RGBA inputs onto white. For PDF use the composited page rendering and map crop-local coordinates to page coordinates at the call site. Each glyph has a half-open box in pixels, five ranked alternatives and the difference between the two leading scores. The line margin is the minimum of these differences. In the second experimental build, a nonempty `recovery` list marks repaired segmentation or a work limit. Send these readings to review. Scores are uncalibrated. An empty result signals insufficient optical evidence. The caller owns blank-page classification. A failed read raises an exception. The C ABI and status codes are in `optical.h`.

## Method

1. Fit a regularized linear classifier and ten prototypes per class from isolated glyphs with varied line-height context and blur. The first build used 25 local font files and six sizes for 14,100 synthetic glyphs. The second uses eight sizes and 38 local font files for 28,576 glyphs with the default fonts on the test host. The 32-bit parameter file occupies 1,324,036 bytes.
2. Estimate two intensity classes and use the crop border to choose polarity. Propose boundaries at empty columns and sparse bridges. Bound the candidate budget at four times the crop width.
3. Integrate each span onto a 12 by 16 coverage grid. Add signed gradient histograms, relative line position and shape features. The resulting vector has 320 entries.
4. Shortlist identities with the linear classifier. The first build shortlists 12 classes and assigns equal weight to the classifier and the nearest-prototype radial kernel. The second build shortlists eight and assigns 15% weight to the classifier and 85% to the kernel. A fixed 0.28 penalty lowers the rank of a vertical bar in ambiguous typefaces. Literal bars need particular caution.
5. Use dynamic programming to minimize combined recognition, boundary and gap costs. Estimate spacing from pitch for regular center distances and from ink gaps elsewhere. The optical pass receives pixels alone.

The general idea of font-based classical OCR was informed by [YesianRohn's experiment](https://github.com/YesianRohn/ocr-without-neural-nets). This implementation and its fitting procedure were written independently. Training uses locally rendered glyphs. No external weights or fonts are bundled.

## First build rendered controls on January 1, 2027

The reader was frozen before scoring six held-out font families. Each of 22 strings was rendered in Lato, Inter, DM Mono, Merriweather, Work Sans and Raleway at 18, 27 and 36 pixels. Each clean rendering also received a second pass with 0.7-pixel Gaussian blur, inverse polarity and reduced contrast. The 792 crops share strings and renderers. These results measure synthetic transfer across fonts. Real scans, full-page layout, Librarian Studio and the OpenOCRv2 benchmark require separate evaluations.

The run used Linux x86-64, GCC 14.2.0, Python 3.12.16, Pillow 13.0.0 and NumPy 2.3.5. The model parameter SHA-256 was `61185557698bba3a2e58628952581271337084b81885f8c2b5156d8baa00d234`. Character error rate counts total Levenshtein edits divided by reference characters, including spaces. Candidate coverage requires the correct number of glyphs with every target nonspace character among its five alternatives. A later selector would need to choose the correct alternative.

| Condition | Exact crops | Character errors | Candidate coverage |
| --- | ---: | ---: | ---: |
| Clean | 232/396 | 256/3,474 | 377/396 |
| Blurred inverse | 227/396 | 346/3,474 | 338/396 |
| All | 459/792 | 602/6,948 (8.66%) | 715/792 |

Median wall time per crop was 0.332 ms for the loaded Python reader on a shared CPU. Timing excludes training, loading and rendering. The evaluator verified ordered candidate scores and disjoint half-open boxes. Three uniform images and a fully transparent ink control yielded empty readings.

## First build paired comparison

`compare.py` makes a second pass on the same controls with persistent instances of both readers. It resets Tesseract adaptation for each image, passes the same grayscale buffer to both readers and removes trailing line terminators from Tesseract output. The local reference used Tesseract 5.5.0, English, single-line mode 7, one OpenMP thread. Its English data SHA-256 was `7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2`.

| Test | Optical | Tesseract |
| --- | ---: | ---: |
| Exact `61` | 36/36 | 36/36 |
| Exact `6l` with lowercase L | 18/36 | 11/36 |
| Exact `6I` with capital I | 19/36 | 2/36 |
| False `61` on the two letter controls | 5/72 | 17/72 |
| Exact signed amounts | 84/144 | 127/144 |
| Exact numeric strings | 100/144 | 141/144 |
| Exact Latin strings and alphabets | 202/396 | 343/396 |
| Total exact | 459/792 | 660/792 |
| Character errors | 602/6,948 | 154/6,948 |
| Median wall time per crop in paired run | 0.474 ms | 20.731 ms |

Tesseract had the lower overall character error rate at 2.22%. The optical reader was uniquely correct on 50 crops. Tesseract was uniquely correct on 251. Both were correct on 409, agreed on an error on 23, and produced different wrong answers on 59. Five of the 36 lowercase L controls were read as `61` by the optical reader. Use the character candidates to flag disagreements and present the visible print for review. Agreement alone still permits shared errors.


## Second build and recovery

The first decoder returned status `-3` when width and height pruning disconnected every route through a long ink run. A reproducible example places a thin horizontal rule between tall objects. The second decoder reserves one candidate per column for recovery. If a path ends before the next whitespace boundary, the decoder retains the previous path and creates a local recovery arc across the affected ink. It keeps a shallow horizontal rule intact. For taller connected ink, it splits long spans near weak vertical seams. The work ceiling stays at four candidates per column. `mo_read_ex` exposes recovery flags. The original `mo_read` signature remains usable.

The frozen second parameter SHA-256 is `f39f70ec8101f4d4c10770edb7d421cc4fb38c3e1218e3403a37c9f0b770bde1`. It was fitted before the transfer runs. A development set of 330 rendered crops across C059 Roman, URW Bookman Light, P052 Roman, URW Gothic Book and P052 Italic guided the second build. Errors fell from 484 to 375 over 2,280 characters in development.

The transfer command accepts one or several trusted local model directories. It needs pypdfium2, Poppler's `pdftotext`, and the public Latin Modern documentation installed by `fonts-lmodern`. An alternative path can be supplied with `--document` for the same pinned 26-page PDF. The file SHA-256 is `5907f59e368762a3a2858a6826aab019d0accb367f1b8cc6062d472635579fe6`. The evaluator takes at most 12 evenly spaced ASCII alphanumeric words of 3 to 18 characters per physical page. Poppler supplies word coordinates and reference text. PDFium renders at 144 dpi. The reader receives the cropped pixels with five pixels of white padding. Native text labels may have errors. This measures recognition with known word positions.

```sh
python tools/meridian/optical/transfer.py "$model"
```

Append `--fonts` and paths to distinct held-out fonts to run the same 22 rendered strings at three sizes and two contrast conditions on another set of faces. The fresh split used Barlow Condensed Regular, Oswald Regular, Playfair Display Italic, Montserrat Italic, Nunito Bold and Space Grotesk Regular.

| Transfer set | Original exact | Expanded exact | Original character errors | Expanded character errors |
| --- | ---: | ---: | ---: | ---: |
| Original six held-out font families | 459/792 | 491/792 | 602/6,948 (8.66%) | 551/6,948 (7.93%) |
| Additional six held-out faces | 279/792 | 263/792 | 1,968/6,948 (28.32%) | 1,701/6,948 (24.48%) |
| Latin Modern document | 191/312 | 204/312 | 257/1,543 (16.66%) | 232/1,543 (15.04%) |

The additional faces exposed an exact-match regression of 16 crops. Two failures became flagged recoveries. The median calling-thread CPU time on those faces was 1.844 ms for the original build and 1.139 ms for the expanded build. The public PDF comparison measured medians of 0.481 and 0.408 ms. CPU time excludes waiting for a shared core and cannot be compared directly with the wall-clock measurements above.

On the original controls the expanded build read 36/36 true `61`, 16/36 lowercase `6l`, 25/36 uppercase `6I`, and 94/144 signed amounts exactly. Full candidate coverage fell from 715 to 705 crops. Three synthetic rules between tall neighbors, with widths of 100, 240 and 4,096 pixels, reproduced three path failures in the first build. The expanded reader flagged each recovery and preserved all three expected boxes per crop.

### Original settings with recovery

```sh
repair="$(mktemp -d)"
python tools/meridian/optical/train.py --baseline "$repair"
python tools/meridian/optical/transfer.py "$repair"
```

`--baseline` uses the first build's default font selection, six rendering settings, 12-class shortlist, equal score weights, pruning order and four-candidates-per-column first pass. A second bounded pass runs only if the first pass disconnects or exhausts its search budget. Such reads always carry the recovery flag. The two passes together spend at most eight candidates per column. The expanded model remains the default. For the isolated recovery comparison, the compiled baseline reader used the first build's exact saved parameters.
