# Nine archived patches: what survives

Answer to LBR-28-03, 28 December 2026. Report only. No patch was applied to a working branch, no branch was changed and no held-out document was opened for it.

| Frozen point | Commit |
| --- | --- |
| Archive | `84e4e6d01f2993b8a3fa7c35727041d774cb983c`, directory `review/frontier/wip/`, 28 December 04:52 UTC |
| Tip named in the request | `bb2309af9e7f38fe60d42d9d536e67082444eab9` |
| Tip inspected here | `24db19cb7dd51c4327fe2b59bf2f9b5b54212770`, pushed at 14:41 UTC during this work. It lands layout, text and schema work |
| Upstream main inspected | `589c1f26c9080eb06d1b0e1fe51e4321b53cdf42` |

Main moved to `67d0ce1de9066f402c63283a3cfe70d9a93d50f6` before this was pushed. Its three new commits change 11 files. The chart crate, the reader, the judge, the forms, `pointing/`, `slants.bin` and `near16.bin` are absent there too, so no verdict changes. The file counts below refer to 589c1f2.

The archive directory is the same tree (`effc102c…`) in all three commits of this branch. The base list of the request agrees with the archived README. All nine patches apply to their bases without a failure. No base is missing.

## The three decisions

1. **Apply none of the nine.** `main.patch` and `onebox.patch` are exact copies of commits that are already in the history of this branch. `schema.patch` and most of `layout.patch` have landed in later form. `text.patch` is documentation for code that is not in it. What is still missing on the tip (forms, chart guard, table reader, judge) exists in newer versions than the archive.
2. **Keep the table reader's weights on hold.** `reader/net.bin` is a trained network with a recorded recipe, but 45 % of its training draws are PDF files of the open web, whose documents remain under the copyright of their authors. No grant to distribute weights made from them is on record. The bytes are also superseded, and used without a limit they found three to four times as many false tables as the rules. **They are already public.** This repository is public, and the archive commit `84e4e6d` has carried the whole file inside `tables.patch` and `judge.patch` since 28 December, 04:52 UTC. Leaving the patches unapplied does not take it back. Root decides whether such weights may ship, and whether the copy in the history may stay. The cheapest observation that would settle whether the web pages are needed at all is described under question A.
3. **Take the forms next.** It is the most valuable work in the archive that no one can use yet. It holds no weights, so no licence question stands in its way, and its gain held on the half of the outside forms that nobody had looked at. Take its descendant, not the patch.

## Inventory

"Tip" is 24db19c and "main" is upstream main at 589c1f2. "Same" counts files whose content is identical there. Commits marked *local* are on work branches of this session that were not pushed; Root cannot fetch them yet.

