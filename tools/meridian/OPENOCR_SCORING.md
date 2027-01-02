# OpenOCRv2-Eval scoring

The tested snapshot is [Yesianrohn/OpenOCRv2-Eval at d1f1c673](https://huggingface.co/datasets/Yesianrohn/OpenOCRv2-Eval/tree/d1f1c6737b41e16e4cc7c97c3f5f90b636d17371). Keep the snapshot, reader outputs, dependencies and benchmark artifacts outside the source tree. The scorer executes code from the supplied snapshot. Use a trusted copy with `evaluation/`, `protocols/` and `data/core_annotations/` intact. The image runner also needs `data/core_images/images/`.

Run these commands from the repository root in an isolated Python environment. The dataset recommends Python 3.11. The scorer also passed a smoke test under Python 3.12.16.

```sh
python -m pip install -r "$DATASET/evaluation/requirements.txt"
python -m nltk.downloader wordnet omw-1.4
python tools/meridian/openocr_score.py --dataset "$DATASET" \
  --raw "$WORK/raw.jsonl" --output-dir "$WORK/evaluation"
```

Use a fresh output directory for each run. Repeat `--raw` to combine disjoint shards from one configuration. Each JSONL record from `openocr_run.py` supplies `benchmark_id`, `sample_id`, `subset`, `question`, `status`, `prediction`, `width`, `height`, `cropped` and `words`. Each word holds text, its box in image pixels as left, top, right, bottom, and an optional line index. Keep failed samples with empty text and an empty word list.

The adapter writes `predictions.jsonl` and `audit.json` before starting the dataset's unmodified `evaluation/evaluate.py`. The audit records the prediction file SHA-256, reader statuses, blank transcriptions, unread flags, missing boxes, crop counts and empty task responses. Use `--adapt-only` to generate these files without accessing the dataset. The official evaluator writes `scores.json`. Keep `--allow-partial` for trials. That option restricts scoring to submitted IDs and represented tasks. Check audit statuses even when the official report says `complete`, since an explicit failure counts toward submitted coverage.

## How the adapter uses the reader's output

| Task | Input to the public scorer |
| --- | --- |
| ICDAR Series | Axis-aligned word rectangles in source pixels. SROIE receipt regions use line unions. MapText uses individual word boxes. The complete transcription supplies NSES. |
| CC-OCR | Reader transcription in reading order. |
| OCRBench v2 recognition | Reader transcription for English crops and English or Chinese pages. The runner crops the region task to the rectangle in the question before OCR. |
| OCRBench v2 counting | Whitespace-delimited word count or case-folded count of the requested character. Empty text yields an empty response. |
| OCRBench v2 grounding | One contiguous span from a single line. Exact text takes priority. The fallback uses Unicode NFKC, case folding and removal of non-word characters. Queries shorter than five normalized characters require equality. Longer queries require normalized Levenshtein similarity of at least 0.8. Ties follow reader order. Unmatched queries yield an empty array. |
| OCRBench v2 spotting | Word rectangles or unions of words on one line according to the question. |

The adapter scales grounding and spotting coordinates to 0 through 1000 on each axis, rounds and clips them. Line grouping uses consecutive native line IDs where available. The fallback uses vertical overlap and horizontal distance in units of word height. Rotated and curved text can incur a localization penalty with rectangular boxes. Counting and grounding use deterministic rules applied to the reader's predictions. These scores describe the reader with the adapter.

## Reporting

Report each benchmark separately on its 0 to 100 scale. ICDAR averages five end-to-end Hmeans. CC-OCR averages 23 subset Micro F1 scores. OCRBench v2 averages 2,000 task responses. NSES measures normalized substring edit similarity on eligible images. It excludes counting and grounding. A complete submission contains 9,143 distinct benchmark and sample ID pairs. The dataset contains 9,049 distinct source image hashes.

State which executable, OCR engine, reader mode, and adapter produced the inputs. Label whole-parser runs on the 800 English crops as end-to-end measurements. The dedicated OCR baselines in the dataset use recognition modules directly for those crops. The public protocol defines a separate, hardware-specific latency test.

### Launch the stock reader

Use a fresh output directory per reader configuration. Use the same lane count for preparation and inference. The Linux runner pins each CLI process to a single core. Start with one lane on small machines. On this host an empty workspace plus an explicit PDFium selected Tesseract. The bundled configuration uses a separate workspace with installed assets and can omit the PDFium argument. Confirm the selected reader in the per-lane logs.

```sh
python -m pip install pyarrow pillow
python tools/meridian/openocr_run.py prepare "$WORK" --dataset "$DATASET" --lanes 9
python tools/meridian/openocr_run.py run "$WORK" --stock "$STOCK" --library "$EMPTY" --pdfium "$PDFIUM" --lanes 9
python tools/meridian/openocr_run.py collect "$WORK"
```

Pass "$WORK/raw.jsonl" to the scoring step. Each image digest is compared with the annotation digest and recomputed from the original bytes. Original JPEG and PNG bytes pass through unchanged except for instructed crops. Other encodings are converted to PNG. Questions and labels stay outside the images directory. A missing output counts as empty when collecting the completed run. Inspect all lane exit codes and stderr before reporting. The optional partial action collects finished layouts during a run. It gives a changing denominator.
