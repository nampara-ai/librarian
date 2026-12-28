# Fast parser and record conservation

## Protocol

Use the same Fast command for both builds. Parse every PDF with the default local text path, furniture and word coordinates, plain Markdown, no OCR or optional structure models. The layout audit then runs the records command against each existing layout. It verifies the digest from the parse receipt, compares every output cell at its original element, row and column, and checks that every emitted heading link resolves to its source. A link outside its printed span requires an explicit inferred address and the group review flag. The audit checks row and section references, traces amount fragments and digits to their physical columns and leaf headers, compares signed decimal interpretations with the original text and recomputes each reported residual in hundredths. A blank or spanning cell must survive. An omitted, changed or duplicate cell fails the audit. Header links measure traceability. Their semantic correctness requires separate reference labels.

The archived comparator consists of previously generated Nutrient Markdown in the pinned OpenDataLoader benchmark. All seven reference scores matched their stored values under the same local evaluator. We ran no vendor software. The recurring odd development and even reserved splits measure regression. Restrict review of the reserved split to aggregate results. No DP answer enters the parser or the records projection.

## Reproduce

Use Rust 1.96.0 with `CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked -p librarian-cli --bin librarian` in each checkout. Keep the executables in separate files and set these variables to their absolute paths.

| Executable | Source | Measurement |
| --- | --- | --- |
| `BASE` | `184bbfd40ca446b1553e92e794cfe8e607291a2e` | Control, Fast and sweep |
| `CANDIDATE` | `c4bbe80e5ea476c61666f227c0cb718d6f7e5ab5` | First freeze, Fast, sweep and records |
| `FISCAL` | `36edca4a55115331453b02c0024805331441a5db` | Fiscal revision, records on the first freeze's layouts |