| Patch, base, SHA-256 | Purpose and hypothesis | On the tip | On upstream main | Surviving commit or replacement | Residual work | Evidence | Depends on | Next action for Root |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **01 charts** `b1f8226b02beb6045ee569cc502688cc4ba7f9ab` `e824801b6dc9faaaf7a08df7b23d7762410f2bb67d0f0f0fc1a683da5b0a195c` | Read the numbers of a chart from the geometry of the drawing. Beyond the published part: a guard for tables, text painted twice, raised exponents, a chart generator | **Partly incorporated.** 43 of 77 files same. Everything up to `59c96b9` is in the history. Of 971 lines added after it, 82 are there | Absent. Only 11 comparison files are the same. Main has its own `studio/column_charts.rs` | The rest is commit `82b9178` (*local*, all 971 lines), carried on to `17d9020` (*local*, 953 lines) | `parse/halo.rs`, `chart_synth.py`, `chart_tables.rs`, the guard in `layout/charts.rs` | E1 | No weights | Wait for the landing of the later line, then drop the archive copy |
| **02 tables** `b1f8226b02beb6045ee569cc502688cc4ba7f9ab` `e4de086ef6be22e8550ed4c82de1c10194b62ded123cae53d749cfd194e1404b` | A network of 600,711 weights over words, not pixels, reads tables that the rules miss | **Unique.** 39 of 112 files same, all from shared history. The reader itself is absent | Absent | The patch is commit `8b5c128` (*local*) exactly. Later `816c2a3`, `78ddf4f`, `9cc8d74` (*local*) | `layout/reader*`, `net.bin`, `tools/train/tables/` | E2, question A | `net.bin` | Hold for the licence. Never adopt this state: it adds tables to prose |
| **03 layout** `3f0d4b685799287c448acd1887ca8f12b9e0be8f` `ce67061b1f9759916fbacdd337409e19b64b386dd9b9f8e0b34bd3a874308363` | PP-DocLayoutV4 as the page model, fused with exact words. Second idea: a small network that sees no pixels | **Incorporated, except the small network.** First idea: `304a493`, on the tip. Second: absent, most of the 1,587 added lines that are not on the tip | Absent | `structure/sheet.rs`, `layout/panes.rs` and the installer entry on the tip | `layout/sketch*`, `tools/train/regions/`, `examples/page_runs.rs` | E3 | External layout model, see register | Nothing for the first. Leave the second as an experiment |
| **04 text** `0cc98ef0bf6ae9ddafc1c9c12b1d13ee0d30dcaf` `a09d62cdff9cf30448f0d6a0aecc7ef1f17d6ccfdd46e8779cbbb63d3e2c8b9d` | Read a font without names from the shapes of its letters | **Unresolved.** Two documentation files. They describe `cipher/shapes.bin` and `cipher/letters.bin`, which are in no patch and no commit | Absent | None. The names-only part (`40055ab`) landed separately | The program part exists only as uncompiled Rust and a Python prototype outside the repository | E4 | Two files that Root does not have | Do not apply. It would document a feature that does not exist |
| **05 forms** `3f0d4b685799287c448acd1887ca8f12b9e0be8f` `c6cc6808a36bcfed5c6149d25f5a2f22578ec3d81b29d2d228b4f3d787b0c32c` | Read printed forms into captions, answers and boxes from words, lines and widgets, without a model | **Unique.** `layout/forms/` is absent. Of 7,620 added lines 93 are there | Absent | `74a6693` (*local*, 7,521 lines), then `ef1ab29` (*local*, 7,431 lines) | All of `layout/forms/`, `parse/squares.rs`, `parse/trace.rs` | E5 | No weights | First candidate for adoption, from the descendant |
| **06 schema** `c7ae722ffe7605c693b1195021d7ea7319498605` `fd8aa88448a324dda31380040bb3b1ff4b64e712fc7d27ecaa0d4e436dae91e6` | Fill any schema by pointing at words of the document, so that no value is invented | **Incorporated and improved.** 53 of 82 files same, 13,666 of 13,944 lines present | `pointing/` absent. The `records` modules are there in main's own, later form | `d820f68`, merged with `826f3cb` and `0869ed0`, improved in `126b84b`. Command `librarian extract` | None. The 278 lines are older wording and older versions of functions | E6 | `near16.bin` | Drop the archive copy. Review the command on the branch |
| **07 judge** `b1f8226b02beb6045ee569cc502688cc4ba7f9ab` `fb129b51216710ed30ab2bfbbb4e9d836efe5dbdfb5033bb7b53dd597450d477` | Where readers differ about a table, trees choose the better reading from 84 measurements | **Unique, with a placeholder for the trees.** `layout/umpire.rs` is absent | Absent | The patch is commit `3662624` (*local*) exactly: `ed38901` of the table line and the judge. Later `ded6a3f`, `d226534` (*local*) | `layout/umpire.rs`, `examples/table_judge/`, `tools/train/judge/` | E7, question B | `readings.bin`, `net.bin` | Hold. Do not measure this state, it cannot judge |
| **08 onebox** `b1f8226b02beb6045ee569cc502688cc4ba7f9ab` `4b16bda29e59c6aa5a6be61c7d7294204956be3b53c00e78db9eb3d0e791b164` | One command reads scans, tags and charts without options | **Identical to `c7bc87b`, which is in the history.** 41 of 74 files unchanged since, 33 developed further | Absent | `1d86339` (scans by default, author's tags), `84bad65`, `59c96b9`, `c7bc87b` | None | E8 | None of its own | Drop. Nothing is unique |
| **09 main** `72be0d71c3289f133c5edc73d75e842abd3cb2b2` `ecaa5c84a780f7c290d08381946f00e78fd05e8b6c4384c2529955ea4bf4dfdd` | The archived file of a checkout, not upstream main. Joins the long-running branch with main at 72be0d7 | **Identical to `4dd15bd`, which is in the history.** 41 of 72 files unchanged since, 31 developed further | None of its 15 commits is there | `262fd66`, `f1c5119`, `734c54c`, `69833fa` and others, also on `claude/determined-tesla-dpbywq` | None | E9 | `slants.bin`, `strokes.bin` | Drop. Settle the origin of the two tree files before they reach main |

### Shared history, counted once

`main.patch` lies inside `charts`, `tables`, `judge` and `onebox`: they start later, and its 15 commits come with them. All of `onebox` lies inside `tables`, and all of `tables` up to `ed38901` lies inside `judge`. The judge's own part is `umpire.rs`, `readings.bin`, the examples `table_judge` and `table_choice`, and `tools/train/judge/`. The two commits `13834ef` (*local*) and `c7bc87b` (published) have the same files and different parents.

### How each patch was recovered

```
git show 84e4e6d01f2993b8a3fa7c35727041d774cb983c:review/frontier/wip/NAME.patch > NAME.patch
sha256sum NAME.patch
GIT_INDEX_FILE=NAME.index git read-tree BASE
GIT_INDEX_FILE=NAME.index git apply --cached --binary NAME.patch
GIT_INDEX_FILE=NAME.index git write-tree
```

New objects went into a separate object folder. `schema.patch` gives warnings about blanks at line ends. The trees, which anyone can compare:

| Patch | Bytes | Files | Tree |
| --- | --- | --- | --- |
| charts | 802,912 | 77 | `c2cbbcad3ddda7bf515137483eb0f8a6560db616` |
| tables | 2,502,871 | 112 | `f7d2fd50cfce74caa0f03adb051bb788e1b3c4ef` |
| layout | 193,745 | 33 | `6c2847010f777c4e18354d2a28cf77ec476c0d80` |
| text | 13,142 | 2 | `d2508c0c1c8876fa0e03dc672ec70456f6d88976` |
| forms | 384,857 | 25 | `8c42d0c51732ee932a25eb3e8b90f6ea2c87740f` |
| schema | 1,633,281 | 82 | `d3924d4888464bcf8c87d975ba1fc7a4bc9d1415` |
| judge | 2,646,131 | 123 | `fa19e7116251148525460d0cc7374f0e28b06fab` |
| onebox | 744,334 | 74 | `71983cd0bc596b9bc79833498d393933a1aa5984` |
| main | 619,993 | 72 | `93b54b05bf173b6d22202ab92d1ba5f76560582f` |

Files were compared by content. Lines were compared as text of more than 12 characters, without regard to place, which shows what is present and does not prove that it does the same.

## Question A: the network in `tables.patch` and `judge.patch`

**Yes, it is the same network.** Both patches carry `crates/librarian-core/src/layout/reader/net.bin` with 1,201,446 bytes and SHA-256 `5ade746dd675137f768516f1e23ca42418086b1c81530a4b3f07ff97287df412`, the same Git blob. It was embedded once, in `5e43530` (*local*), and came into the judge by a merge.

* **Producer.** `export.py` from the checkpoint `q6-1000.pt` (SHA-256 `324ea53a4b7e2048c5854c9277423bc9292d755bc0be584b6516e5e60a82b879`), run q6 at step 1,000. The checkpoint names its own arguments: 5 layers, width 96, 6 heads, seed 6, rate 0.0015. The chain is q3 (from random weights, stopped at 1,500), q4 (2,500), q5 (stopped at 250), q6.
* **Draws of q6.** Annual reports 15 %, two sets of generated pages 15 % and 25 %, tagged web pages 45 %.
* **Exclusion list, bound to the run.** `tools/train/tables/excluded.json`, SHA-256 `22b0dd62acd81de3d57203d61cf7b1a6e1380dd7209664f62e7d48fb627d46e4`. The same value stands in the checkpoint as its stamp. 428 companies were compared with 6,533 benchmark PDFs, 113 were left out. Web files that share a page or a table with a benchmark PDF were left out too, 46 at that time.

**Experiments with exactly these bytes.** Shares of tables that are entirely right.

| Check | Rules | Rules and these bytes | Program |
| --- | --- | --- | --- |
| Web files kept from training, 194 weighted tables | 61.4 | 63.9 | `ed38901` |
| Annual reports, 228 tables | 61.0 | 70.6 | around `8b5c128`, corrected scorer |
| Development tables that were right before, 364 | 335 | 304, and 305 after the change that became `8b5c128` | `ed38901`, `8b5c128` |
| Tables found per 1,000 pages without one, 345 and 325 pages | 78 and 65 | 226 and 252 | `78ddf4f` |
| The same, when the reader may only change tables that the rules found | 78 and 65 | 78 and 65 | before `9cc8d74` |

* **The archived state was scored only in part**, by the three quick checks above and not through the whole program or a benchmark. `8b5c128` differs from `ed38901` in five files, three of them code. Its next descendant `816c2a3` failed 3 of 86 core tests, all repaired in `78ddf4f`.
* **A gain that was the scorer's.** The report table once read 23.7 for the rules and 57.0 for the reader. The labels let a section title span the table, the rules put it in the first column, and the reader had learned the convention of its labels. With both conventions counted as right the figures are those above.
* **What the judge added.** The choice between readings, its 84 measurements and its training. The first judges were fitted on readings of q3 and q4 only. Readings of q6, these bytes among them, were added as training pieces on 28 December and changed nothing that can be measured (0.8806 against 0.8797). Later, trained trees (`8c8ddbc0…`, question B) ran once with exactly these bytes: 90 false tables per 1,000 web pages and 118 on DocLayNet pages (rules 78 and 132), 69.7 % of the report tables (rules 62.7), 64.9 % of the web tables (rules 64.9), but 76.6 % of the kept tables (rules 91.9). It was not adopted. This check weighs files differently from the table above; the two cannot be compared.
* **Replacement.** q7 at step 1,250, SHA-256 `f7d7383080bd9215857290e931cf010e1dfae39ff0d64ab8c0b67da23131fb84`, starting from q6, with titles labelled as the page shows them. Restricted to the tables that the rules found it gives 75.4 on the reports, 315 of 364 kept tables, and 75 false tables per 1,000 pages on the 345 web pages against 78 for the rules. It is not landed.
* **Dropped.** Later steps of q7 (298 of 364 kept) and q8b, which was taught pages without tables and may add tables (90 false tables per 1,000 against 78).

**The cheapest observation.** The checkpoint q4 at step 2,500 (exported, SHA-256 `ccd8a1f3237ad27041b7b1ea8d1859d0e79c86d92c68578a88a2ed46cf585603`) has the same shape and never saw a web page. Alone it read 30.7 % of the web tables against 42.9 % for the rules of that evening. No record shows it under the present limit. Trying it takes one build and the three quick checks, no training. If it holds, the web pages and their licence question can go.

## Question B: `trees/readings.bin` in `judge.patch`

**It is an intentional placeholder.** The bytes are `54 00 00 00`, SHA-256 `3fbf037cb6bcb6178ea17e51a1766736cbcb464e4bc6991e76c0961d313c9446`. `Forest::read` in `layout/judge.rs` takes two 16-bit numbers: 84 measurements, 0 trees. The judge's record of 28 December 02:06 says why: "I'll commit the merged state with an empty set of trees of the right width, so that nothing in the tree can panic." The number of measurements had just changed from 95 to 84, and the trained file no longer fitted.

**What it does.** `judge::reading` adds up the leaves of no trees. `umpire::choose` takes the highest score and lets the earlier reading keep a tie. A scratch test on the archived tree gave it a small statement in two readings that differ in 13 of the 84 measurements.

| Order | Raw scores | Certainty | Winner |
| --- | --- | --- | --- |
| A right, B with two columns joined | -0.0, -0.0 | 0.5 | place 0, reading A |
| B, A | -0.0, -0.0 | 0.5 | place 0, reading B |
| No table, A | -0.0, -0.0 | 0.5 | place 0, no table |
| A, no table | -0.0, -0.0 | 0.5 | place 0, reading A |

* The earlier candidate wins every time, whatever it holds. In the parser the first candidate is the page as laid out without the network, so the network of question A never changes a table there.
* The certainty 0.5 is below the limit of 0.8. Every place in dispute would therefore send its page to review.
* The archived tree fails its own test: `the_right_reading_wins_whoever_brings_it` stops at "two columns in one". The other test of the module passes.
* The same probe on `ded6a3f` (*local*), whose trees are trained, does not depend on the order. Reading A wins in both places, with -0.167 against -1.525 and a certainty of 0.795. Against no table, the same trees prefer no table in both places, 0.393 against -0.543. That commit still fails the same test, at its case "the last column left out". So the trained judge is a real judge and not yet a finished one.

**Trained files were measured, and they are others.**

| SHA-256 | Shape | Commit | What was measured |
| --- | --- | --- | --- |
| `83e1bc0897e80cecbe9ef1e0cef0f84f060215ad8d3592d01f3a6e9c40489b5c` | 80 measurements, 150 trees | `ab9dc9e` | A first version. The report of that evening gives 0.8657 for a judge of 200 trees against 0.8671 for the page models alone, development half. Whether these exact bytes were scored is not recorded |
| `f7d02d7bb91fc62bba9cddd34d4e19eb3cbe57a08b8c622ce587e381e4a86875` | 95, 300 | `760ff4a` | Web files, 342 places: rules 0.793, judge 0.853, perfect choice 0.867. Development tables, replayed: 0.864 against 0.827 for the rules. It was chosen on the same web files, so 0.853 is slightly too high |
| `3facbdff0fa89f7db798f3de8834373f46ce43368fe6778d276d97b1a3e18191` | 90, 300 | `b1a556f` | Interim fit: rules 0.833, network 0.865, judge 0.880, perfect 0.899 on another tenth of the web files |
| `8c8ddbc04e78dfcd5da6e02a2a7790c15eeec1312709a2bc42093a5422c3ec7c` | 87, 300 | `ded6a3f` | Taught pages without tables: 87 false tables per 1,000 web pages (rules 72, network 278), 43 on DocLayNet pages (rules 52, network 185). The price: 0.843 on pages with tables |

The four commits are *local*, but the first file is not: two older versions of `judge.patch` in the public history contain it (`a38111f`, `fd52261`). A third version (`32734eb`) contains a file of 83 measurements and 150 trees, 30,154 bytes, SHA-256 `d56125b240f8215b20643a6fa44b026f167ce6aa6494dc594b6915b56e04c6c7`. The message of its commit names tagged web pages as truth, so the question about web files applies to it. No trained file with 84 measurements was ever committed.

**What can be trusted.** The four bytes can be trusted to be neutral and nothing more. No score of any judge belongs to `judge.patch`. The worth in this table is the judge's own measure, half agreement of cells and half values under the right headings, and is not comparable with "tables entirely right".

`tools/bench/record_choice.py` is a separate experiment. It compares two readings of records by counting amounts with an address of their own. It uses no trees and none of these files.

## What was measured

Development pages are the half of a benchmark that may be looked at. Held-out figures are totals that were taken once, earlier; none was taken for this report. "Exact" is the archived state, "later" a descendant.

| | Exact archived state | Baseline and candidate | Result and regressions |
| --- | --- | --- | --- |
| **E1 charts** | Not scored | 3f0d4b6 against `21edb52` (*local*; its content is `c33355b` on the tip) and the solver of `17d9020`. ParseBench 1 and 2 charts | Development 0.056 to 0.548 and 0.061 to 0.617. Held out 0.438 and 0.501, against 0.846 for Nutrient and 0.906 for LlamaParse on the same 298 pages (version 1). Later, vector pages only and solver only: 0.595 and 0.636. One real table was lost in `21edb52`, which is why the guard exists. The first guard still lost 11 words in 2 of 1,651 files and was repaired afterwards. The charts agent reports that the present guard, run on all 1,651 files, lost no word; that commit is not final. The first halo rule deleted a letter of every "ff"; it was replaced before `82b9178`. 384 drawn charts: 90.9 % of the values found at the first blind reading |
| **E2 tables** | Quick checks only | See question A | See question A |
| **E3 layout** | Not scored as a whole | Prototype without tuning 0.703, then `c3f3de2` (*local*), then the tip's version | `c3f3de2`: development 0.792 and 0.910, held out 0.779 and 0.906 (ParseBench 1 and 2 layout, 274 and 281 pages). The tip uses an 8-bit file of the model: 0.787 and 0.906 through the program. The archive names the file with full precision. The targets of 0.80 and 0.91 were missed. The stage takes about 30 % more processor time than the former model. Without pixels, the small network raised layout from 0.561 to 0.636, a replay in Python after 700 training steps; its Rust code was never compiled |
| **E4 text** | Nothing to score | Python prototype | On 374 fonts nobody had looked at, 2 of 1,472 digits wrong. Both checks agreed on both errors. That is why it was not offered: it can be sure and wrong. The Rust version was never compiled in the tree |
| **E5 forms** | Not scored | 3f0d4b6 against the state of `74a6693`, before its last small edits | Forms 0.713 to 0.869, fillable forms 0.914 to 0.945, development, from stored page inputs. 59 web files with interactive fields, the author's field names as truth: right captions 23 % to 66 % of 1,620 fields, and 26 % to 70 % on the half nobody had looked at. The 23 % is the first version `f5c8574`, not the rules. **Regression found later:** after the merge with other work it read 10 of 222 development table pages as forms, most of them wrongly. That is the condition to check before it lands. Held-out half not read |
| **E6 schema** | Not scored | `b8` against `d820f68`. ExtractBench, development half, 71 documents of 18 types | Values exact 37.3 % to 47.8 % with OCR, 23.5 % to 27.6 % without. Wrong 10.6 % to 10.2 %. About 220 of 383 invented values on customs forms went away because an empty list is now written as null: a change of the output convention, not of the reading |
| **E7 judge** | Not scored, cannot judge | See question B | Dropped: repairs as candidates, the network's own likelihoods as measurements (0.8798 against 0.8797 without and with them), and stability under small disturbances (0.8827 without, 0.8814 with it) |
| **E8 onebox** | Not scored as this commit | Reading off against automatic reading. ParseBench 1, development | Text 0.736 to 0.854, formatting 0.579 to 0.754. Tables 0.825 with it. Log, "Automatic reading, second measurement" |
| **E9 main** | Not scored as a whole | Header rule, before against `ad489e2`, the same content as `4dd15bd` | Tables of opendataloader-bench, odd documents: 0.9540 to 0.9715, from 5 of 100 pages. ParseBench tables unchanged. The joined program before it: no crash and no accounting failure on 6,957 files |

**Scorers.** Commit `3e899d3` changed how pipe tables are read when scoring. The strikeout score rose from 0.736 to 0.876 with the same output, and no other part moved by more than 0.0005. The correction of the report tables is described under question A. Neither is a gain of the parser.

**Not measured.** The combination of forms, the chart guard, the reader and the judge in one program. No state with all four exists.

### Where the records are, and what is missing

* `review/frontier/README.md` holds the log, `docs/PARSING_FOUNDATION.md` sections 7.13 to 7.17 the figures of landed work. The figures of E1 to E7 that are in neither come from the dated work messages of this session of 27 and 28 December. They are not in the repository, so Root has them here for the first time.
* Harness: `tools/bench/frontier.py`, SHA-256 `1d6241bd80af6666d16590afd64ff7696454e0ba8d8a1443d0a50233fbb1fbef`, with ParseBench's scorer at `565cf06b5c89250e128308a3c10a682da076f2ae` and opendataloader-bench at `7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109`. The half of a document follows from the SHA-256 of its name.
* Data: [ParseBench](https://huggingface.co/datasets/llamaindex/ParseBench) and [ParseBench 2](https://huggingface.co/datasets/llamaindex/ParseBench-2), fetched on 27 December without recording the revision. The rule files identify it: version 1 `chart.jsonl` `82eb2d660b286a5e1b8bd57f3f159a722b13849834561211dc1ccd5c5a39582b`, `layout.jsonl` `97ddd0aa9b194a3082fcaa9172b562e32f4e6d1beeaa707a0fb3bf11731e68ef`, `table.jsonl` `66129fcc9e68ae0bf40e7d41f540002ceff9bedf46d6dafff2321ba2b7ab5231`; version 2 `charts.jsonl` `6a99cc08b826bdd2e83f3fde64ff55dcd68d1515bbd40d83021b22a36a6af508`, `forms.jsonl` `2b4302e9e30aba698df45111fd30b029a21dbcf004faca0a5700bacb3e5b901e`, `fillable_forms.jsonl` `32c20ac4acf8973ed41baa9e13b58756106915c2a21a4d496acef1f178ef8c74`.
* The three quick table checks are frozen files outside the repository: 228 report tables `999ad6ff0d2fa48a4a3942dbd8292f6c0b590ac608935b7d43e9e779300cfa48`, 364 kept tables `c9b0cd463121de3e57560ba06ecdfc66f3fb16ebaaeb19c5d910f1a74acee428`, web tables `cc00f05207f708b29658c09eb75da82a0c058c47eb7b2bd2f62d7f281d34d23b`. Page lists with addresses were not published. That is a gap.
* The training sets of q6 were deleted for lack of disk space. The recipe, the list, the checkpoint and its log remain; the bytes of the sets do not. The network can be trained again, not rebuilt bit for bit.

## Artifact register

Keyed by SHA-256 of the decoded file.

| SHA-256, bytes | Path and patch | Producer and recipe | Data and terms | Grant for the weights | State |
| --- | --- | --- | --- | --- | --- |
| `5ade746dd675137f768516f1e23ca42418086b1c81530a4b3f07ff97287df412` 1,201,446 | `layout/reader/net.bin`; tables, judge | This project, run q6 step 1,000, `tools/train/tables/` | FinTabNet (IBM, CDLA-Permissive-1.0), FinTabNet.c labels (CDLA-Permissive-2.0), pages generated from its tables, web PDF files of CC-MAIN-2021-31-PDF-UNTRUNCATED and Common Crawl | None recorded. The code licence does not cover it. The corpus is offered for research, its documents belong to their authors | **On hold**, and already public through `84e4e6d`. Superseded |
| `3fbf037cb6bcb6178ea17e51a1766736cbcb464e4bc6991e76c0961d313c9446` 4 | `layout/trees/readings.bin`; judge | Written by hand, `struct.pack('<HH', 84, 0)` | None | None needed. `docs/THIRD_PARTY.md` in the patch says it was fitted on FinTabNet and web files. For these bytes that is wrong | Placeholder. Its trained successors are **on hold** for the reason of `net.bin` |
| `80712e75ba76c4fc157a398a984c6bece9fd09600c1d5825dbb337c1bb3d6c86` 898,700 | `crates/librarian-core/data/near16.bin`; schema; on the tip | `tools/train/pointing/near_table.py` from `minishlab/potion-base-2M`, revision `389b9f64be5aa4ae7a6bc6fe95ef20ce485ae5da` | `model.safetensors` `f95ffde02ad06f63ae38eb9d400038cd5ccaf8411ec3cb650c6025113f96cbb8`, `tokenizer.json` `e67e803f624fb4d67dea1c730d06e1067e1b14d830e2c2202569e3ef0f70bb50` | MIT, by Minish. The text is in `licenses/potion-LICENSE.txt` | **Clear.** Made again for this report from that revision: identical, byte for byte |
| `1eda12c6c2df296d0d86a861a329b70b696902841b79e8cfdd513c2c43f2e882` 75,244 | `layout/trees/slants.bin`; main and all that contain it; on the tip, not on main | Commit `262fd66`, LightGBM trees for italic type on scans | "920 page images made from PDFs whose fonts are known" (`docs/PARSING_FOUNDATION.md`). Which PDFs is not recorded. The entry in `docs/THIRD_PARTY.md` names three table and layout collections and fits these trees badly | Not determined | **On hold** |
| `0c2937c5f0fed9205234fedc00c654ec2cf82b8946240962db187dec9c07b9af` 67,324 | `layout/trees/strokes.bin`; the same | The same, for bold type | The same | Not determined | **On hold** |
| `47e158c877ba082674a00463e01a52aa84917f3ba5a2c77731688c85eb4b6e75` 136,832,715 | External, needed by layout | [PaddlePaddle/PP-DocLayoutV4_onnx](https://huggingface.co/PaddlePaddle/PP-DocLayoutV4_onnx), revision `beb3488e0d7f3a3610d5dc9c2277de8fbdf40d1c`, `inference.onnx` | Training data as PaddlePaddle states it; not checked | Apache-2.0 on the model page at that revision | Clear for installing on request. Not in a package |
| `1fb0d383267d168e4ce2d7970ad56264517d5538d149d24440f27cdbe01bd186` | External, needed by the tip in place of the former | [stefanj0/PP-DocLayoutV4-int8-onnx](https://huggingface.co/stefanj0/PP-DocLayoutV4-int8-onnx), revision `239d33140715256e6b41dc2b990396f4e903e8e8` | A third party's export of the same model | Apache-2.0 as stated in `docs/THIRD_PARTY.md`. The page was not read again for this report | Works. Being compared with the full file, because it costs 0.005 and 0.003 |
| `36e966552a9bca2b2be7416e98a31679276dae933f95e362879bdbc85bf41b5e` 171,042 | `parse/cipher/shapes.bin`; named by text, contained in nothing | This session, a small network over outlines of letters | Typeface families of Fontsource (OFL-1.1, Apache-2.0, UFL-1.0). The patch says 190 families, an earlier draft 164. Unverified | Not determined | Not in the repository. **On hold** |
| `9eb70bf084266802f88b1b23cc510c0ddd08253357906c039fa378c2c5f0d7c3` 115,247 | `parse/cipher/letters.bin`; the same | Costs of letter pairs in 51 languages | Profiles of langdetect, Apache-2.0 | Follows the profiles; attribution needed | Not in the repository |

The other external models (PDFium, ONNX Runtime, PP-OCR, LightOnOCR-3, TableFormer, Heron) are named with address and SHA-256 in `crates/librarian-native/src/engine-assets.json`. That file is identical in eight of the nine patches and on main. Only `layout.patch` changes it.

**Older files with an open point.** Eight more tree files (`cells`, `crowns`, `ditches`, `headings`, `joints`, `seams`, `sides`, `tables`) are on main since `e706772` and in none of the patches. The scripts that fitted them and the list of the 21 companies left out are not in the repository, so that claim cannot be checked.

## Back to service

**Smallest safe sequence.**

1. Nothing from the archive is applied. `onebox`, `main` and `schema` need no further attention. The archive stays as it is.
2. Root states whether weights trained on PDF files of the open web may be distributed, and whether the copies in the public history may stay. Removing them would mean rewriting the history of this branch, which the request rules out, so nothing was done. The reader and every trained judge wait for that answer. So does the model of `librarian sort`, which is not in the archive and not published: it learned from the first pages and the names of such files.
3. The origin of the page images behind `slants.bin` and `strokes.bin` is written down, or the two are fitted again on pages made with public fonts, before the branch goes to main.
4. Forms land from their descendant when they read 0 of the 222 development table pages and no page without a form as a form.
5. The charts' later line lands with its guard run over all 1,651 tagged files.

**Most valuable surviving experiment: forms.** No weights, no download, and a gain on files that were never looked at.

**One replay for Root.** It needs the repository and Cargo, no document and no model, and settles question B in a few minutes.

```
git clone https://github.com/nampara-ai/librarian replay && cd replay
git checkout --detach b1f8226b02beb6045ee569cc502688cc4ba7f9ab
git show 84e4e6d01f2993b8a3fa7c35727041d774cb983c:review/frontier/wip/judge.patch | git apply --index
git write-tree        # fa19e7116251148525460d0cc7374f0e28b06fab
sha256sum crates/librarian-core/src/layout/trees/readings.bin        # 3fbf037c…
cargo test -p librarian-core --lib umpire
```

This was run here from a fresh clone. The patch applies, the tree agrees, and the result is `1 passed; 1 failed`: `the_right_reading_wins_whoever_brings_it` fails with "two columns in one". The failure is the finding. A second replay, without Cargo, is `tools/train/pointing/near_table.py` with the pinned revision of potion-base-2M; it must give `near16.bin` as in the register.

## Correction

The first version of this file (`3df2bed`) did not say that `net.bin` is already public, and it called all trained judge files local. Both points are corrected above.

Added later on 28 December: the forms commits `74a6693` and `ef1ab29`, called *local* above, are now in [forms/](forms/README.md) as patches, and [weights-provenance.md](weights-provenance.md) lists the training inputs of `net.bin` and what is known about `slants.bin` and `strokes.bin`.
