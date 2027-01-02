# Meridian native selector

This standalone Rust library and executable implement the [contextual policy](../README.md). They take decoded word candidates, group them by original photo, and emit a decision for every ID. Calling the library again redoes the full selection. It caches language data only. The experiment leaves the default reader, Studio, Colab training and release settings unchanged.

## Build once

Use the repository Rust toolchain and CPython 3.12 for the measured configuration. The Python helpers use the standard library. The [resource links and credits](../README.md#replay) cover Princeton WordNet and Stanford GloVe. Keep both archives in their original formats. Keep their terms with any permitted copies. Keep the generated index and crop archives outside Git.

Run these commands from the repository root, with a new index path. The binary path below assumes Cargo's default output directory.

```sh
CTX="$PWD/tools/meridian/gpu122/contextual"
N="$CTX/native"
BIN="$N/target/release/meridian"
IDX="$HOME/meridian-language.mrl"
cargo build --release --locked --manifest-path "$N/Cargo.toml"
python "$N/compile_index.py" wordnet.zip glove-wiki-gigaword-50.gz "$IDX"
"$BIN" verify "$IDX"
python "$N/check.py" "$BIN" "$IDX"
```

The compiler checks both input SHA-256 digests. It normalizes 400,000 vectors in binary64 with the original centering and norm, records 82,302 WordNet entries, and stores the compiler's Unicode folding data and summation mode. Rebuild with the interpreter used for the reference comparison if that version changes. The compiler requires an output filesystem supporting hard links. The local build took 22.7 s and occupied 168,598,110 bytes. This is a one-time preprocessing cost.

Opening the index verifies the header and directory. Lookup uses a 16-bit bucket, compares the complete token bytes, and reads and checks the corresponding page on first use. Each of the 65,536 pages has a SHA-256 checksum. The cache grows with the vocabulary accessed. The verify command eagerly checks all pages. The Rust scorer has no Python runtime dependency.

## Use Colab results

Keep the original Meridian-122-Inputs.zip and either the FULL or DEVELOP results ZIP. The backup kit contains the input ZIP. Start with an unused output directory. The wrapper reads development predictions only and uses the notebook's chosen epoch. Use --epoch N to choose another recorded epoch explicitly. The optional --recrops PATH accepts the same additional view JSON as the Python replay.

```sh
python "$N/replay.py" Meridian-122-Inputs.zip "$BIN" "$IDX" native-out --colab Meridian-122-Results.zip
python "$CTX/colab_audit.py" Meridian-122-Inputs.zip Meridian-122-Results.zip native-out
```

The replay writes decisions.json, selected.json and run.json, including the reference policy, executable and index directory fingerprints. The separate scorer compares all 900 development words against each baseline and fails on any added edit or new blank. For the archived pilot, use --pilot pilot-evidence.json with --recrops photo-evidence.json and the existing pilot_audit.py scorer. The selector works without extra crops. Expanded views account for one of the 14 pilot matches.

## Native API

Keep a Language open and call meridian_selector::select(&batch, &language) with a Batch of decoded rows, evidence, and optional recrops. The output borrows strings from the batch. The command line reads a single UTF-8 JSON object from standard input. The rows array contains id, source, box (four signed 32-bit pixel coordinates), chosen (zero-based index or null) and views. Evidence maps each ID to beam (up to five readings), greedy and contrast. Optional recrops maps IDs to additional readings. Each reading is a pair of text and a score in [0,1]. Extra record fields are ignored. Empty batches, duplicate IDs, missing evidence, invalid indices and invalid confidence values fail.

```sh
"$BIN" select "$IDX" < batch.json > decisions.json
"$BIN" bench "$IDX" 49 < batch.json > timings.json
```

Each decision has original, prior, selected, rank (one-based or null) and ordered reasons. The benchmark reports nanoseconds for reading the JSON, opening the directory, the first pass and each warm pass. It checks all repeated decisions for equality. Valid repetition counts run from 1 to 100,000.

## Reproduce the comparison

```sh
python "$N/benchmark.py" Meridian-122-Inputs.zip Meridian-Selector-Evidence.zip wordnet.zip glove-wiki-gigaword-50.gz "$BIN" "$IDX" comparison.json
```

[Measurements](measurements.json) include all samples. On January 2, 2027 the comparison used Linux x86-64, a Xeon Platinum 8573C, Rust 1.96.0 release, and Python 3.12.16. Both processes used the same single logical CPU (taskset -c 4). Seven alternating blocks of seven warm calls timed complete selection from decoded records through materialized decisions. The timer excludes input parsing, disk setup, image recognition, extra views, result checks and serialization. For each block Rust performed a separate first pass. Python reused its loaded language tables. Results depend on the host, workload and cache state.

| Words | Python median | Rust median | Ratio | Rust p95 |
|---|---:|---:|---:|---:|
| 220 pilot | 29.651 ms | 0.115 ms | 257× | 1.266 ms |
| 900 combined | 95.983 ms | 0.912 ms | 105× | 2.302 ms |

The 900-word workload combines 220 pilot-adapter and 680 frozen-reader records with the original pilot recrops. It measures throughput on the existing local evidence. The direct Rust CLI took a median 59.6 ms over 11 new processes for that workload, including JSON pipes and startup. The separate 220-word ZIP replay, including Python orchestration in both paths, took a median 11.56 s in Python and 0.55 s with Rust across three new processes each. The operating system could cache files between runs. Shared host timing varied.

All five decision fields matched on 220 pilot, 680 control and 300 historical words, including reversed input order. A separate synthetic differential check covered 7,970 records across 4,680 groups. It included confidence boundaries, Unicode, ambiguous winners, duplicate paths and long tokens. These are equivalence checks. The pilot was used to develop the policy. Its 198/220 folded and 195/220 literal matches remain unchanged. No fresh transfer labels were opened by this comparison.