Set `REPO` to the absolute checkout path containing this audit. Use an empty private directory outside Git. The pinned comparison scripts come from the [review branch](https://github.com/nampara-ai/librarian/tree/170a36888c69ea1ef6dc8d1dca236c129010d4ad/tools/bench/comparison). Fetch that revision first if your clone lacks the object.

The preparer downloads the benchmark at [7af1d8f](https://github.com/opendataloader-project/opendataloader-bench/tree/7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109), verifies PDFium 8066 for Linux x86-64 and creates a Python 3.12 environment with pinned packages. This run used a separate copy of the identical PDFium library, SHA-256 `7670b3c597b02dfa3f98b23b49c3bb52536312f1ea686b739321731b6011f5a9`. Select four permitted logical CPUs. Keep inputs, prediction files, the parse ledger and logs private.

```bash
set -eu
umask 077
git -C "$REPO" archive 170a36888c69ea1ef6dc8d1dca236c129010d4ad tools/bench/comparison | tar -x
B="$PWD/tools/bench/comparison"
bash "$B/prepare_dp.sh"
uv pip install --python env/bin/python blake3==1.0.12
PDFIUM="$PWD/engine/lib/libpdfium.so"
CPUS=4-7
export OMP_NUM_THREADS=1 OMP_THREAD_LIMIT=1 MKL_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1
python3 -B "$B/robustness.py" corpus
status=0
for run in before after
do
  bin="$BASE"
  if [ "$run" = after ]; then bin="$CANDIDATE"; fi
  mkdir "lib-$run"
  taskset -c "$CPUS" env/bin/python -B "$B/dp_pair.py" --repo "$REPO" \
    --library "$PWD/lib-$run" --pdfium "$PDFIUM" --after "$bin" --modes fast \
    --jobs 4 --out "$run-fast"
  taskset -c "$CPUS" python3 -B "$REPO/tools/bench/sweep.py" --jobs 4 \
    --librarian "$bin" --pdfium "$PDFIUM" --library "$PWD/lib-sweep4-$run" corpus || status=1
done
taskset -c "$CPUS" "$CANDIDATE" --library "$PWD/lib-after" parse "$PWD/bench/pdfs" \
  --plain --furniture --words --jobs 4 --create-output --pdfium "$PDFIUM" \
  -o "$PWD/layouts" --json > parse.jsonl
for bin in "$CANDIDATE" "$FISCAL"
do
  taskset -c "$CPUS" env/bin/python -B "$REPO/tools/bench/record_audit.py" \
    --librarian "$bin" --dp "$PWD/bench/pdfs" "$PWD/layouts"
done
test "$status" -eq 0
```

Each separate `report.json` calls its measured engine `after_fast`. Compare its scores across the two runs. Inspect `timing.fast.trials[0].after` in each report for input counts, accounting, the Markdown digest and the layout digest excluding timing. Layouts retain absolute source paths, so a different checkout can produce a different layout digest. Compare both builds using the same folder. The audit also accepts a fresh, successful parse folder without `--dp`. In that case it checks the recorded source digests against the layouts without opening the original documents. A copied or untrusted receipt cannot authenticate a source.

## Results

Host for both builds was shared Linux x86-64 on an Intel Xeon Platinum 8573C with nine logical CPUs visible and 9.73 GiB of memory. Each invocation used CPUs 4 through 7. Timings describe unoptimized development binaries under variable loads. No GPU or dedicated Mac was tested.

Scores use a 0 to 100 scale. The eligible page counts for overall, order, tables and headings are 100, 100, 17, 63 for development and 100, 100, 25, 44 for the reserved half.

| Group | Engine | Overall | Order | Tables | Headings |
| --- | --- | ---: | ---: | ---: | ---: |
| Development | Fast, both | 93.69 | 94.11 | 98.19 | 91.60 |
| Development | Nutrient archive | 87.62 | 92.28 | 71.77 | 79.86 |
| Reserved | Fast, both | 89.11 | 92.94 | 74.55 | 81.75 |
| Reserved | Nutrient archive | 89.39 | 92.72 | 70.15 | 84.83 |
| All | Fast, both | 91.40 | 93.53 | 84.12 | 87.55 |
| All | Nutrient archive | 88.51 | 92.50 | 70.81 | 81.90 |

The development split contributes a large share of the observed advantage. On the reserved half, Fast trails the archive on overall and headings. The 95% paired intervals on the reserved split include zero for all four scores. These are descriptive intervals from 10,000 resamples of eligible documents with replacement, seed 20261226. Positive differences favor Fast. Counts refer to documents.

| Reserved metric | Difference | Paired 95% interval | Fast higher | Equal | Archive higher |
| --- | ---: | ---: | ---: | ---: | ---: |
| Overall | -0.28 | -2.25 to +1.52 | 36 | 7 | 57 |
| Reading order | +0.22 | -0.90 to +1.33 | 35 | 7 | 58 |
| Tables | +4.40 | -2.52 to +11.63 | 12 | 9 | 4 |
| Headings | -3.08 | -10.08 to +3.04 | 15 | 2 | 27 |

Both debug binaries completed all 200 files with 62,473 words, zero retries, no notes, no OCR or optional structure pages, no unassigned or duplicate words and no character accounting failures. Their Markdown and layout fingerprints matched for the same paths after timing removal from the layouts.

| Receipt | SHA-256 |
| --- | --- |
| Control executable | `f86dbc6a311b74aeef81e690057f075bf0f6913a788ce8acd58e343045f50452` |
| Candidate executable | `25cc1d6d8d64d5c17ac028ceda94346ce4ae31e3caf7842ad87ab7f61ba1a7e8` |
| Fiscal executable | `125fd891eca3de26c035c8bb99822fef9927e025067a332049aec278e406bc49` |
| DP Markdown | `a7392a63b9a216571481119b27c289db993ac89f254b3fbe9ca51212d2a0fbaa` |
| Layouts excluding timings | `2990551b8ceec32cb424b333eba8541e8b446c85de52654b929201d0ee9f0abc` |
| Runner | `4d7bf1bc4f5424baeb239526a9b72f1e311eed03a57fe1d0032b3a9145a63f09` |
| Record audit | `b175d44fd60475d30aeddb41a687b274f8db392bb402af263649de1848c568f2` |

The control took 23.85 seconds elapsed and 50.44 CPU seconds. The candidate took 126.00 seconds elapsed and 102.87 CPU seconds. The one-minute system load averages at launch were 3.20 and 14.22 on this nine-CPU host. Concurrent sweeps and compilation shared the machine. The records command runs separately. These timings cannot isolate a performance change. Repeat under controlled load with release binaries for a speed comparison.

## Records

After scoring, a separate Fast invocation of the candidate wrote the 200 layouts and receipts used in the audit. Each CLI invocation checked the expected layout digest. Both the first freeze and fiscal revision completed 200 of 200 projections, preserving 1,656 of 1,656 source cells. All aggregate counts below matched between these two revisions on both splits. The 41 documents with detected tables and 42 documents eligible for the benchmark table metric are distinct counts. Conservation includes any original parsing mistakes.

| Projection statistic | Development | Reserved | All |
| --- | ---: | ---: | ---: |
| Layouts verified | 100 | 100 | 200 |
| Documents with tables | 18 | 23 | 41 |
| Tables | 25 | 29 | 54 |
| Tables with review flags | 10 | 15 | 25 |
| Records | 151 | 217 | 368 |
| Cells retained | 680 | 976 | 1,656 |
| Word links | 1,438 | 2,941 | 4,379 |
| Header links | 132 | 131 | 263 |
| Header links outside printed spans | 0 | 0 | 0 |
| Row label links | 60 | 104 | 164 |
| Section links | 0 | 24 | 24 |
| Figures | 154 | 230 | 384 |
| Figure parts | 154 | 230 | 384 |
| Total checks | 1 | 0 | 1 |

These layouts exercise no inferred header links or multi-cell figures. The single total check is on the development half. Use the separate financial and challenge runs for those behaviors.

## Regression collections

The pinned `robustness.py` extracts 1,530 PDFs from six source trees. The file counts are pdfplumber 82, Camelot 140, PDF.js 1,134, pypdf 75, pdfminer.six 56 and OCRmyPDF 43. It removes exact duplicates within each tree. Each four-worker sweep uses a new CLI process per document with the default 60-second wall timeout. A timeout fails the sweep and the final shell check above even if an isolated replay succeeds.

| Four workers | Parsed | Pages | Refused | Timed out | Worker stops, signals or accounting failures | Elapsed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Control | 1,471 | 2,962 | 58 | 1 | 0 | 454 s |
| Candidate | 1,470 | 2,610 | 58 | 2 | 0 | 618 s |

Both runs failed the strict timeout gate. The refusal counts on each were 32 password-protected files, 23 damaged or invalid PDFs, two unknown PDFium errors and one incomplete annotation check. Both sweeps timed out on a 137-page pypdf fixture. The candidate also timed out on a PDF.js fixture. These single trials under differing load leave the cause of the additional timeout unresolved.

We isolated each timeout case for one-worker replay with a 240-second limit on logical CPU 8. On pypdf, the control completed in 57 seconds and the candidate in 60 seconds, each with 137 pages. On PDF.js, the control took 45 seconds and the candidate took 28 seconds, each with 352 pages. Counting each input once across the original attempt and its successful retry yields 1,472 parsed files, 3,099 pages and 58 refusals per engine. Keep the original timeouts in the primary count.

```bash
mkdir retry retry2
cp corpus/pypdf/4e06e1d09e4ea95a26227a5c13ddde11ab86f4d979a4ec3c70c416b2ac0c4271.pdf retry/
cp corpus/pdf.js/753441c619c529c8d0fc3e7e470f07c9547838fc7229bea8c1dcf854acee03b4.pdf retry2/
for group in retry retry2
do
  for run in before after
  do
    bin="$BASE"
    if [ "$run" = after ]; then bin="$CANDIDATE"; fi
    taskset -c 8 python3 -B "$REPO/tools/bench/sweep.py" --jobs 1 --timeout 240 \
      --librarian "$bin" --pdfium "$PDFIUM" --library "$PWD/lib-$group-$run" "$group"
  done
done
```

A separate exploratory one-worker sweep of the control completed the same 1,530 inputs in 1,492 seconds. It recorded 1,472 parsed documents, 3,099 pages, 58 refusals, zero timeouts and no worker or accounting failures. This corroborates the counts after isolated replays. The timing has no paired candidate.

## Cumulative source revision

Replaying `record_audit.py` against `8c83614` with the same completed layouts reproduced every count on both halves. The debug executable had SHA-256 `35d4e5522e7b76942558a503a2af3ba12d0b87869a185798312ed073288690aa`. This is the same executable used for the cumulative native and WebAssembly parity check described in [PORTABLE.md](PORTABLE.md).

The two-pair rerun used the original control and this cumulative executable with four workers. The order was control, final, final, control. Wall times were 22.63, 14.46, 13.51 and 12.74 seconds. Every run handled the same 200 files. Both builds reproduced the same Markdown and normalized layouts and all scores. No routing decisions changed. This round overlapped other checks. The apparent advantage changed direction between pairs. Keep the timings as local observations.

To reproduce, reuse the pinned evaluator setup above with `BASE` at `184bbfd` and `TIP` at `8c83614`. Use four available CPU IDs. The timed command measures the ordinary Fast path. It does not invoke `records`.

```sh
for n in 2 4
do
    mkdir "paired-lib-$n"
    taskset -c 0,1,3,8 env/bin/python -B "$B/dp_pair.py" \
        --repo "$REPO" --library "$PWD/paired-lib-$n" --before "$BASE" \
        --after "$TIP" --modes fast --pairs "$n" --jobs 4 --out "paired-$n"
done
```

A separate four-pair run followed the completion of the local build, lint, and parity checks. No other benchmark was scheduled in this workspace during these pairs. The host is shared. All eight runs reproduced identical Markdown, normalized layouts and routing, with unchanged scores.

| Pair | First | Control seconds | Final seconds |
| --- | --- | ---: | ---: |
| 1 | Control | 12.1422 | 12.2966 |
| 2 | Final | 11.9314 | 10.9143 |
| 3 | Control | 11.4563 | 12.3260 |
| 4 | Final | 11.3911 | 12.6379 |

Median elapsed time for 200 pages rose from 11.694 to 12.311 seconds, a 5.28% increase in this debug run. Median process CPU time rose from 25.38 to 26.32 seconds. Resampling the four pairs 10,000 times gave a descriptive 95% range from -8.52% to +10.95% for the median elapsed-time change. The direction remains uncertain. The report generator sits on a separate command path. A release-build test on target hardware is still needed before claiming speed parity or improvement.
