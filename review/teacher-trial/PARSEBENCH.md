# ParseBench v1 comparison

Use a scratch directory on Linux, Python 3.12 and the released CLI binaries for the two commits.
Set `$REPO` to the checkout with the integration and `$LIB` to a local Librarian library with the OCR engines.
Set `$PDFIUM` to the 8066 shared object. The runner verifies these assets against
`review/evidence/06-finish-line/checks/engines.sha256`.
The optional structure run also needs layout, table-boxes, table-encoder and table-decoder model directories.

## Prepare

Copy acquire_parsebench.py and trial_parsebench.py from tools/bench/comparison into the scratch directory. Run the commands there.

```sh
git clone https://github.com/run-llama/ParseBench.git upstream
git -C upstream checkout 565cf06b5c89250e128308a3c10a682da076f2ae
uv venv --python 3.12 .venv
uv pip install ./upstream markdown2==2.5.6 rapidfuzz==4.0.1 Levenshtein==0.28.0 \
  scipy==1.18.1 numpy==2.5.5 beautifulsoup4==4.15.0 lxml==6.2.1
.venv/bin/python acquire_parsebench.py data
```

The downloader checks all labels and PDFs against the pinned Hugging Face tree.
The runner also checks the evaluator Python tree, label hashes and entire input hash per part.

## Run

Set CPU affinity to at most four permitted CPUs for each parse. The concurrent structure text run used the CPUs recorded in its receipt. Use fresh output directories per build and mode.

```sh
set -eu
run_pb() {
    local tag=$1 binary=$2 mode=$3 part=$4
    shift 4
    local jobs=4
    if [ "$mode" = structure ]; then jobs=2; fi
    taskset -c 5-8 .venv/bin/python trial_parsebench.py --repo "$REPO" --data data \
      --binary "$binary" --library "$LIB" --pdfium "$PDFIUM" --jobs "$jobs" \
      --mode "$mode" --part "$part" --out results/"$tag-$mode-$part" "$@"
}
for part in table text; do
    run_pb base "$BASE_CLI" fast "$part"
    run_pb base "$BASE_CLI" selective "$part" --reference "results/base-fast-$part" --cross-mode
    for mode in fast selective; do
        run_pb combined "$COMBINED_CLI" "$mode" "$part" --reference "results/base-$mode-$part"
    done
done
```

Optional model trial with the same inputs and flags.

```sh
for part in table text; do
    run_pb combined "$COMBINED_CLI" structure "$part" --reference "results/combined-selective-$part" --cross-mode
done
```

## Interpret

Every parse reads the actual PDFs anew. The parser flags include word export, furniture and link labels.
Fast has OCR off. Selective uses local Paddle OCR with Tesseract hidden.
Structure adds `--structure=all` to Selective. Elapsed time records the parser invocation including exports.
Wall times from shared hardware serve as diagnostic measurements.

Evaluation uses the official v1 rules via `scoretext.measure` in the finish-line archive,
the Librarian Markdown adapter, offline scoring and LLM normalization off.
The table score uses 503 cases, semantic formatting uses the 456 applicable cases out of 476,
and content faithfulness uses 506. The two text tasks share a 507-file parse.
Development and reserved split by source exactly as in the historical adapter.
Repeated checks make these sets useful for regressions. Reserve fresh data for independent claims.

A reference run accelerates scoring. Matching input digests, matching score configuration, and
byte-identical Markdown permit reuse. Changed pages are scored on both sides and their differences
are added to the reference totals. `--cross-mode` requires the same binary. Omit both reference
options for a full independent score. Use `--step parse` and `--step score` for separate stages.
Share aggregate JSON receipts only. Keep the input data, Markdown and diagnostic logs private.

If a parse fails, the runner saves stderr and file-level JSON in private-errors.log and private-status.jsonl in its scratch folder. Keep those files private. Use a new output directory for a rerun. Report the failed attempt alongside any successful retry. The original harness captured stderr alone.

## December 27 recheck

For a fresh run use the scripts in the current checkout directly. The comparison runner imports dp_pair.py and the optional paired rescore imports public_pairs.py and score_published.py. The command examples above can point at the absolute path to trial_parsebench.py. Install all eight script recognizers. The runner pins their weights and dictionaries as well as the four structure weights from the earlier review. The added standard profile uses `--ocr=standard --structure=all`.

Run `score_published.py --repo "$REPO" --data data --cache public` in the same Python environment to populate the verified public output cache. For a complete paired score add `--agentic public` to trial_parsebench.py with no reference run. It evaluates both Markdown files for every case with identical settings. The public totals must match agentic.json. The interval resamples source groups with replacement, preserving page weights. The grouping function uses filenames and can miss related sources. Diagnostics include paired applicable cases. Missing component pairs are counted separately. The target metric must have identical eligibility for both parsers.

Every staging folder uses independent copies. Creating or deleting hard links mutates the inode metadata timestamp, which can legitimately trip the parser's source-change check. The pinned aggregate hash covers staged bytes. Each accepted parse now requires complete fresh source reports, zero degradation notes, expected Markdown and layout inventories, and balanced character and word counts. Retry counts appear in receipts. Failed run folders remain private.
