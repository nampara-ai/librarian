# Local crop and recovery experiments

Use the project root and a fresh directory outside this repository. Read [the operating notes](README.md) and [the scorer contract](OPENOCR_SCORING.md) first. The Python experiments remain opt-in. Keep weights, evaluations and source images on the local machine.

## Requirements

The tested platform was Linux x86-64 with Python 3.12, single-thread CPU inference, ONNX Runtime 1.22.0 and PyTorch 2.8.0+cpu. The optional PyTorch route executes two Python modules from an external repository. Inspect those files before running. The wrapper checks the bytes against fixed digests and loads safetensors from disk. It does not fetch code at inference time. Validate any new upstream build separately.

Install the base dependencies from README.md. The crop and detection paths also use RapidFuzz, PyYAML, ONNX Runtime and headless OpenCV. For the larger readers, add PyTorch, safetensors and Transformers 4.57.3. Provision from approved sources, including a CPU wheel for PyTorch. Use isolated environments for the upstream evaluator and the reader if dependency versions disagree.

Set the following environment variables. Adjust paths to point to your own local files. The CPU thread limit is per process.

```sh
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 OMP_THREAD_LIMIT=1 MKL_NUM_THREADS=1
export HF_HUB_OFFLINE=1 HF_HUB_DISABLE_TELEMETRY=1 USE_TF=0 USE_FLAX=0
lab=tools/meridian
work=$(mktemp -d)
```

