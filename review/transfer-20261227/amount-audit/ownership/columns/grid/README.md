# When a space belongs to a minus

Kepler, 28 December 2026. This study covers native PDF cell review through `audit-digits --amounts --cells`. The command proposes a reading and records the physical glyphs supporting it. Import, table records, OCR and ledger export are unchanged.

## How the results were obtained

The starting point is fb4fb2d. At 5c0697d the reader could use a periodically interrupted divider, two other rows occupying neighboring numeric columns to identify an empty slot, comparable pairs of signed and plain rows, and recurring prefixes encoded after the number. Each decision uses original glyphs. A proposed decision cannot vote for the next one.

On the first independent test that revision moved zero of 403 numeric fields. It returned 230 exact, 16 missing a unit, 155 empty and two wrong signs. The public panel's 39 detached negative amounts included 15 exact, 22 empty and the two errors. Both failures were on f024. The printed rows showed -1,108,654,289 and -16,621,326. Descriptions clipped at the edge of the accounting column retained extra letters in the text layer. Sorting by horizontal position moved those letters between the sign and its digits. The extractor then accepted both unsigned magnitudes. See [the independent page review](public/post.md), [the additional controls](control/post.md) and [the preserved first result](results/summary.json) at 87bbeb2.

A development attempt accepted an explicit space after the mark as evidence of deliberate separation. It recovered 21 signs and assigned five standalone dashes to values across cell boundaries on k008 and k009. The guard against intervening text withheld both f024 errors. We rejected that variant. Its control and public rows are preserved under rejected. The intact controls are essential here.

At ea42dd8 the space must be part of a text object consisting of the mark followed by ASCII padding. A space synthesized from an empty gap cannot vote. A candidate needs a continuous source run, an isolated mark, another independent signed baseline, two plain baselines, aligned endpoints, plausible size and unobstructed geometry. The source character mapping may be wrong. The mark still needs the printed evidence of a minus. The object check has a budget of 64 probes per page. If a word preceding a sign in source order appears inside that sign and its number, the reader withholds the unsigned reading. It does not erase letters or restore either clipped amount.

The first test was now development material. In replay, 36 of 39 detached negatives were exact, three remained empty, and all five mistaken placeholder assignments stayed clear. This is a diagnostic result. Use the separate eight-issuer results for transfer.


## What transferred on the second lock

The [reserve plan](reserve/PLAN.md) covers eight new public reports. The two panels have distinct source hashes. None of the 21 new source hashes appeared in prior review text, code or data manifests checked in this working tree. The panels deliberately seek relevant layouts. The observations within a page share structure and frequently repeat amounts. The 21 publisher hashes also had no literal match in the review trees at 86d5a88, 30d611f, d1b19bb and bfe03ca. A digest check cannot rule out related templates or prior reports with different bytes. A pooled cell percentage cannot estimate performance on an arbitrary accounting PDF.

| Issuer | Numeric fields | fb4fb2d exact | ea42dd8 exact | Detached negatives exact | Detached negatives withheld |
| --- | ---: | ---: | ---: | ---: | ---: |
| Hospital de La Vega | 106 | 67 | 68 | 0 | 27 |
| Club Esmeralda | 47 | 42 | 42 | 0 | 0 |
| Auditores Internos | 32 | 19 | 27 | 0 | 0 |
| Museu Judaico | 67 | 10 | 28 | 16 | 20 |
| Goiás | 30 | 19 | 19 | 0 | 5 |
| Trinity College | 76 | 38 | 38 | 0 | 0 |
| Lions District 2-S2 | 76 | 64 | 64 | 0 | 0 |
| CATCH Global Foundation | 42 | 23 | 28 | 0 | 0 |
| Combined | 476 | 282 | 314 | 16 | 52 |

All 32 additional labeled numeric readings were exact. No previously exact label was lost. Six readings still omitted a dollar sign. The reader left 156 numeric fields unanswered. All 105 standalone dashes and three separate reference controls stayed silent. The intermediate reader recovered 14 unsigned values and no detached negatives. The last revision added two unsigned values and 16 negatives. The complete-row count rose from 26 to 31 of 62 across the three English statements. All five extra complete rows came from CATCH.

The five Latin American pages contain 59 widely separated negative monetary amounts and nine widely separated negative rates. Sixteen monetary amounts and zero rates were recovered. That is 16 of 36 at one issuer and zero of 32 at the other two issuers with this layout problem. The 16 hits span 14 distinct printed values and ten rows. At the museum, the cost total printed `-1.310.322` and `-195.352` side by side. The reader returned both and withheld the identical pair on the net balance row. The [independent review](reserve/public/post.md) also found 20 unlabelled wide negatives, all missed. These are outside the locked count.

The [post-score object inventory](reserve/padding.json) checks the isolated original text objects. Every detached mark is two PDFium character positions ahead of its first digit. All 36 museum examples share the isolated padded object. The other 32 have a different object structure. This is evidence for a specific PDF representation. A separate layout sample with the same representation would help test how much the other gates transfer.

The [English check](reserve/control/post.md) found possible misuse outside the labeled financial rows. Across other pages the original reader treated numbered lists, tax references and account identifiers as signed readings. Correctly copied text can still be the wrong type of data for a ledger. Keep sign review opt-in. A future test should mark complete amount columns alongside identifiers and list markers and withhold entire unrelated roles before export.


## Whole reports

