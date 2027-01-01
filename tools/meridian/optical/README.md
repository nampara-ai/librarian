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

Pass a visible grayscale or RGB image between 1 and 4,096 pixels wide and 1 and 512 pixels high. Leave a background border. The wrapper composites ordinary RGBA inputs onto white. For PDF use the composited page rendering and map crop-local coordinates to page coordinates at the call site. Each glyph has a half-open box in pixels, five ranked alternatives and the difference between the two leading scores. The line margin is the minimum of these differences. Scores are uncalibrated. An empty result signals insufficient optical evidence. The caller owns blank-page classification. A failed read raises an exception. The C ABI and status codes are in `optical.h`.

## Method

1. Fit a regularized linear classifier and ten prototypes per class from isolated glyphs rendered at six sizes with varied line-height context and blur. This run used 25 local font files and 14,100 synthetic glyphs. The 32-bit parameter file occupies 1,324,036 bytes.
2. Estimate two intensity classes and use the crop border to choose polarity. Propose boundaries at empty columns and sparse bridges. Bound the candidate budget at four times the crop width.
3. Integrate each span onto a 12 by 16 coverage grid. Add signed gradient histograms, relative line position and shape features. The resulting vector has 320 entries.
4. Shortlist 12 identities with the linear classifier. Combine its response with a radial kernel on the nearest class prototype. A fixed 0.28 penalty lowers the rank of a vertical bar in ambiguous typefaces. Literal bars need particular caution.
5. Use dynamic programming to minimize combined recognition, boundary and gap costs. Estimate spacing from pitch for regular center distances and from ink gaps elsewhere. The optical pass receives pixels alone.

The general idea of font-based classical OCR was informed by [YesianRohn's experiment](https://github.com/YesianRohn/ocr-without-neural-nets). This implementation and its fitting procedure were written independently. Training uses locally rendered glyphs. No external weights or fonts are bundled.

## Rendered controls on January 1, 2027

The reader was frozen before scoring six held-out font families. Each of 22 strings was rendered in Lato, Inter, DM Mono, Merriweather, Work Sans and Raleway at 18, 27 and 36 pixels. Each clean rendering also received a second pass with 0.7-pixel Gaussian blur, inverse polarity and reduced contrast. The 792 crops share strings and renderers. These results measure synthetic transfer across fonts. Real scans, full-page layout, Librarian Studio and the OpenOCRv2 benchmark require separate evaluations.

The run used Linux x86-64, GCC 14.2.0, Python 3.12.16, Pillow 13.0.0 and NumPy 2.3.5. The model parameter SHA-256 was `61185557698bba3a2e58628952581271337084b81885f8c2b5156d8baa00d234`. Character error rate counts total Levenshtein edits divided by reference characters, including spaces. Candidate coverage requires the correct number of glyphs with every target nonspace character among its five alternatives. A later selector would need to choose the correct alternative.

| Condition | Exact crops | Character errors | Candidate coverage |
| --- | ---: | ---: | ---: |
| Clean | 232/396 | 256/3,474 | 377/396 |
| Blurred inverse | 227/396 | 346/3,474 | 338/396 |
| All | 459/792 | 602/6,948 (8.66%) | 715/792 |

Median wall time per crop was 0.332 ms for the loaded Python reader on a shared CPU. Timing excludes training, loading and rendering. The evaluator verified ordered candidate scores and disjoint half-open boxes. Three uniform images and a fully transparent ink control yielded empty readings.

## Paired comparison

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