* ENGINES is a trusted Librarian engines directory. It contains det, rec and rec-quick. Check the common entries in [engine-assets.json](../../crates/librarian-native/src/engine-assets.json).
* EXTRAS contains PP-OCRv6_medium_rec_onnx and en_PP-OCRv5_mobile_rec_onnx. Each contains the inference.onnx model and inference.yml alphabet.
* SEQUENCE is a local checkout of [OpenOCRv2](https://huggingface.co/Yesianrohn/OpenOCRv2/tree/e315659c76f611c02b1062e11cc95d4d71aab605) with the two modeling modules and rec_ar and rec_ctc subdirectories. The embedding alphabet is in the config. [model-sources.json](model-sources.json) lists repository IDs, revisions and SHA-256 for all supplemental assets. Obtain those from the maintainers and retain their notices.
* POLICIES points to the small calibrated JSON files in the handoff. The following commands also show how to derive them locally. Each policy depends on a particular observation order, input transform and model version. Fitted coefficients are external run products.

## Read an isolated word or line

```sh
python "$lab/word.py" "$CROP" "$ENGINES"
python "$lab/word.py" "$CROP" "$ENGINES" --policy "$POLICIES/curve1.json" --extras "$EXTRAS"
python "$lab/word.py" "$CROP" "$ENGINES" --policy "$POLICIES/curve2.json" --extras "$EXTRAS" --sequence "$SEQUENCE"
python "$lab/adaptive.py" "$CROP" "$POLICIES/curve2.json" "$POLICIES/route.json" --engines "$ENGINES" --extras "$EXTRAS" --sequence "$SEQUENCE"
python "$lab/detail.py" "$CROP" "$ENGINES" "$EXTRAS" "$SEQUENCE" "$POLICIES/curve2.json" "$POLICIES/curve3.json"
```

The default direct path is PP-OCRv6 small. A supplied crop already identifies its region, so re-running page detection can lose a valid word. The light policy compares medium with a horizontal stretch read by small. The four-reader policy uses OpenOCRv2 AR, OpenOCRv2 CTC, PP-OCRv6 medium and small. The accelerated policy starts with CTC and small. It can exit on exact agreement when the geometric mean of confidence residuals is small enough. The next exit requires matching AR and CTC text. Remaining cases invoke medium and the four-reader selector. The coverage and confidence models are correlated. The two exits can agree on a wrong answer.

The extra visual pass uses two additional AR views when the first AR answer is absent, weak or unsupported. It tests both sideways orientations on tall crops. On other crops it tests sharpened luminance and a padded view with a baseline estimated from projected horizontal edges. The maximum is two additional reads per crop. The fitted selector returns one observed candidate, including case and punctuation. It receives numeric confidence, agreement and symbol-class features. Uncertain evidence stays reviewable. Source characters and lexical identity never become parameters. Raw reader confidence is uncalibrated.

For repeated calls, construct Committee, Adaptive or Refined once per worker. The command line includes model loading time. Reuse the Python object to avoid loading a model per word. A policy can disagree with a full-page reading and may suppress valid characters. Never pass unknown or covered native layers as trusted source material.

## Verify suspect numbers in a PDF

```sh
python "$lab/meridian.py" read "$PDF" "$work/checked" --model "$OPTICS" \
  --spot "$ENGINES" --verify-words "$ENGINES" --extras "$EXTRAS" \
  --sequence "$SEQUENCE" --policy "$POLICIES/curve2.json" --refinement "$POLICIES/curve3.json"
```

Use --route with route.json for accelerated verification. The refinement and early-exit flags are mutually exclusive. Spotting proposes text lines, rectifies them, partitions CTC spaces and projects approximate word boxes back into source pixels. Verification runs separately on the suspect crop budget. A disagreement can veto a numeric suggestion. Support from these models cannot override a protected identifier, a missing C witness, or the requirement for human approval. Word evidence appears in the review page and the document JSON. Turning on spotting affects page recognition. Leave it off to isolate the effect of verification alone.

## Development and validation

Use the prepared core input index only for exclusion checks. The training source is [TextOCR v0.1 train](https://textvqa.org/textocr/dataset/) by Singh et al., CVPR 2021, CC BY 4.0. Each photo retains its own credit. Keep attribution.json. The split is custom and grouped by parent photograph. It contains 900 development words on 232 photos and 300 validation words on 76 other photos. Exact-byte exclusion cannot detect re-encodings or resolve the pretraining history of third-party weights.

```sh
python "$lab/scene_data.py" "$STOCK_RUN/index.json" "$work/scene" --credits
cache="$work/dev"
data="$work/scene/dev.jsonl"
python "$lab/recognize.py" "$data" "$cache/tiny.jsonl" "$ENGINES/rec-quick"
python "$lab/recognize.py" "$data" "$cache/small.jsonl" "$ENGINES/rec"
python "$lab/recognize.py" "$data" "$cache/medium.jsonl" "$EXTRAS/PP-OCRv6_medium_rec_onnx"
python "$lab/recognize.py" "$data" "$cache/english.jsonl" "$EXTRAS/en_PP-OCRv5_mobile_rec_onnx"
for t in edge contrast
do
  python "$lab/recognize.py" "$data" "$cache/$t.jsonl" "$ENGINES/rec" --view "$t"
done
python "$lab/recognize.py" "$data" "$cache/wide.jsonl" "$ENGINES/rec" --stretch 1.45
python "$lab/search.py" "$cache" "$data" "$work/curve1" tiny small medium english edge contrast wide
for t in ar ctc
do
  python "$lab/sequence.py" "$SEQUENCE" "$t" "$data" "$cache/$t.jsonl"
done
python "$lab/search.py" "$cache" "$data" "$work/curve2" tiny small medium english edge contrast wide ar ctc
python "$lab/fit_route.py" "$cache" "$data" "$work/curve2/policy.json" "$work/route.json"
python "$lab/refine.py" "$SEQUENCE" "$data" "$cache"
python "$lab/selection.py" train "$cache" "$work/curve3.json" "$data" --experts ar ctc medium small detail axis
```

The fitted decision rule estimates 80% case-folded equality plus 20% normalized Levenshtein similarity, with L2 penalty 2. The development search uses five source-grouped folds and scores the case-folded exact count less 0.05 times the edit count and 0.20 times an estimated cost. Costs are engineering priors. The search compares greedy extensions, the complete set and a three-size baseline. The optional route calibration excludes the outer source fold during threshold selection. Recalibrate after changing models. The route stores the exact SHA-256 of its base policy file.

For validation, repeat the recognition calls with a new cache and validation.jsonl. Use selection.py validate with the frozen policy, cache and validation path. For benchmark crops use a separate input directory containing the original lane images and an index.json restricted to crop_recognition_en. Preserve the lane, name, image digest and original sample key. Only use recognition and prediction on that directory. Build all necessary model caches before selection. Freeze every policy before looking at benchmark scores. Reusing a public benchmark makes later rounds exploratory.

```sh
python "$lab/selection.py" validate "$VALIDATION_CACHE" "$POLICIES/curve3.json" "$work/scene/validation.jsonl"
python "$lab/selection.py" predict "$CROP_CACHE" "$POLICIES/curve2.json" "$CROP_INPUT" --out "$work/words.jsonl"
python "$lab/adaptive.py" "$CROP_INPUT" "$POLICIES/curve2.json" "$POLICIES/route.json" --cache "$CROP_CACHE" --out "$work/early.jsonl"
```

## Full comparison

Preserve the separate stock result from [the benchmark runner](OPENOCR_SCORING.md). The mixed experiment retains every stock ICDAR Series and CC-OCR row with a nonempty transcription or word boxes. Empty rows receive one local detector and quick recognizer pass at edge 704. The result retains the original status in recovery metadata. OCRBench v2 receives four-reader direct recognition on the 800 word crops. Its other 1,200 inputs use the detector and small reader at edge 960, with a direct retry for an otherwise empty question crop. The mixed run demonstrates a possible orchestration choice across these tasks. It uses multiple models and an explicit benchmark task adapter.

```sh
for i in 0 1 2 3 4 5 6 7 8
do
  python "$lab/patch_empty.py" "$STOCK_RUN" "$ENGINES" "$work/patch-$i.jsonl" --lane "$i" --quick
done
python "$lab/spot_run.py" "$STOCK_RUN" "$ENGINES" "$work/pages.jsonl"
cat "$work"/patch-*.jsonl "$work/pages.jsonl" "$work/words.jsonl" > "$work/mixed.jsonl"
python "$lab/openocr_score.py" --dataset "$DATASET" --raw "$work/mixed.jsonl" --output-dir "$work/mixed"
python "$lab/frozen_metrics.py" --dataset "$DATASET" --full "$STOCK_RUN/evaluation" "$work/mixed"
```

The example uses nine stock lanes. Adjust the loop if you prepared a different count. For concurrent page reads pass --shards and --shard to spot_run.py and combine each output once. The evidence run used six page shards with a single CPU thread each, joined in stock inventory order. The scorer checks sample IDs, and the audit digest is sensitive to output ordering. An empty, missing or unscorable record remains in the denominator. NSES is a separate substring similarity measure. Report literal word equality alongside the official crop task score.

### Optional second pass for unresolved pages

When a page has no words after initial spotting and page OCR, use --rescue-empty with --spot in meridian.py. The second pass applies local contrast equalization, runs the detector with a 1,344-pixel long edge budget and retries after a counterclockwise quarter turn if needed. It projects all coordinates to the original image, filters weak words and checks dark paint on the original composite. An accepted candidate keeps the page uncertain and requires review. The page reader continues to treat pure white pages as blank. A uniform nonwhite page supplies no recognition evidence. The extra pass is capped at 16 million source pixels.

For the benchmark replay, use the original stock image inventory and the mixed JSONL file. The unsharded command emits every original line, changing rows only when both the visible transcript and the word list are empty. Each changed line carries a rescue record. The scorer can check both complete runs.

```sh
python "$lab/rescue.py" "$STOCK_RUN" "$ENGINES" "$work/mixed.jsonl" "$work/recovered.jsonl"
python "$lab/openocr_score.py" --dataset "$DATASET" --raw "$work/recovered.jsonl" --output-dir "$work/recovered"
python "$lab/frozen_metrics.py" --dataset "$DATASET" --full "$STOCK_RUN/evaluation" "$work/mixed" "$work/recovered"
```

For parallel work use --shards and --shard. Shard zero also retains the unaffected rows. Concatenate every shard once. Use a fresh directory for each configuration. The research run joined affected rows back in the original inventory order. Always report the remaining empty count and task scores. A nonempty guess can be wrong.

### Local tile inspection

For a final review of unresolved visible images, add --tile-review to a document read with --spot, --rescue-empty and the four-reader word policy. The reader constructs four overlapping windows with the original page geometry. Within each it limits the raster to a 1,536-pixel long edge and runs the detector at edge 960. This path can inspect pages that exceeded the preceding contrast transformation's pixel cap. It still requires the source image in memory. The document renderer has its own page pixel limit.

The detector supplies at most 20 deduplicated regions to OpenOCRv2 AR and the small Paddle recognizer. The rule retains case-insensitive agreement with a confidence check, or a strong multi-character observation. It does not fill a page with guessed text when both readers lack sufficient evidence. Original boxes and the need for review remain explicit. Whole detected strips count as one region and can degrade word-level localization. The thresholds are engineering choices. Test the transfer to new documents before integration.

```sh
python "$lab/tiles.py" "$STOCK_RUN" "$ENGINES" "$SEQUENCE" "$work/recovered.jsonl" "$work/tiles.jsonl"
python "$lab/openocr_score.py" --dataset "$DATASET" --raw "$work/tiles.jsonl" --output-dir "$work/tiles"
python "$lab/frozen_metrics.py" --dataset "$DATASET" --full "$STOCK_RUN/evaluation" "$work/mixed" "$work/recovered" "$work/tiles"
```