Across 136 pages from the first intact reports and 75 pages from the reserve controls, the CLI skipped nine rotated pages and proposed zero text edits in either build. The final version added 44 unchanged unsigned readings and lost none. I checked the additions against rendered rows. Seven were on two first-panel reports and 37 on CATCH, including the five labeled gains. All matched the printed figures. Every previously signed reading kept its page, printed text, members and sign indices. That also preserves at least 21 nonmonetary signed readings in the three reserve controls. See the [initial panel comparison](replay/ungraded.json) and [reserve comparison](reserve/ungraded.json).

## Prior work and stress tests

The 25 older sources supplied 536 numeric fields. Under the preceding study's pooling rule the [development runs](development.json) rose from 273 exact to 332 at 5c0697d and 354 at ea42dd8. The 87 wide marks on the altered pages went from 33 to 49 to 58. All 273 prior exact fields survived. The five panels under development and development-final contain direct calls to the same native audit function. The separately archived recheck uses its own older baselines, including two historical losses. Keep those 77 positions, the 108-position ink probe, and the earlier authored panels out of the fresh totals.

The [designed test](generated/README.md) has 108 unique numeric placements and 36 controls in four layouts. Each uses five equivalent encodings. Forty numeric positions were exact on all five, 62 were consistently withheld, two trailing signs disappeared and four values were truncated. All 36 controls stayed empty. The outcomes remained stable across the five encodings. The six unsafe positions remain open in both revisions. See [paired outcomes](pairs.json).

## Reproduction

The source PDFs are retrievable from the panel recipes and remain outside Git. Respect the render and download checks in each panel. The public recipes create an isolated page and a copy with broken Unicode mappings. Each pair has identical page renders in the two checked engines. On the reserve, the isolated u228 page differs from the source document render by up to two channel levels out of 255 in one comparison, recorded in the [source notes](reserve/public/README.md). Both source and treatment digests are pinned. The control recipes keep original full reports and isolated original pages.

1. Use the instructions in [public](public/README.md), [control](control/README.md) and [generated](generated/README.md) to build the first work directory with those three subdirectories. Prepare the reserve in a separate work directory using [reserve/public](reserve/public/README.md) and [reserve/control](reserve/control/README.md). Verify each panel's SHA256SUMS from its own directory. The two Rust checksum manifests are relative to the repository root at each freeze.
2. Use the same PDFium library, a temporary LIB and the three CLI builds from fb4fb2d, 5c0697d and ea42dd8. From the parent directory use `bash run.sh grid BEFORE AFTER WORK OUT` and `bash run.sh grid/reserve BEFORE AFTER WORK OUT` with new output paths. Keep the same baseline for both comparisons. The archived intermediate reserve covers the isolated pages. Full volume is reported for the final comparison. Compare each command's scores to the corresponding rows under results, replay, reserve/intermediate or reserve/results. The rejected experiment used the same direct audit path with the padding check accepting any following explicit space.
3. Extract tools/bench/table_pairs.py from Brunel at d1b19bbac88ba786914702db67f2fd2caa0d8e85. From the parent directory use `python3 -B brunel.py SCRIPT PANEL PDFS BEFORE_JSON AFTER_JSON` once per treatment and panel. The wrapper verifies the digest and uses marks and compare_marks on fixed addresses. A newly returned correct reading increases comparable coverage. A repaired sign requires comparable readings on both sides. The zero sign-repair count on the reserve is consistent with recovering 16 previously empty fields.
4. Run `python3 -B transfer.py`, `python3 -B development.py` and `python3 -B pairs.py` here to reproduce the like-named JSON files. Use `python3 -B pairs.py replay` for replay/pairs.json. The script `python3 -B padding.py ORIGINAL_DIR reserve/results/altered.json` describes the underlying source object on every wide mark. The fixed u002 rate positions in the summary are an annotation supplied before testing. The Rust reader receives the individual PDF alone.
5. Use `python3 -B ungraded.py BEFORE_FULL_JSON AFTER_FULL_JSON` to list changes on intact report pages. Each pair of counts reports total readings and readings carrying signs. Each change lists page number, source glyph indices, printed proposal and sign indices. The full-report pages include the isolated evaluation pages. They receive no extra weight in the numeric score.

## Integration checks

The measured work ends at 7e14067. The full branch merged in simulation with main at 86d5a88, Brunel at d1b19bb and the Finance branch at bfe03ca. Once Root's PR 133 reached main, the complete branch had one merge conflict in crates/librarian-native/src/parse.rs. The follow-up merge of 685858d into Kepler kept Root's tabular catalog, page cache and digit evidence next to the existing named-digit map. The existing consumed_until counter handles stacked fractions and supplementary glyphs. The earlier fraction counter had no other users. The three identical usage entries now live in the [command guide](../../../../../../docs/PRINTED_NUMBERS.md).

The audit sources and the four outer parser helpers used in the direct harness were unchanged. After integration, the core, app, native, CLI and native test targets passed Rust metadata compilation. All 28 isolated witness tests passed again. The full native test execution and measured PDF runs below took place before that merge.

The CLI and native harness used Rust 1.96 on Linux with cached dependencies. A parallel build was killed. Rebuilding with a single CPU and 32 code generation units succeeded. All 52 single-page reports matched across the CLI and direct native call. See [parity.json](parity.json) for the SHA-256 values of sorted, compact Python JSON, with alt denoting the first panel. A repository-wide Cargo run and macOS product tests were outside this check.

The native crate test executable passed all 90 tests. The overlapping isolated witness suite passed all 28 tests. The isolated Clippy driver produced no diagnostics, and Rust formatting passed. The archived outcome summaries, paired checks, source object inventory and panel checksums reproduced.
