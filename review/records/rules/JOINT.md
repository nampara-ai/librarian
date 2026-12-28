# Isolated trial with Root's subsequent schedule changes

After freezing the release comparison, I found [Root's newer statement patch](https://github.com/nampara-ai/librarian/commit/af6d684957f602e7c5b785a61fdf02457e6f7a5b) on top of 2ea807b. It separates some consecutive statements, handles short rules crossing schedules, isolates grid margins and uses repeated headings to repair a missing tier. I trialed its five Rust files on top of the [guarded reader](https://github.com/nampara-ai/librarian/commit/d1bbdc9e8d392a05b7deed305ebca50c1103db3b) in a separate checkout. The original branch remains the source of that patch. This experiment excludes the Studio interface changes. It measures interactions on the available financial controls. The primary DP-Bench and ParseBench results apply to the guarded release.

## Reproduction

Use two private clean worktrees, identical Rust 1.96.0 toolchains and the same PDFium library. Start both at d1bbdc9e8d392a05b7deed305ebca50c1103db3b. In the second checkout apply the code delta alone. Fetch the Root commit first if the objects are absent.

```bash
git diff af6d684^ af6d684 -- crates | git apply --3way
git write-tree
```

The resulting tree is 2558eb8c253881bd25d395011297d84ba8655b80. Its crates tree is 0e25e6147546890a08eb89e1611922f8b2aa4c16. Build each checkout separately with the following settings. Preserve the two binaries as GUARDED and JOINT. The debug profile here measures correctness. Elapsed times for these binaries do not estimate production costs.

```bash
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
cargo build --locked --offline --workspace --bin librarian -j2
```

Use the final tools checkout, with the dependencies and frozen Federal Reserve sample in [the replay notes](REPLAY.md). The pilot uses the existing eight-encoding challenge, partial-rule grids and all three adjacent-table trials. The publisher comparison includes every one of the 35 schedules. These data now serve as regression checks. Keep the run directory outside the repository.

```bash
bash "$BENCH/record_review/pilot.sh" "$PRIVATE/joint" "$GUARDED" "$JOINT" "$PDFIUM" "$SAMPLE"
```

Compare the guarded arm with the original release aggregates to detect build drift. Check exact, incomplete, wrong and omitted ownership counts as well as the number of claims remaining after the geometry policy. For the publisher sample use the existing strict signed-key metric. Each study's own frozen scorer defines the unit of analysis. The scripts leave all source documents and record text in private scratch space.

## Results on the reused studies

The [paired results](results/joint.json) include executable fingerprints, corpus pins, counts and hashes of the underlying replay reports. The guarded debug build reproduced every release aggregate checked. Source IDs matched and the two binaries' complete table arrays agreed on [all 402 inputs](results/joint-equality.json). Compare them with the following command after completing the pilot.

```bash
python -B "$BENCH/record_review/equality.py" "$PRIVATE/joint"
```

| Replayed input | Pages | Guarded exact | Joint exact | Targets |
|---|---:|---:|---:|---:|
| Crossed ledgers | 160 | 5,676 | 5,676 | 7,208 |
| Segmented grids | 54 | 2,128 | 2,128 | 2,944 |
| Neighboring settlements | 39 | 1,252 | 1,252 | 1,908 |
| Expense schedules | 60 | 2,243 | 2,243 | 2,595 |
| Period controls | 54 | 1,104 | 1,104 | 2,196 |
| Federal Reserve schedules | 35 | 201 | 201 | 6,137 |

The simultaneous left and right schedules still exhibited the previously measured ownership failures. Root's native boundary condition looks for a second header between two numeric runs with a particular sequence of full and partial rules. Its model-specific boundary logic requires a model-produced table. These trials used native PDFs with models off. Code outside the five selected Rust files, broader model behavior, DP-Bench, ParseBench, speed and CI for the combination remain untested here.

## Direct boundary control

The result on the 402 inputs left a coverage question. A separate [development control](../../../tools/bench/record_consecutive/PROTOCOL.md) exercises the patch's own printed boundary conditions. The 16 one-page PDFs vary width, parent count and font. Eight contain consecutive statements. Eight contain one continuous statement with matched separators. This is a mechanism check. It carries no holdout weight.

[Results](results/consecutive.json) on the paired statements rose from zero to four of eight correct partitions, and from 204 to 276 of 408 exact signed links. Wrong owners dropped from 204 to 108. The changes comprise 72 new exact links and 24 now incomplete. All 204 prior exact links survived. Correctly linked negative values rose from 42 to 58 of 84. Both builds held the eight continuous tables together and matched all 408 control targets.

These effects are specific to consecutive statements. The earlier parallel schedules can still lose a shared parent title. The scope of the tested Rust delta is recorded in [the joint receipt](results/joint.json).
