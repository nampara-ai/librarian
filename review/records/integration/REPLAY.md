# Replaying the integration

Two source revisions define the comparison. The baseline is 005f9d442774c099518e826e40a7538b14ed61c9. The candidate is 894abf5e617a8dfbba9c434337e6d529f214159d. Use a private scratch directory outside the checkout for every command. Distribute aggregate results only. Individual documents and extracted material stay outside Git.

## Build and pin

On Linux x86-64, build each checkout in a separate directory. The local comparison used these release overrides on both builds. Set BEFORE and AFTER to the absolute paths to the resulting executables, PDFIUM to the reviewed Linux PDFium 8066 shared library and BENCH to the absolute path of this branch's tools/bench directory. For each build record the revision, tree, compiler and executable digest.

```bash
umask 077
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_OPT_LEVEL=2
cargo build --locked --release -p librarian-cli --bin librarian
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --no-fail-fast
```

## Native PDF and cross-format controls

Use the packages from the [previous transfer](../transfer/VALIDATION.md). The generator uses Python 3.12.16, ReportLab 4.4.10 and blake3 1.0.12. PDF creation is deterministic in the tested environment. A mismatched answer digest stops scoring. Replay from an empty directory.

```bash
export BEFORE AFTER PDFIUM
bash "$BENCH/record_grid_replay.sh"
```

Each of eight geometries has eight variants. Plain is one complete row of headings. Flat duplicates literal parent strings over repeated period cycles. Group has horizontal and vertical merges. Sparse removes two of every three amounts. Short insets internal vertical strokes. Broken omits one horizontal body segment. Shifted aligns the group label on the left. Ragged omits one vertical body segment. All numbers are unique within a page, including signs and two places after the decimal point. The evaluator verifies the input hash and passes the parse digest to the records reader.

An exact grid matches every nonempty cell's literal string, address and both extents. The generated grid omits empty sparse body slots. The exact test also checks for extra emitted cells, including empty slots. Each linked amount needs its exact signed value, physical address, printed row label and entire ordered heading path. Partial means the correct position and row with a proper suffix of the expected heading. A conflict includes a nonempty wrong heading, a wrong address or a wrong label. Missing tables count against coverage. Other figures include headings mistaken for money. The grid is a development control. It inspired the repeated-parent rule. Treat improvements on it as mechanism checks.

The date probe tests the records step on identical installed layouts produced by AFTER in four document formats. A supported value means full literal ancestry and placement. Some labels deliberately describe impossible or duplicate dates. For those probes look at header abstentions and review flags. Do not count withdrawal of an unsupported inference as a recovered value. The separate exhaustive probe checks only the Gregorian date helper.

## Independent public statements

```bash
python -B "$BENCH/record_public_grid/replay.py" --rootplus "$BEFORE" --candidate "$AFTER" --pdfium "$PDFIUM" > public.json
```

Use PyMuPDF 1.26.6, Poppler pdftotext 25.03.0, curl and blake3 1.0.12. The public script pins the original bytes and verifies the answer key before scoring. The version under tools/bench has import sorting for repository lint. It checks the public scorer digest. The private frozen scorer had SHA-256 dc878c17c62c13ec850278cf408a67a1eaeefaca9aae8c39ae4308c5f7339c3e. The shared truth digest is c27e1daede6c9ffc97285c99468b49e69c34dfba7f0b36407557dc7661d5e90a. See [the 2021 filings protocol](external/PROTOCOL.md) and [reproduction steps](external/REPLAY.md) for the separate HTML and workbook evaluation.

## Paired regression suites

Use the [archived comparison setup](../../../tools/bench/comparison/README.md). Preserve the locked reference checkout at 5e01991435a0a44d0c903a0efd57cceac7e8bd2b. The evaluation adapters come from this branch. Set REPO, DP_PY, PB_PY and SO per that guide. Use absolute paths. From an empty private directory stage the pinned DP archive under bench, the three ParseBench v1 labels and 1,010 PDF inputs under data and the public results cache under agentic. The model-free Fast test uses an empty engine directory with explicit PDFium. The run scheduler can finish the text baseline during candidate table scoring. The scoring steps below run in dependency order.

```bash
set -eu
umask 077
export PYTHONDONTWRITEBYTECODE=1 LLAMACLOUD_BENCH_LLM_NORMALIZATION=off PYTHONPATH=""
export OMP_NUM_THREADS=1 OMP_THREAD_LIMIT=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1
SCRIPTS="$BENCH/comparison"
mkdir empty
taskset -c 0-3 "$DP_PY" -B "$SCRIPTS/dp_pair.py" --repo "$REPO" \
  --library "$PWD/empty" --pdfium "$SO" --before "$BEFORE" --after "$AFTER" \
  --modes fast --jobs 4 --pairs 4 --out "$PWD/dp-results"
for part in table text; do
  for side in rootplus candidate; do
    bin="$BEFORE"
    if test "$side" = candidate; then bin="$AFTER"; fi
    trial=(taskset -c 0-3 "$PB_PY" -B "$SCRIPTS/trial_parsebench.py" --repo "$REPO"
      --data data --part "$part" --mode fast --jobs 4 --out "$side-$part")
    "${trial[@]}" --step parse --binary "$bin" --library "$PWD/empty" --pdfium "$SO" --batch-size 40
    if test "$side" = rootplus; then
      "${trial[@]}" --step score --agentic agentic
      for file in "rootplus-$part"/*.agentic.json; do
        ln "$file" "${file%.agentic.json}.json"
      done
    else
      "${trial[@]}" --step score --reference "rootplus-$part"
    fi
  done
done
```

The unmodified ParseBench harness checks input, evaluator, reference and Markdown digests. Rootplus and the published Nutrient DWS Agentic outputs are rescored together. For the incremental comparison the plain JSON filename is an additional hard link to that complete reference score. The harness compares every Markdown file byte for byte, rescoring both versions of every change and applying the paired differences to the unrounded reference totals. Identical outputs retain their verified scores. The interval stored inside the agentic receipt describes the baseline against the archive. It does not describe the candidate. The two text groups use overlapping inputs. Their counts must stay separate.

The local stress run uses tools/bench/sweep.py with four pinned CPUs, four jobs, a 60-second per-file timeout, reviewed PDFium and the previous 1,530-file corpus. For the band comparison recreate the [fixed panels](../transfer/BAND_TRANSFER.md), prepare a new layout directory for every split and executable and parse with --plain --furniture --words --jobs 1. Verify the locked truth using record_band_relations.py on the parent of those splits and record_band_placement.py on its public subdirectory. Follow the earlier transfer documentation to prepare the two sets of workbooks, common HTML layouts and the Node bindings. Use the same reader pair for record_workbook_addresses.py and record_delivery.py.
