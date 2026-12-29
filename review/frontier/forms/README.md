# The two forms states, preserved

Asked for by Root on 28 December 2026. Both states read printed forms into captions, answers and boxes from the words, lines and form controls of the file, without a model. Neither is on this branch. They are kept here as source so that they outlive the machine they were written on. Nothing here is merged, and nothing was removed from or rewritten in the history.

## The patches

| | `74a6693.patch` | `ef1ab29.patch` |
| --- | --- | --- |
| Holds | commit `74a66934f0e972dcc7d9aa97515c53735121b906` | commit `ef1ab29d1a51ed6c9b9780a670e6c6b27080363f` |
| Base, reachable from this branch | `3f0d4b685799287c448acd1887ca8f12b9e0be8f` | `84e4e6d01f2993b8a3fa7c35727041d774cb983c` |
| Files, lines | 25 files, 8,745 added, 23 removed | 32 files, 10,009 added, 30 removed |
| Tree after applying | `6738f1bda15a88ee6add7981a4b05e76fcc5fbfe` | `9d4015d368decb7ec40ebb37b8caba54964dc99b` |
| SHA-256 of the patch | `6db832feaa05bd9e113918663ff69c8ea7c0a280cf7a7a48d00f8b024960ab37` | `e5063e145ce9d7170e2f889008629faf6d2e927532f5a0237249e60f5166a6a2` |
| What it is | The state whose scores are in its commit message | The same work joined with the branch at `84e4e6d`, and the decision whether a page is a form |

Both hold Rust source, documentation and, in the second, three files under `tools/bench/`. There is no binary file in either. Each patch was applied to its base in an empty index, and the tree that came out is the tree of the commit.

```sh
git switch --detach 84e4e6d01f2993b8a3fa7c35727041d774cb983c
git apply --index /path/to/ef1ab29.patch   # a copy taken from this branch
git write-tree                             # 9d4015d368decb7ec40ebb37b8caba54964dc99b
```

**Take `ef1ab29`.** It is the later state, reads more fields, and has none of the ten false forms. `74a6693` is kept because its scores were recorded first. The base of `ef1ab29` carries the held network inside `review/frontier/wip/tables.patch` and `judge.patch`; the patch neither contains nor needs it. To stay clear of that commit, compare the files of the patch with a base of your own instead of checking out `84e4e6d`: merging `ef1ab29` with the branch at `f87910a` gives ten conflicts.

## Check 1: 59 web forms with their own field names

An interactive PDF form names each of its fields and often describes it for screen readers. That is an answer key made by the author of the form, not by us or by a benchmark.

* **Files.** 59 PDF files, 285 pages, from CC-MAIN-2021-31-PDF-UNTRUNCATED. `tools/bench/webforms.txt` in `ef1ab29.patch` names them by the first 16 digits of their SHA-256, with the name in the collection where it was recorded (52 of 59). Name each file `<those 16 digits>.pdf`. The files are not in the repository.
* **What counts.** A field has an answer when every word of its description, or of the last part of its name, is printed on its page, and one of these words has at least three letters. 1,620 fields have one, 1,515 do not and are not scored. A field is right when the parser lists a field at that place (more than half of the smaller box is shared) whose caption holds at least half of the words of the answer.
* **Halves.** Files whose CRC-32 of the name without `.pdf` is odd are the test half. Rules were developed on the open half. Of the test half only totals were read.
* **Command.** `tools/bench/webforms.py --librarian BIN --pdfs FOLDER --out NEW_FOLDER`, Python with `pypdf` 7.4.2. The script gives the program an empty workspace, and both versions then stop with "pdfium engine not installed". Run `librarian --library WORKSPACE engines install` once and write that folder in place of `out / "workspace"` in the script. For `74a6693` also remove `"--ocr=off"`: that version reads no scans unless asked and rejects the value `off`. These two changes to a copy of the script are all that was changed for the figures below.

Both programs were built again from the commits on 28 December, after 17:00 UTC, and run on the 59 files.

| Program | Right, open half (806) | Right, test half (814) | Right, all (1,620) | No field found | Other or no caption |
| --- | --- | --- | --- | --- | --- |
| `f87910a`, this branch without the forms | 0.000 | 0.000 | 0.000 | 1,620 | 0 |
| `f5c8574`, first version, measured 28 December, 05:50 | 0.205 | 0.26 | 0.231 | 1,058 | |
| `74a6693` | 0.618 | 0.705 | 0.662 | 232 | 316 |
| `ef1ab29` | 0.661 | 0.736 | 0.699 | 159 | 329 |

`f87910a` has no list of fields in this form, so its zeros say that the feature is missing, not that it fails. An earlier note gives 0.656 for the work that became `74a6693`; it was measured shortly before the last changes to it.

