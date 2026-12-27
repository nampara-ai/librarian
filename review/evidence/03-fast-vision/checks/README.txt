REPRODUCTION NOTES

For the public benchmarks use ../verify-local.sh. It builds the Linux
CLI and runs the repository benchmark tools on both halves. The
selective run uses a short executable wrapper to append the CLI option.
Use a fresh workspace and empty Librarian settings. Set the required environment variables listed in
the script. PB_PYTHON must be in the same bin folder as parse-bench.
PB_DATA must contain table.jsonl, text_formatting.jsonl, text_content.jsonl
and docs/. The evaluator needs the Python dependencies in the pinned
ParseBench checkout. LLAMACLOUD_BENCH_LLM_NORMALIZATION=off. The standard
benchmark tools load local files. Download the public datasets separately.

https://github.com/opendataloader-project/opendataloader-bench/tree/7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109
https://github.com/run-llama/ParseBench/tree/565cf06b5c89250e128308a3c10a682da076f2ae
https://huggingface.co/datasets/llamaindex/ParseBench/tree/c09a5adbece6786e5c09eb7d9c012b22e83cadaa
https://github.com/run-llama/ParseBench/blob/565cf06b5c89250e128308a3c10a682da076f2ae/leaderboard.csv#L97
https://huggingface.co/datasets/opendatalab/OmniDocBench/tree/aa1ee96d106dbe53d0ae59474d75c6e6d9b53fec
https://github.com/tabulapdf/tabula-java/tree/2cdf3b4fd3f7e921dca8cc6814cdd9316be40f0f

The additional research scripts here record the methods and directory
layout used by the experiment. Copy them to an empty, local work area.
They expect a sibling tree named librarian/ and input directories od/,
pbdata/, sweep/ and external-tabula/. Use new output folders. Python 3.12,
Rust 1.96.0 and PDFium from pypdfium2 5.13.0 were used. Point PDFIUM at its
shared library. The CPU affinity examples use Linux CPUs 0 through 8 on the
test host. Adapt these to your machine. Build settings match verify-local.sh.
Tesseract 5.5.0 with English data supplied OCR. The scripts use installed
Python packages, including PyMuPDF, ReportLab, NumPy, SciPy, BeautifulSoup,
Pillow and RapidFuzz. Put the pinned evaluator environment at pbeval/venv.
The script files are research aids and require the original folder layout.

current-opt   388df9c   previous fast engine
vision-opt    a545311   initial vision and table changes
weight-opt    d77d3cc   stronger contrast rule for searchable scans

Run evaluate-final.py with each of current, vision and routed, followed by
the argument parse, score or text. The original current table and formatting
outputs came from the previous experiment. Generate those with bench.py
currentdev table text_formatting --binary current-opt and repeat with
currenthold and --half hold. Use evaluate-final.py current parse and text
to add content. The previous scores cache is optional for development.
Run weighteval.py weight and weighteval.py assisted after vision and routed.
The prefixes routed and assisted select local OCR. Each stage requires a
new result directory. Text and formatting reuse the same output when their
PDF paths are identical. The content sets add 12 and 19 input PDFs across
the two halves. The scoring scripts retain aggregate metrics for the held-out half.

pbeval/score.py uses the official evaluator with the repository's HTML
table adapter. scoretext.py memoizes repeated string normalizations within
a worker. A second run without that cache gave identical per-document
metrics across all 253 development examples in the baseline. Score averages
use the count of applicable examples. Duplicated outputs reuse measurements
only when the Markdown is byte-identical. If a single held-out output
changed in a group, the group was rescored. The external reference
scores came from the pinned release and separate stored outputs.

The split audit compares PDF hashes, repository document grouping keys
and Jaccard similarity of token sets formed from five-token windows.
The similarity threshold is 0.80. Runs of digits become a zero. The
similarity test requires at least 40 tokens per rendering. It cannot
rule out all shared templates or undocumented model training overlap.

EXTERNAL CHECKS

