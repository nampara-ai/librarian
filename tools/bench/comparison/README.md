# Archived CPU comparisons

See the [December 2026 parser comparison](../../../docs/PARSER_COMPARISON.md) for local timings, scores, coverage and known omissions.

These scripts replay two fixed archives. They run outside the product. No firm material or provider account is needed. Report the two comparisons independently. Tune on development only. Report holdout aggregates separately. Never inspect individual holdout cases or export page data.

## Run directory and interpreters

Use one Bash session in a private, writable directory outside the checkouts. Relative arguments resolve there. Use a file system that supports hard links and directory symlinks. Parsed inputs are independent file copies. A hard link publishes completed JSON locally. Supply absolute paths below.

| Variable | Required path |
| --- | --- |
| `SCRIPTS` | This `tools/bench/comparison` directory with all six scripts |
| `REPO` | Separate authorized Librarian checkout at `5e01991435a0a44d0c903a0efd57cceac7e8bd2b` with `tools/bench` and `review` |
| `CLI`, `LIB` | Candidate Librarian executable and workspace containing `engines/` |
| `DP_PY` | Python executable with `rapidfuzz`, `beautifulsoup4`, `lxml` and `apted` |
| `PB_PY` | Python executable with `parse-bench` from v1 archive `565cf06b5c89250e128308a3c10a682da076f2ae` and its dependencies, including `markdown2`, `rapidfuzz`, `numpy`, `scipy`, `lxml`, `beautifulsoup4` and `Levenshtein` |