## Check 2: tables read as forms

* **Pages.** The 222 development pages of the part `tables` of [ParseBench 2](https://huggingface.co/datasets/llamaindex/ParseBench-2). A page is in the development half when the SHA-256 of its document name is odd; `half()` in `tools/bench/frontier.py` is the definition.
* **Command.** `librarian --library WORKSPACE parse FOLDER -o OUT --words --ocr=off`, for `74a6693` without `--ocr=off`. Then count the files whose `.layout.json` has entries in `document.fields`, and those with an element that has `answers`. The latter are written as a form in the Markdown.
* **What was found on 28 December, 08:47 UTC.** The work after `74a6693`, just joined with the branch and not committed in that state, read 10 of the 222 pages as forms. The pages were laid out by `examples/relayout.rs` from stored page inputs. That state cannot be built again. The committed `74a6693` can, and shows the same ten pages and five more.

| Page | `74a6693`: fields, written as | `ef1ab29`: fields, written as | What the page is |
| --- | --- | --- | --- |
| `Goldman Sachs 10-k_page84` * | 14, form | none | Text and small tables of an annual report in two columns |
| `Goldman Sachs 10-k_page85` * | 11, form | none | The same |
| `SERFF_TX_random_pages 1_page1028` * | 8, form | none | One table with one row of rates |
| `SERFF_TX_random_pages 1_page1045` * | 13, form | none | Head of a filing with labels and values, above a table with one row |
| `SERFF_TX_random_pages 1_page1197` * | 28, table | none | A list of filings with lines around every cell |
| `hard_page1` * | 41, form | none | A table of permitted uses with many empty cells |
| `hard_page2` * | 118, form | none | The same |
| `Apple 10-k_page1` * | 11, form | 11, table | Cover of an annual report with boxes to tick |
| `Goldman_Sachs_10-k__p1_page1` * | 14, form | 14, table | The same, printed sideways |
| `SERFF_TX_random_pages 1_page831` * | 10, form | none | A filled exhibit with labelled blanks above a table |
| `1657221585__p19_page1` | 59, form | none | A table of an official journal, printed sideways |
| `1657221585_page40` | 44, form | none | A table of the same journal |
| `203924_fb04e77929bf4bbc93dbd659653a4f01_page27` | 12, form | none | A table of research needs |
| `drought-tolerant-plant-list_page1` | 4, form | none | Title page with drawings and small tables |
| `drought-tolerant-plant-list_page3` | 99, form | 42, table | A table with drawn signs for sun and water |
| `1948bb0c-01f1-aa67-a1bd-4d54323f4f0d_page2` | none | 84, table | A broadcast order: labels and values above a table |
| `sizingchart_page1`, `sizingchart_page2` | none | 15 and 34, table | Tables of sizes |
| **Pages written as a form** | **14 of 222** | **0 of 222** | |
| **Pages with a list of fields** | **15** | **6** | |

The ten pages of the first finding are marked with a star. Three of them hold real places to fill in: the two report covers and the filled exhibit. `page1045` can be argued about, because its head is a list of labels and values. The other six were plainly wrong, as were all five that the committed state adds.

**Why it happened.** Up to `74a6693` a page was read as a form as soon as enough empty places were found, and an empty table cell, a gap between two lines of a table or a drawn sign counts as a place.

**What changed.** `ef1ab29` weighs what speaks for a form against what speaks for a table of data. A page whose places lie in grids with much print, or that only has boxes to tick, keeps its usual reading when that reading finds a table, and lists its fields beside it. Outlines that are parts of drawings, underlines, scales and dividers are no longer places.

## What is not settled

* **Six table pages still list fields in the JSON at `ef1ab29`.** For three of them, the plant list and the two tables of sizes, the list is wrong, because drawn signs or empty cells are taken for places. The Markdown is not touched by it.
* **`ef1ab29` was never scored on the benchmarks.** The commit says so itself. Only the two checks above were run on it. For `74a6693` the recorded scores on the development half of ParseBench 2 are 0.713 before and 0.869 after for forms (235 pages), and 0.914 and 0.945 for fillable forms (61 pages), from stored page inputs. They were not run again for this note.
* **The full test suite, clippy and the robustness sweep are not on record for either commit.** Every character of the 222 pages was accounted for in both runs.
* The web forms come from one collection. 1,515 of their 3,135 fields have no name that could be checked.
* **Unseen pages.** The later forms line was read on 203 web files that nobody had opened before, 1,476 pages. It wrote 16 of them as forms, 12 rightly and 4 wrongly. `ef1ab29` was not measured that way.
* The forms line went on after `ef1ab29`. It will come to this branch as an ordinary commit once it has passed the whole check. These two patches will not be updated.