OmniDocBench supplied two independent input groups. Put the pinned
OmniDocBench.json at omni/labels.json. Run omni/pick.py and then
omni/searchable.py. These create the separate 48-page image check and
its searchable copies. Use makeexternal.py for the Tabula subset.
externalcheck.py before current-opt and externalcheck.py after vision-opt
compare the first two builds. Use externalcheck.py optical vision-opt
--ocr=selective for the selective check. Title matching ignores case,
punctuation and spaces. The maximum one-to-one match uses a character
similarity threshold of 85 percent. The title and table measures on these
samples are lab diagnostics, distinct from official OmniDocBench scores.
The Tabula CSVs can describe a subset of the tables on a page. Treat the
exact cell comparison only as a regression check.

The native-eval protocol describes the independently generated 177 tables.
Generate these after omni/pick.py. Use an empty native-eval/set directory.
Preserve the supplied freeze.json separately, then run generate.py in
native-eval and freeze.py using the evaluator environment. Compare file
hashes. PDF rasterizers and library versions can affect file hashes.
Run bash native-eval/run.sh ./current-opt ./vision-opt in the work area.
The external suite tested the first frozen vision commit. Its inputs are
native text tables. The next commit changed hidden scan typography only.
Files named summary.json and hashes.json preserve the original results.

The first typecheck folder documents the real-page raster diagnostic.
The second, typecheck2, uses synthetic text and holds out all 60 original
PDFs. Follow run.txt in each folder. The first diagnostic became a
calibration set after it revealed excess bold. The second one was sealed
before testing the revised code. Preserve results and manifests before
regenerating. The stroke experiment can be reconstructed using typestats.py,
stylegrid.py and rustc -O --edition=2024 weightlab.rs on the first vision
commit. That surrogate rasterization was used to investigate sensitivity.
The actual CLI produced all reported scores.

All fixtures, individual document outputs, training material and model
assets are excluded from this kit. See measurements.json in the parent
folder for pins, JSON digests and machine-readable full scores.

ADDITIONAL COMMANDS

Start from a fresh work directory with a copy of checks/ as its contents.
Use original source checkouts and keep recorded results separate. The
independent CLI check used the same ParseBench PDF and JSONL inputs with
--half all and both --group table and --group text_formatting. The name
"independent" refers to the scoring route, which uses the upstream CLI.
The extra input data for generalization came from other sources.

    python externalcheck.py weight weight-opt
    python externalcheck.py assisted weight-opt --ocr=selective
    python leakage.py
    pbeval/venv/bin/python pbeval/paired.py
    taskset -c 0-3 python speedfinal.py
    taskset -c 0-3 python speedquiet.py

The second timing test also records Linux child CPU use. Both runs
measure CLI launch, parsing, workers, output and exit. They exclude
the scoring of results. The paired calculation produces an aggregate
pb-paired.json. It checks each difference against the original means.
There are 20,000 bootstrap draws per metric and pair. The unit is
parsebench.document(path) for ParseBench and page for DP-Bench.

Use the standard DP driver with output directories od-current, od-vision
and od-weight for the three commits. For the last two supply the saved
selective Markdown directories as the extra --compare selective=PATH.
The regular parse uses the same --plain --words --furniture switches.
Use the following commands for the additional paired checks.

    mkdir -p deliver2/checks
    python librarian/tools/bench/score.py od/ground-truth/markdown od/prediction/nutrient/markdown --json od-nutrient-rescore.json
    python odpairs.py
    python summaries.py

The summaries script expects those reports and all five sets of ParseBench
runs. It reads the source pins from pins.json. Set ENG_TRAINEDDATA to the
English data file if necessary. Commit labels correspond to the supplied
source builds. Update them for future runs. The native-eval/final-check.json
digest covers the sorted JSON mapping each of 177 Markdown basenames to its
SHA-256. For calibration, stylegrid.py writes the temporary weightlab.rs
from the stroke source of a545311. Keep the lab outside the Rust workspace.

The final build checks from the checkout were

    cargo fmt --all --check
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cargo test --locked -p librarian-core -p librarian-native --lib --test persistence