The comparison scripts use `hashlib.file_digest` from Python 3.11 or later. Use Python 3.12 for the archived ParseBench installation below. [DP-Bench](dp_pair.py#L327-L340) and [ParseBench](trial_parsebench.py#L383-L403) check evaluator files by SHA-256. The installed `parse_bench` tree of `.py` files must hash to `8ef05b0de760d0948336a360b4b14c13b4beebaf2e5c454dc0444dd409aec394`. Both runners record package versions, accept `--jobs` 1–4 and hide external tools from the parser.

### Prepare the evaluation environments

Here is one way to stage the interpreters with `uv` and Git on a connected workstation. Prepare the documents and models there as well. Use a private directory. Keep these dependencies outside the product bundle. The reference checkout also provides the exact evaluator and historical receipts.

~~~bash
umask 077
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1 LLAMACLOUD_BENCH_LLM_NORMALIZATION=off
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1
uv venv --python 3.12 dp-venv
uv venv --python 3.12 pb-venv
DP_PY="$PWD/dp-venv/bin/python"
PB_PY="$PWD/pb-venv/bin/python"
git clone https://github.com/run-llama/ParseBench.git upstream
git -C upstream checkout --detach 565cf06b5c89250e128308a3c10a682da076f2ae
uv pip install --python "$DP_PY" apted==1.1.0 beautifulsoup4==4.15.0 lxml==6.2.1 rapidfuzz==4.0.1
uv pip install --python "$PB_PY" ./upstream markdown2==2.5.6 rapidfuzz==4.0.1 Levenshtein==0.28.0 \
  scipy==1.18.1 numpy==2.5.5 beautifulsoup4==4.15.0 lxml==6.2.1
test "$(git -C "$REPO" rev-parse HEAD)" = 5e01991435a0a44d0c903a0efd57cceac7e8bd2b
~~~

The [reference revision](https://github.com/nampara-ai/librarian/tree/5e01991435a0a44d0c903a0efd57cceac7e8bd2b/review) contains the pinned checkout. The current examples use one worker and the Standard profile, which runs OCR and enables structure on all pages. Keep mode, workers, executable fingerprint, storage location and timings with any comparison. Stage the cache first and deny network access during measurement.

## Choose one runtime

**macOS on Apple silicon** requires arm64 or aarch64 Python. Supply the [original distributions](trial_runtime.py#L22-L38). Installed PDFium and `$LIB/engines/onnxruntime/lib/libonnxruntime.1.22.0.dylib` must match their archive members.

| Variable | Archive | SHA-256 |
| --- | --- | --- |
| `TGZ` | PDFium 8066 `pdfium-mac-arm64.tgz` | `336219e80580b93c6523f44db7dc1de59cc497b13a7390ddac84223f68ca162b` |
| `NUPKG` | `microsoft.ml.onnxruntime.1.22.0.nupkg` | `d571e63a2329baacb713f441e65ad75284de354db6e1ac435fe4bebbb417986a` |

```bash
engine=(--library "$LIB" --pdfium "$LIB/engines/pdfium/lib/libpdfium.dylib"
        --pdfium-archive "$TGZ" --onnxruntime-archive "$NUPKG")
```

**Linux x86-64** uses the reviewed `libpdfium.so` as `SO`. OCR needs `$LIB/engines/onnxruntime/lib/{libonnxruntime.so.1.22.0,libonnxruntime_providers_shared.so}`. DP timing reads `/proc/cpuinfo` and `/proc/meminfo`.

```bash
engine=(--library "$LIB" --pdfium "$SO")
```

`checks/` below means `$REPO/review/evidence/06-finish-line/checks/`. Its `engines.sha256` pins Linux libraries and both platforms’ OCR files. Supply `inference.onnx` and `inference.yml` in all 11 [OCR folders](trial_runtime.py#L39-L52) under `$LIB/engines/`. Except for explicit PDFium, [managed files](trial_runtime.py#L121-L239) require regular paths without redirects and one matching entry per basename in the folder’s `manifest.json`.

For `fast` alone omit ONNX Runtime and OCR assets. DP `all`, ParseBench `structure` and both `standard` modes add four `model.onnx` files pinned by `$REPO/review/teacher-trial/pb/combined-structure-table-receipt.json`. DP `careful` requires those models plus pinned `vision/{model,projector}.gguf` and a CPU-only `--llama-server`.

## DP-Bench against archived Nutrient

Set `BENCH` to the [opendataloader-bench](https://github.com/opendataloader-project/opendataloader-bench) root at `7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109`. [Frozen hashes](dp_pair.py#L36-L42) cover the 200 single-page PDFs in `pdfs/`, `ground-truth/markdown/`, `prediction/nutrient/markdown/` and `prediction/nutrient/evaluation.json`.

```bash
"$DP_PY" -B "$SCRIPTS/dp_pair.py" --repo "$REPO" --bench "$BENCH" \
  --after "$CLI" "${engine[@]}" --modes standard --jobs 1 --pairs 1 --out dp
```

Use a new `--out` for every attempt. Run each mode in a separate directory to protect finished reports if a later process stops. For an alternating comparison, add `--before "$PREVIOUS_CLI"` and increase `--pairs`. Each pair then contains both engines. Preserve the final `report.json`. There is no DP resume flag. The [rescore](dp_pair.py#L393-L422) must reproduce seven archived means within `1e-12`. Repeats must preserve routes, Markdown and layouts excluding timing. Only local binaries are timed. Optional `--before` adds a local baseline. `--reference-only` takes neither binary.

In `dp/report.json`, `paired.after_standard_minus_nutrient` gives [paired deltas and 95% bootstrap intervals](dp_pair.py#L273-L308) by eligible PDF ID. Odd IDs are development, even IDs are holdout and `all` combines both.

## ParseBench v1 against archived Nutrient DWS Agentic

[Staging](acquire_parsebench.py) needs `curl` and authorized HTTPS access to Hugging Face even on retries. Rerun to fetch missing files. Existing files are verified and conflicts stop staging. Skip this command offline with complete `data/` and `agentic/` directories.

| Input | Revision |
| --- | --- |
| v1 labels and PDFs | `c09a5adbece6786e5c09eb7d9c012b22e83cadaa` |
| Submission document trees | `2805a1d940f95a203e0ae4b88be9934f7765b3fc` |
| `nutrient_dws_agentic` predictions | `201e7101eea84c7f04e5d71076c1e7b989a7a589` |

```bash
"$PB_PY" -B "$SCRIPTS/acquire_parsebench.py" data --agentic agentic
```

Under `data/`, keep [the three labels](trial_parsebench.py#L38-L54) `{table,text_formatting,text_content}.jsonl` and 1,010 PDFs in `docs/{table,text}/`. The `agentic/` cache holds `{table,text}-tree.json`, `nuttable.jsonl` and `nuttext.jsonl`. This optional [offline rescore](score_published.py) reads the cache and prints aggregate JSON.

```bash
"$PB_PY" -B "$SCRIPTS/score_published.py" --repo "$REPO" --data data --cache agentic
```

The recorded comparison used different parser builds. Set `CLI_TABLE` to the absolute executable path built at `273605169b04c8034c32787752efc32cbc5683bb` and `CLI_TEXT` to the one at `73bb51e67c85dd9de44d9ea7621f5005487ced66`. The [record](mac-2026-12-27.json) includes both executable digests under `parsebench_v1.<part>.run.binary_sha256`. Check the selected digest before calling a run binary-identical. A local rebuild can differ. To measure a new candidate, set both variables to that executable and retain its new fingerprints.

Run once with `part=table` (503 PDFs) and again with `part=text` (507 distinct PDFs across both text groups). Use a new output per mode and part. Set `BATCH` to 1–507 PDFs per process or 0 for the whole part. The optional selective profile reads `checks/lab6/files.json`. Scoring needs `checks/race-pb.json` and `checks/pbeval/scoretext.py`.

```bash
part=table
case "$part" in
  table) binary="${CLI_TABLE:?Set CLI_TABLE}" ;;
  text) binary="${CLI_TEXT:?Set CLI_TEXT}" ;;
  *) exit 2 ;;
esac
shasum -a 256 "$binary"
BATCH=40
trial=("$PB_PY" -B "$SCRIPTS/trial_parsebench.py" --repo "$REPO" --data data
       --part "$part" --mode standard --jobs 1 --out "pb-$part")
"${trial[@]}" --step parse --binary "$binary" "${engine[@]}" --batch-size "$BATCH" &&
  "${trial[@]}" --step score --agentic agentic
```

Elapsed time sums accepted batches, including reused checkpoints. Interrupted or discarded work is outside that total. Inspect `reused_batches` and `retried_files` before interpreting times.

If parsing stopped before `receipt.json`, add `--resume` to the same parse command. Keep `manifest.json`, `batches/`, platform, CPU count and affinity, scripts, binary, engines, inputs, flags, jobs and batch size unchanged. [Recovery](trial_parsebench.py#L282-L340) rechecks summaries, accounting and Markdown. With `receipt.json` rerun only scoring. Existing scores must match exactly. Local `--reference` excludes `--agentic`.

| Score file under the part output | Target | Eligible / inputs |
| --- | --- | --- |
| `table.agentic.json` | `grits_trm_composite` | 503 / 503 |
| `text_formatting.agentic.json` | `semantic_formatting` | 456 / 476 |
| `text_content.agentic.json` | `content_faithfulness` | 506 / 506 |

The [document check](acquire_parsebench.py#L58-L74) verifies identical PDF bytes. [Pairing](public_pairs.py#L24-L71) requires one nonempty published prediction per ID, matching target eligibility and finite scores. Both sides use v1 rules with LLM normalization off. Each split and the full set must reproduce [archived counts exactly and means within `1e-10`](trial_parsebench.py#L618-L642) from `$REPO/review/teacher-trial/agentic.json`.

Read `agentic.splits.dev` and `agentic.splits.hold` separately. `agentic.difference` combines both as candidate minus published, with a [PDF-weighted 95% interval resampling source groups inferred from filenames](public_pairs.py#L73-L110). `delta_from_archive` uses earlier Librarian runs.

## Coverage and interpretation

These are local paired Markdown evaluations of the selected v1 tasks. They do not cover every ParseBench task, ParseBench v2, a current commercial product, deployment speed or client accuracy. Treat repeat use of a held-out aggregate as regression monitoring. Use fresh documents to support an independent product claim.

## Stop conditions

Stop on any hash, coverage or export mismatch. [Parser reports](trial_runtime.py#L242-L260) require exit zero, one fresh row per input, positive attempts and pages, and no errors, notes or model calls. Layouts must account for each word once, match reported word totals and satisfy `chars_in = chars_out + hyphens_removed`. Keep `private-errors.log-*` and `private-status.jsonl-*` local.
