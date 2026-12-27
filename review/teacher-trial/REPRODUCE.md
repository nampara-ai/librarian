# Reproducing the teacher trial

Use a fresh private scratch directory on Linux x86-64. Keep all PDFs, text responses, raw JSON and model files outside the repository. The generator requires Python 3.12, ReportLab 4.4.10 and PyMuPDF 1.26.6. Fitting uses scikit-learn 1.8.0. The trained audit consumes JSON using the Python standard library. Separate environments for DP-Bench and ParseBench avoid dependency conflicts.

## Verifying the recorded scripts

The measurements predate the Python lint cleanup. The original scripts are preserved at [5e01991](https://github.com/nampara-ai/librarian/tree/5e01991435a0a44d0c903a0efd57cceac7e8bd2b/tools/bench). Run the verification script from a checkout with that commit available locally. For checkouts without history, set `LIBRARIAN_MEASUREMENT_TREE` to the root of a separate local export of that commit. The verifier checks the maintained tools against a separate manifest and computes historical source digests from the original bytes. All recorded scores and script hashes remain intact. Use the frozen checkout to repeat the exact measurements. The maintained ICDAR preparer also requires `defusedxml`.

## Build and engines

Use separate checkouts and separate target directories to prevent Cargo from reusing one build's workspace artifacts in the other. The CPU trial used Rust 1.101.0 for both release binaries and the project pin for lint. Set REPO to the checkout, BASE_CLI and NEW_CLI to the binaries, LIBRARY to a dedicated Librarian workspace and PDFIUM to its verified libpdfium.so or the one staged below.

```sh
cargo build --release --locked
cargo build --locked -p librarian-native --example table_teacher
cargo test --locked -p librarian-native --lib structure::
cargo fmt --all -- --check
cargo clippy --workspace --locked --all-targets -- -D warnings
```

Install engine assets using the candidate. The offline teacher replay needs only the model, projector, PDFium and the one-shot binary. The production careful service needs llama-server and a functioning private Unix socket. Use a host with that capability for end-to-end checks.

```sh
"$NEW_CLI" --library "$LIBRARY" engines install --structure --careful
```

## External benchmarks

From a clean scratch directory run the DP commands below. The comparison tool verifies the benchmark and evaluation sources and includes only aggregate results. CPUS, JOBS, MODEL_JOBS and PAIRS control process affinity and worker counts. Keep any vendor prediction archive private. Use the [ParseBench instructions](PARSEBENCH.md) in a separate scratch directory. In the ParseBench environment also run the published-output scorer below. It checks result hashes and compares PDF bytes across the two dataset revisions before rescore.

```sh
B="$REPO/tools/bench"
bash "$B/comparison/prepare_dp.sh"
export REPO LIBRARY
CPUS=0-3 JOBS=4 MODEL_JOBS=2 bash "$B/comparison/run_dp.sh" "$BASE_CLI" "$NEW_CLI" paired
# In the ParseBench directory with the pinned virtual environment
.venv/bin/python "$B/comparison/score_published.py" --repo "$REPO" --data data --cache vendor > agentic.json
```

Rescore uses the Markdown field of the normalized public results at [the pinned revision](https://huggingface.co/datasets/llamaindex/ParseBench-results/tree/201e7101eea84c7f04e5d71076c1e7b989a7a589/results/nutrient_dws_agentic) from [upstream submission 250](https://github.com/run-llama/ParseBench/pull/250). The local evaluator, Markdown-to-HTML table adapter, normalization setting and applicability filters match the Librarian run. There is no provider invocation, cost or speed comparison.

## Teacher training and outside controls

Use the example executable from ee1b821 for the initial student and 579c8f4 for the final placement replay. Set MTMD to the llama.cpp b13726 llama-mtmd-cli binary and TEACHER to the compiled table_teacher path. The scripts run in scratch space. The upstream directory named train contains ICDAR practice cases. Both of its splits are evaluation here.

```sh
python3 "$B/comparison/prepare_icdar.py" --out icdar --cache archives
python3 "$B/comparison/screen_icdar.py" --input icdar --dp "$DP_PDFS" --pb "$PARSEBENCH_DATA" --out overlap.json
python3 "$B/locked_exhibits.py" exhibits
(cd exhibits && sha256sum -c "$REPO/review/teacher-trial/locked_exhibits.sha256")
CPUS=4-7 bash "$B/run_teacher_ledgers.sh" ledgers "$MTMD" "$LIBRARY/engines/vision"
bash "$B/teacher_trial.sh" "$TEACHER" "$PDFIUM" ledgers exhibits icdar private-results
```

Training replays a whole single-table PDF as a known crop. Production first has to locate eligible strips. A source-matched word cannot prove the correct figure was printed in the correct place. A successful accounting check cannot certify column or row associations. The placement controls replay valid and deliberately altered proposals. A declined replay leaves the prior extraction available. An accepted replay must reproduce the entire reference grid. Synthetic equality uses normalized whitespace and Unicode compatibility forms.

## Audit and robustness

For a regular local parse, use `--words` and keep its layout JSON private. The optional audit emits the source fingerprint, page and pairs of zero-based word IDs that merit inspection. It never overwrites a cell. An empty list gives no assurance about a page's other contents.

```sh
python3 "$B/table_student.py" audit "$LAYOUT" --model "$REPO/review/teacher-trial/student.json"
python3 "$B/comparison/robustness.py" collections
python3 "$B/sweep.py" --jobs 2 --librarian "$NEW_CLI" --pdfium "$PDFIUM" collections
```

## Additional measurement commands

Run the following commands with the paths from above. The standard OCR wrapper selects `--ocr=standard --structure=all` and preserves the DP input, reference and asset checks. Read the flags in each receipt. The `all` key denotes the structure setting, with OCR specified in the flags.

```sh
# In the DP scratch directory
taskset -c 0-3 env/bin/python "$B/comparison/dp_pair.py" --library "$LIBRARY" --repo "$REPO" --before "$NEW_CLI" --after "$FINAL_CLI" --modes fast selective --jobs 4 --out final-check
taskset -c 0-3 env/bin/python "$B/comparison/dp_standard.py" --library "$LIBRARY" --repo "$REPO" --after "$FINAL_CLI" --modes all --jobs 1 --out standard

# In the teacher scratch directory
python3 "$B/placement_controls.py" "$TEACHER" "$PDFIUM" exhibits > blind-controls.json
taskset -c 3,4 python3 "$B/exhibit_quality.py" --binary "$NEW_CLI" --library "$LIBRARY" --pdfium "$PDFIUM" --exhibits exhibits --out quality > exhibit-quality.json
```

The blind proposal replay injects generated tables and perturbations into the same placement function. A refusal leaves the previous extraction in place. The label `wrong_year` means the first two column headings after the leftmost column were exchanged. The blind exhibits include non-year headings and nonnumeric columns. Replays measure the guard's behavior given a proposal. The separate exhibit test runs real parsing. A table counts as exact only if there is one detected table and its full normalized matrix matches. Each reference cell containing a numeric character must match at its exact row and column. Missing and ambiguous tables are penalized. A nonempty mismatch includes shifts and typography differences as well as incorrect figures.

## Fresh cases, paired extraction and final checks

Keep the generated data in scratch space. The first guard replication used 85d168c. Repeat the experimental checks on 579c8f4. The current example reports agreement with the original layout, so it cannot reproduce the experimental replacement behavior or the initial student fit. For the original training run, keep the scripts from this checkout and use a separate checkout of ee1b821 to build the Rust example. With the example built at each revision, store the commands' stdout separately. The frozen proposal set and generator hashes come from replication.sha256 and merged-manifest.json. The first corpus has 72 originals. The second has 24 unrelated pages with 52 merged headings. Both have independent source matrices. Cases with unchanged row-swap perturbations are excluded from that perturbation. Original and image-only variants share underlying content.

```sh
python3 "$B/replication.py" replica
(cd replica && sha256sum -c "$REPO/review/teacher-trial/replication.sha256")
python3 "$B/placement_controls.py" "$TEACHER" "$PDFIUM" replica
python3 "$B/merged_controls.py" groups
cmp groups/manifest.json "$REPO/review/teacher-trial/merged-manifest.json"
python3 "$B/check_merged.py" "$TEACHER" "$PDFIUM" groups/cases
taskset -c 5-7 python3 "$B/exhibit_quality.py" --binary "$NEW_CLI" --library "$LIBRARY" --pdfium "$PDFIUM" --exhibits replica --out confirmation --count 72
python3 "$B/compare_exhibits.py" quality exhibits
python3 "$B/compare_exhibits.py" confirmation replica --count 72
(cd "$B" && python3 -m unittest test_compare_layouts)
taskset -c 8 python3 "$B/teacher_replication.py" --reader "$MTMD" --model "$LIBRARY/engines/vision" --teacher "$TEACHER" --pdfium "$PDFIUM" --data replica --scratch model-check
```

On the 579c8f4 benchmark build, repeat dp_pair.py with the integration as before and that executable as after. Repeat the Fast and Selective ParseBench commands in new output directories with the combined runs as references. The local helper accepts the receipt named receipt.json and its matching per-task aggregate files from each run. To prepare a review copy, prefix each JSON filename with its output directory name and a hyphen. Keep raw documents and Markdown outside version control.

The original results stay attached to their measured binaries. The final receipt check compares aggregate hashes, counts and numbers. To verify a fresh run independently, compare its predictions with its pinned evaluation corpus using the same evaluator, then review any changes by split. Do not train on any of the test documents or on upstream predictions.


## Advisory change after the benchmark freeze

Generate the six model transcripts using the command above. Add `--followup` with a new scratch directory to produce the next four, two threads per process. The follow-up run used two concurrent processes on separate CPU pairs, cases 006 with 007 and 008 with 009. Use `--replay` on the same scratch directory with each executable to check the previous and current decision on identical model replies. Compare reply hashes first. The report records one-shot timings including provisional Rust replays. Use the dedicated final replays for agreement counts.

The legacy JSON keys `accepted` and `incorrect_adoptions` in advisory reports count agreements and agreements with an incorrect baseline respectively. In this mode all output tables come from the initial reconstruction, including when both readers are wrong. The model experiments used generated, single-table native pages with a known crop. They do not test production localization or scanned-page recognition.
