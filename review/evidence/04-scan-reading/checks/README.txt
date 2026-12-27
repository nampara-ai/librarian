REPRODUCING THE RUN

Use verify-local.sh with absolute paths to the source checkout and a new result directory. It builds the command-line program and invokes the repository evaluation drivers on both halves. Set OD_BENCH to the pinned OpenDataLoader checkout, OD_PYTHON to its Python interpreter, PB_DATA to the dataset root with docs/ and the three JSONL manifests, PB_PYTHON to the interpreter alongside the pinned parse-bench executable, PADDLE_LIBRARY to a stock library with the local OCR engines installed, and PDFIUM to the shared library. Use a separate empty workspace for the unconfigured reader. Install English Tesseract for the control. To limit the entire process tree, use taskset -c 0-3 on Linux with those four logical CPUs available. The example for a single machine follows.

taskset -c 0-3 bash verify-local.sh "$REPO" "$NEW_RESULTS"

For an optional general robustness check, set SWEEP to a local directory with the test PDFs. The release comparisons used Linux x86-64 release builds, Rust 1.96.0, local PDFium, at most four logical CPUs per public benchmark parse command, OMP_THREAD_LIMIT=1, no remote model and no optional structure model. The OCR engine cache is local. Consult pins.json and the engine hashes. Do not confuse the SHA-256 of a wrapper script with a binary. The separate profile digests record both.

PRIMARY SOURCES

https://github.com/opendataloader-project/opendataloader-bench/tree/7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109
https://github.com/run-llama/ParseBench/tree/565cf06b5c89250e128308a3c10a682da076f2ae
https://huggingface.co/datasets/llamaindex/ParseBench/tree/c09a5adbece6786e5c09eb7d9c012b22e83cadaa
https://github.com/run-llama/ParseBench/blob/565cf06b5c89250e128308a3c10a682da076f2ae/leaderboard.csv#L97
https://huggingface.co/datasets/opendatalab/OmniDocBench/tree/aa1ee96d106dbe53d0ae59474d75c6e6d9b53fec
https://huggingface.co/datasets/apoidea/pubtabnet-html/tree/0d58324674ff93825c972f7fdfd2887e0ae0a247
https://guillaumejaume.github.io/FUNSD/dataset.zip
https://huggingface.co/datasets/allenai/olmOCR-bench/tree/54a96a6fb6a2bd3b297e59869491db4d3625b711

METHODS

The research scripts here preserve the local experiment. They reference the workspace layout used for these runs. For a standalone rerun use verify-local.sh. It scores every group via the stock repository wrappers. The archived research scripts expect fresh input trees named librarian/, pbdata/, pbeval/src/, od/ and a local setup file env.sh. The two interpreter environments used Python 3.12. The external kits include download details, input selection, scoring rules and digests. Their metrics are internal diagnostics.

The public scores in the report used the repository ParseBench adapter and the pinned Python evaluator. The batch runner shares the same parse when two tasks use the same PDF. It uses the repository half assignment. Language model normalization is off via LLAMACLOUD_BENCH_LLM_NORMALIZATION=off. The scoring adapter runs the evaluator in memory. The earlier full CLI cross-check and normalization check are for the earlier d77d3cc comparisons. All inputs were parsed again for the final profiles. Development evaluation reuses exact Markdown hashes under a matching dataset and scorer fingerprint. A byte-identical group can reuse its score. A changed reserved group is scored in full. No empty predictions are dropped. See split-audit.json and pbeval/. The final ParseBench Tesseract rerun used three logical CPUs. The earlier intermediates named clean and cleants used an additional shortcut for 46e70f4. That follow-up touched the embedded transcript path alone. We replayed all PDFs with hidden words identified by OCR-off output and kept the frozen prior output for every other document. The final build uses the full input lists.

ParseBench labels in the research scripts map as follows.
weight, assisted, paddle correspond to d77d3cc with OCR off, Tesseract and Paddle.
sprintfast, sprintts, sprint correspond to 8ed2422 in the same order.
cleants and clean correspond to 46e70f4 with Tesseract and Paddle.
goldfast, goldts and gold correspond to 903197c with OCR off, Tesseract and Paddle.

For OpenDataLoader, benchmark.py runs and scores the complete predictions with the repository adapter and the OpenDataLoader evaluator. The paired analysis resamples the same eligible page IDs on both sides. For ParseBench, goldpaired.py resamples whole source documents on the reserved half with all their eligible tests together. It checks the paired changes against the reported means. Only Librarian variants can be paired on ParseBench. The percentile intervals describe these samples. They do not correct for repeated analysis or shared training data.

scan-results contains the cell-level diagnosis on previously examined images, plus synthetic controls. fresh-text and fresh-table contain the first transfer sample. The raw-scan extension was motivated by that sample. fresh-blind contains the second, separately locked sample for that extension. Recreating the data requires the pinned external assets. The included scripts are research tools. They do not enter the product build.
