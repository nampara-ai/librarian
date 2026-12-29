# Frontier log

Working notes of the branch `claude/sleepy-galileo-wvmojh`: what was measured, what was learned, what is in progress. The reference documents are in `docs/`. This folder is for whoever continues the work. `S` in the briefs stands for a scratch folder outside the repository.

## Direction (Jake, 2026-12-27)

One engine that is excellent at text, tables, charts, pictures, forms and schemas at once, faster, cheaper and simpler than the fragmented tools of today. No reward hacking and no overfitting. The rules that follow:

1. A number counts only if it comes from the same command line for every kind of document.
2. The held-out half decides. A gain that is less than half as large there is simplified or replaced by something learned from external data.
3. Cheap first: facts of the file, then small networks that are always on, then pixel models on the regions that need them.
4. Published outputs of other engines may be used to choose and to compare, never as training data or lookup.

## Starting line, 2026-12-27

Development half, measured with `tools/bench/frontier.py` on commit 69833fa of the earlier branch.

| Part | Native text only | `--ocr --structure=all` | Best published, whole collection |
| --- | --- | --- | --- |
| ParseBench tables | 0.769 | 0.863 | 0.933 (LlamaParse Agentic Plus) |
| ParseBench charts | 0.056 | 0.052 | 0.922 (LlamaParse Agentic Plus) |
| ParseBench text | 0.737 | 0.856 | 0.903 (OCRia-1) |
| ParseBench formatting | 0.510 | 0.725 | 0.855 (OCRia-1) |
| ParseBench grounding | 0.437 | 0.525 | 0.775 (Nutrient) |
| ParseBench 2 text | 0.576 | | 0.909 (LlamaParse Agentic Plus) |
| ParseBench 2 tables | 0.761 | | 0.952 for all table sets (LlamaParse Agentic Plus) |
| ParseBench 2 financial, insurance, dense tables | 0.581, 0.602, 0.596 | | the same |
| ParseBench 2 charts | 0.061 | | 0.940 (LlamaParse Agentic Plus) |
| ParseBench 2 grounding | 0.601 | | 0.911 (LlamaParse Agentic Plus) |
| ParseBench 2 forms, fillable forms | 0.713, 0.914 | | 0.892 for both (LlamaParse Agentic Plus) |

The published figures cover the whole collections, ours one half.

## Warning: our table rules are fitted to the development half, 2026-12-27

ParseBench 1 tables, native text, no models. The held-out half was read as a total, once.

| Engine | Development, 211 pages | Held out, 292 pages | Change |
| --- | --- | --- | --- |
| Ours at ad489e2 | 0.827 | 0.669 | -0.158 |
| Nutrient, 6 November run | 0.880 | 0.848 | -0.032 |
| LlamaParse Agentic Plus | 0.936 | 0.930 | -0.006 |
| LightOnOCR-3-0.8B | not taken | 0.853 | |

The held-out half is a little harder for others and much harder for us. Pages under 0.5: 14 % of the development half, 32 % of the held-out half. Averaged over documents instead of pages, ours falls from 0.79 to 0.68. opendataloader-bench shows the same: tables 0.972 on the odd documents, 0.725 on the even ones. Formatting shows no such gap (0.586 held out).

So every table figure of the development half in this log and in the reference overstates what a new document gets. The gains came from rules written while looking at those pages. What follows:

* A table change is judged first on 371 tagged tables of random web files that nobody looked at (rules today: 42.9 % whole tables right), then on the held-out total at milestones. The development half only checks that nothing broke.
* No new table rule is written from a development page.
* The first learned table reader failed that web test too, 30.7 % against 42.9 %, although it had won clearly on annual reports, its training material. It was not merged.

## Findings

* Nearly all benchmark pages carry native text, and most charts are vector drawings. The words and lines are given. What is missing is structure and roles.
* PP-DocLayoutV4 (Apache-2.0) with native words assigned to its regions scored 0.703 on grounding without OCR or tuning, against 0.525 for the present layout model with OCR.
* Many tables have nearly perfect cells and no matching record, because a title is read as a header row or a header row as data.
* On 12 of 154 native text pages the score is 0. Several have fonts whose character map is missing or false.
* 32 of 165 development pages of ParseBench 2 financial tables score 0.03 because of the letters, not the tables. Digits with glyph names such as `two.tnum` come out as punctuation, and one filing producer writes subset fonts whose character map belongs to another numbering, so that "The Security" is read as "IWT HTRdaXch". Nothing looks missing, and the text is printed with confidence.
* Correction, 27 December. The public leaderboard and the published result files hold Nutrient's run of 21 September. A newer run of 6 November lies in an open request for the result collection (number 4 there, revision 201e7101). It scores 0.880 on the development tables, not 0.772, and is above our 0.863 with models. The comparison on main (`docs/PARSER_COMPARISON.md`) uses it and is right. Compare with the November run from now on. The published figures of other engines can be out of date in the same way.
* The scorer read our own tables wrongly until 27 December. The converter of ParseBench for Markdown tables leaves `~~5~~` and `\$` as they stand and takes `a_b_c` for emphasis. `tools/bench/frontier.py` now reads pipe tables by the rules of GitHub's Markdown. This changes the reading of about 55 development pages. With the same output, strikeout reads 0.876 instead of 0.736 (commit 3f0d4b6, development half), and no other part moves by more than 0.0005. The parser did not change, so this is not a gain.
* Is there text in this picture? A small detector (1.8 MB) was tried as a cheap gate before OCR on 240 pictures of development pages. The detector that OCR uses anyway answers in 33 ms (median) and found no text in 45 of them. The small one at 320 pixels takes 7 ms and misses 6 of 100 pictures with text. The saving is too small for the loss, so no gate was built. What costs time is starting the engine, drawing the page and recognition.
* A score cache wrote false zeros when only part of the pages was scored again. Fixed on 2026-12-27; a partly cached run now equals a fresh one.

## Scanned pages: is a router worth it? 2026-12-27

99 scanned pages of the development half of ParseBench text, 91 of its formatting part. Ours is `--ocr --structure=all`, without careful reading. The others are published outputs scored with the same scorer (`tools/bench/rivals.py`).

| Engine | Text | of it correctness | of it order | Formatting |
| --- | --- | --- | --- | --- |
| Ours | 0.772 | 0.817 | 0.601 | 0.575 |
| LightOnOCR-3-0.8B | 0.826 | 0.848 | 0.713 | 0.552 |
| MinerU2.5-Pro-1.2B | 0.819 | 0.850 | 0.686 | 0.378 |
| OvisOCR2 | 0.826 | 0.861 | 0.673 | 0.249 |
| OCRia-1 | 0.863 | 0.878 | 0.756 | 0.778 |
| LlamaParse Agentic Plus | 0.859 | 0.876 | 0.751 | 0.717 |
| Perfect choice for each page, ours or LightOnOCR | 0.861 | 0.882 | 0.743 | 0.691 |
| Perfect choice for each page, ours or any of the three small ones | 0.877 | 0.896 | 0.762 | 0.709 |

* The two local readers complement each other: a perfect choice between them equals the best published engines in text.
* A perfect choice is a ceiling, not a result.
* The careful reading of section 4.1 already is a judge: the vision model proposes and the letter probabilities of the recognizer decide word by word. Its cost is the trouble, 87 seconds for a page on four cores against less than one.
* It changes words only. The widest gap in text is the order of reading (0.601 against 0.751), and the wider one is formatting. Neither is touched by it.
* What follows: order and roles on scans from the new layout model, and careful reading of the doubtful regions instead of the whole page.

## Tables: is a judge worth it? 2026-12-27

211 table pages of the development half of ParseBench. "Merged" is commit 3f0d4b6, which joins main and the long-running branch. "With models" is the earlier branch with `--ocr --structure=all`.

| Engine | Table score | of it cells and structure | of it records |
| --- | --- | --- | --- |
| LlamaParse Agentic Plus | 0.936 | 0.951 | 0.913 |
| OCRia-1 | 0.915 | 0.938 | 0.882 |
| Ours with models | 0.863 | 0.912 | 0.795 |
| LightOnOCR-3-0.8B | 0.832 | 0.876 | 0.778 |
| Ours merged, native text only | 0.827 | 0.883 | 0.753 |
| MinerU2.5-Pro-1.2B | 0.778 | 0.923 | 0.598 |
| Nutrient DWS Agentic, 6 November | 0.880 | 0.918 | 0.825 |
| Nutrient DWS Agentic, 21 September | 0.772 | 0.820 | 0.709 |
| Perfect choice, our two readings | 0.897 | | 0.841 |
| Perfect choice, our model reading or LightOnOCR | 0.931 | | 0.895 |
| Perfect choice, ours or any small open model | 0.952 | | 0.918 |

A judge that picks the better of the readings at hand is worth building for tables. The ceiling with one small open model is level with the best published engine.

Built and measured on 28 December for our own two readings: see "A judge between the readings of a table". It does not ship.

## The merged engine, native text only, 2026-12-27

Development half, before (69833fa) and after the merge (3f0d4b6).

| Part | Before | Merged |
| --- | --- | --- |
| Tables | 0.769 | 0.827 |
| Charts | 0.056 | 0.059 |
| Grounding | 0.437 | 0.435 |
| ParseBench 2 text | 0.576 | 0.574 |
| ParseBench 2 headings, strikeout, underline | 0.957, 0.715, 0.919 | 0.958, 0.736, 0.917 |
| ParseBench 2 tables | 0.761 | 0.808 |
| ParseBench 2 complex headers | 0.130 | 0.130 |
| ParseBench 2 financial, insurance, dense | 0.581, 0.602, 0.596 | 0.581, 0.606, 0.598 |
| ParseBench 2 charts, grounding | 0.061, 0.601 | 0.062, 0.602 |
| ParseBench 2 forms, fillable forms | 0.713, 0.914 | 0.716, 0.916 |

56 of the 73 pages with complex headers are scans, which this run does not read. Their 17 native pages score 0.557.

## The cost of reading by default, 2026-12-27

40 pages of opendataloader-bench, one worker, processor time: 0.35 s without local reading, 26 s with `--ocr`, 17 s with `--ocr=selective`. 13 of the pages hold pictures, and nearly all of the time goes into photographs, logos and figures. Reading must become the default for scans, and must first ask at almost no cost whether a picture holds text.

### Automatic reading, second measurement

The engine now starts at the first picture that needs it, and the page models are used only for pages whose words come from OCR. Development half, ParseBench 1:

| Part | Off | Automatic |
| --- | --- | --- |
| Text (253 pages): correctness, order, together | 0.802, 0.599, 0.736 | 0.877, 0.804, 0.854 |
| Formatting (241 pages) | 0.579 | 0.754 |
| Tables (211 pages): GriTS, records, together | not finished | 0.887, 0.744, 0.825 |

Processor time for ten scanned pages by step: finding the lines 3.9 s, reading them 1.4 s, looking for foreign scripts 1.2 s, headings 0.65 s, loading 0.53 s. The line finder is the part to replace.

## Tables declared by the author, 2026-12-27

A tagged PDF says which words belong to which cell. In a sample of 602 PDFs from Common Crawl, 37 % had a usable structure tree and 17 % had tagged tables. None of the test collections shows this: their pages were cut out of their files and mostly lost the tags.

* **What the tags leave out.** Word and Excel state no spans and leave out covered cells; Excel also leaves out empty ones. The spans follow from the positions. Excel writes a sheet with hidden columns as one table a cell. Those pieces are put together again.
* **First reading of 150 unseen files with frozen rules**, 36 changed pages looked at: about 25 better, 7 no different, 4 worse. The rules changed after that, so this is not the score of the present ones.
* **Tags for the text and the reading order of whole pages:** worse than our own reading, 0.827 against 0.864. Not used.
* **Training material.** 1,501 more tagged files give labels for the table network, from documents nobody chose for a benchmark.

## Ideas that failed, 2026-12-27

* **Clipping rectangles as cell borders.** Found on 0 to 3 % of pages. Not worth code.
* **A router for text pages.** The gain of a perfect choice was too small to pay for it.
* **A judge between our own two readings of a table.** The first one scored 0.8657, the page models alone 0.8671. A perfect choice reaches 0.893 between rules and page models and 0.900 with the learned reader added. It stays open only for regions, and only if that ceiling is clearly higher.
* **Author tags as teacher for headings.** 322 tagged web files with three or more heading tags. On 53 of them the present heading trees find 78 % of the tagged headings (AUC 0.93), but 49 % of what they call a heading is tagged as something else. Reading 40 of those cases: most are real headings, such as "4.1 Mamdani" and "9.1 Scheduled Version Updates", which the authors left as plain paragraphs. Table tags are made by the program and are mostly right; heading tags depend on the author and are often missing. Training on them would teach the trees to miss headings.
* **A table network trained on annual reports only.** Better on financial tables (0.581 to 0.646) and worse everywhere else (ParseBench 1 tables 0.7685 to 0.7442). It joins neighbouring tables. Mixed training replaces it.

## Where formatting is lost, 2026-12-27

Automatic reading, 230 pages of the development half, score 0.754. Lost on titles 0.133, on styling 0.079, on formulas 0.034, on code 0.012. The share lost on titles, by cause, for each page with titles:

| Cause | Loss |
| --- | --- |
| Title right, level wrong against its parent | 0.078 |
| Text not read | 0.055 |
| Text slightly different, from OCR | 0.036 |
| Title split or joined | 0.028 |
| Written as a bold line | 0.021 |
| Written as a plain line | 0.017 |
| Inside a table | 0.013 |

Finding titles is nearly solved. Their levels are not.

## Tables on web documents, rules only, 2026-12-28

A change to a table rule is now accepted on three quick checks, none of which is a benchmark page: 872 tagged web files whose authors declared their tables, 364 pages that were right before ("kept"), and 228 annual report tables of companies left out of all training. The held-out half of the benchmark is read as a total at milestones.

| Check | Start | End |
| --- | --- | --- |
| Web tables fully right | 50.5 % | 63.6 % |
| The tenth of the web files that no one looked at | 49.4 % | 62.4 % |
| ParseBench 1 tables, held out | 0.669 | 0.708 |
| ParseBench 1 tables, development | 0.825 | 0.821 |

The gain came with a small loss on the development half, which is the expected sign of rules that no longer fit it.

By the way a table is drawn, at the end: full grid 77 % right (three quarters of all tables), column lines only 25, row lines only 34, some lines 17, no lines 17, half of the last found not at all. Most of the wrong ones with a full grid are habits of tagging, not of reading. Rules have reached their limit here; the learned reader takes over from this point.

**What failed.** Joining tables again after a split. Reading stripes as rows in general. Columns implied by the header alone. Clearing the implied columns when stacked lines are found (20 tables worse). Each of them helped some page and cost more elsewhere.

**A check that measured a convention.** The annual report check first gave 23.7 % for the rules and 57.0 % for the reader. The labels let a section title at the left edge span the table; the rules put it in the first column. When both count as right, the figures are 61.0 % and 70.6 %. The reader had learned the convention of its labels. Before a large gain is believed, look at what the baseline is punished for.

**One word costs one page.** A page whose words were not all placed exactly once used to refuse the whole file. The page is now laid out again from its words alone, marked for review, and named in the summary.

## The kind of a document, 2026-12-28

FinePDFs (ODC-By 1.0) holds the text and the address of hundreds of millions of PDFs. The file name is a label that the author wrote without meaning to: `minutes-2014-03.pdf`, `preisliste.pdf`. A tower for the words of a document and a tower for the letters of a name are trained to meet, as CLIP does with pictures and captions. After that any name can be asked for, also one that nobody trained.

Test: 974 documents of sites that were left out, 40 kinds in 13 languages, the truth taken from the file name, so that a perfect reader would not reach 100 %.

| Model | Size | Time for a document | Right at the first try | Among the first three |
| --- | --- | --- | --- | --- |
| Ours, 169,000 documents, name only | 3 MB | under 1 ms | 0.360 | 0.543 |
| multilingual-e5-small, best of four ways to ask | 118 MB | 262 ms | 0.305 | 0.474 |
| potion-base-8M, best of four ways to ask | 30 MB | 6 ms | 0.137 | 0.270 |
| A linear model trained on these 40 kinds | 1.3 MB | under 1 ms | 0.616 | 0.799 |

* The score of a name must be compared with its usual score on other documents. Without this, a few names take everything (0.261 instead of 0.360).
* Thirty examples of each kind bring the ready-made model to 0.354, no more than the bare name brings ours.
* The time of the ready-made models was taken on a busy machine and is an upper bound.

**Where does one document of a bundle end?** Bundles made from pages of web files: 1,500 of unseen sites. A few features of two neighbouring pages in a small tree model find 62 % of the borders, 72 % of its borders are right, and 14 % of the bundles come out entirely right. A plain rule (page number 1, or new head and foot lines) reaches 0.45 against 0.67 (F1). Not good enough for a product yet.

## A claim that cannot be checked

`docs/PARSING_FOUNDATION.md` says that companies of the benchmark collections were left out of the training of a model. The list used for it is not in the repository, so the claim cannot be confirmed. Treat it as unproven until the list is stored.

## Which reading to trust without the answers, 2026-12-28

Two programs read the records of one page and disagree. No answer key exists. Can the readings alone show which one is better, more often than always taking the reader that is better on average?

**Hypothesis**, written before any sign was computed. A right reading gives every amount an address of its own: section, row label and heading path. Lost sections and headings make addresses collide, and lost amounts lower the count. So the reading with more amounts whose address occurs once is the better one. Ties go to the reading with more amounts that are the sum of those above them, then to the one with more amounts read, then to the reader that is better on average.

**Method.** Annotated pages of annual reports (FinTabNet.c). Development: 339 pages of 180 companies. Test: 322 pages of 182 other companies, 11,193 amounts. The better reading has more amounts with the right value, label, heading and section. The readers are those of main and of `codex/ledger-records-20261227` (3ab3688), and main's reader with the additions of 8f96e8f.

| Pair, test pages | Pages that differ | Always the better reader | The sign | Pages gained, lost | Chance |
| --- | --- | --- | --- | --- | --- |
| Main's reader on our layout, ledger line on its own | 72 | 50 | 69 | 20, 1 | 0.00002 |
| Both readers on our layout | 66 | 47 | 64 | 18, 1 | 0.00008 |
| Ledger line on its own layout, main's reader with the additions on ours | 52 | 43 | 46 | 5, 2 | 0.45 |

In the first pair the sign raises the amounts that are fully right from 6,257 to 6,419, by 1.5 points (95 % interval over companies 0.6 to 2.4). The best possible choice of pages gives 6,443. In the third pair the gain is 0.8 points (0.0 to 1.9) and could be chance. The test pages were scored twice: the first scorer compared leader dots as words of the label. The signs did not change in between.

**What it cannot see.** One known error was put into a reading of each development page.

| Error | Pages | Addresses prefer the undamaged, the damaged reading | Sums prefer the undamaged, the damaged reading |
| --- | --- | --- | --- |
| One digit wrong | 250 | 0 %, 0 % | 46 %, 0 % |
| Sign lost or added | 254 | 0 %, 0 % | 39 %, 1 % |
| Two amounts of a row swapped | 242 | 0 %, 0 % | 50 %, 0 % |
| Amount in the next column | 124 | 5 %, 10 % | 50 %, 0 % |
| Amounts of a row missing | 254 | 92 %, 3 % | 50 %, 0 % |
| Two headings swapped | 242 | 0 %, 1 % | 0 %, 0 % |
| A row of years taken for amounts | 254 | 0 %, 100 % | 0 %, 0 % |

* The sign rewards completeness. Counting the amounts read does as well (70, 65 and 46 pages). It works here because these readers fail by leaving things out.
* It says which reading is better and not that the better one is right.
* Leaving out amounts printed as a year removes the last fault of the table and costs two pages of the first pair and one of the second.
* Fewer review codes is no sign: over the four pairs tried it was right on 59 to 85 % of the pages where it spoke and lost more pages than it gained. This was measured with the first scorer.

**What it costs.** A second reader for each page, for one point, which mostly goes once the better reader has improved.

**What follows.**

* No second reader. The program keeps one reading of the records.
* Sums are a warning on amounts and never change one. The `checks` of the report already do this for blocks that end in a total.
* The counts of addresses and of amounts read compare two builds on reports that nobody annotated: `tools/bench/record_choice.py compare`. The `damage` and `score` commands repeat the two tables on other files. False tables full of numbers raise both counts, so this does not replace a benchmark with prose pages. Tables whose amounts the records leave out count as nothing.

The branch `codex/ledger-records-20261227` has a finer approach to the same question (6894428, `review/records/arbitration`). It decides region by region with evidence from the page. We have not checked it.

## The heading tree of two colleagues, 2026-12-28

Linnaeus and Bob Ross built a heading tree with parents, extents and cross-references, a fuller reading of PDF bookmarks, described status icons from HTML, TIFF pages with unequal resolution and tiled LZW images (d687209, d965002, 1a03b67, 85b3fcc, 595eb11). Their commits are merged under their names. We checked them on files of our own.

**Files with bookmarks.** 62 tagged web files hold 768 headings that their authors marked. Both programs find 75.0 % of them. On the files with bookmarks the right parent rises from 77.1 % of the headings found to 85.5 %. Six files gain and none loses. This part is taken as it is.

**Files without bookmarks.** Their pass also weighs type, counters and indentation where the author set no bookmarks. We removed the bookmarks of 54 other web files and used them as the answers.

| Levels from | Right parent | Mean of the files | Right path from the top |
| --- | --- | --- | --- |
| The style of the heading, as before | 69.2 % | 73.2 % | 62.9 % |
| The ordered-tree pass | 69.9 % | 70.8 % | 65.7 % |

The pass is better on 8 files and worse on 11. Its evidence from decimal numbers was right 27 times and wrong never, but all 27 headings stand in one data sheet. Its evidence from type was right 13 times and wrong 40 times. We left it out where fewer than three headings match a bookmark. There the levels come from the style, and the tree, the extents and the references follow these levels.

**Icons in HTML.** On 577 office and HTML files, 40 changed. Descriptions of icons are now read. Some of them are noise, such as "line" or "next page". Two faults were repaired: a description was joined to the next word ("flagNew Zealand"), and a picture between two list items ended the list.

## Names as people type them, 2026-12-28

The sorter was good at the names we gave it and nearly blind to the names people type. With "invoices" for "invoice" it was right in 39 % of the cases instead of 87 % (six kinds to choose from). It had learned from file names, and there the word for a kind stands in the singular.

A colleague without sight of our lists wrote six names for each of 41 kinds. We looked at the first three and only at totals of the last three. The model was not trained again. A name is now brought to the usual kinds: many become one, a list of 815 other names is searched, and the table of word meanings that the schema work uses (16 numbers for each word) covers the rest.

| Names, 978 web documents, right of six kinds | Before | After |
| --- | --- | --- |
| The usual ones | 87 % | 89 % |
| In the plural | 39 % | 88 % |
| Other words, looked at | 32 % | 86 % |
| Other words, not looked at | 38 % | 81 % |

* A table with 64 numbers for each word is hardly better than the one with 16 that the program already holds.
* A meaning that is only somewhat close must not count. With a low limit more names are understood, but unlisted names such as the title of a project are pulled to a wrong kind. The limit is now high, and the list does most of the work.
* Two names that stand for one usual kind ("Schedule A" and "Schedule C") are now told apart by the printed text alone.
* On single pages from the middle of a document the sorter is weak: 0.60 macro F1 on six kinds, where a commercial classifier has 0.88. It learned from the beginnings of documents.

The sorter itself is not in the public branch. Its models learned from texts of web files, and whether they may be given away is an open question for the owner.

## Memory of the reader of scans, 2026-12-28

A scan of 50 pages came back with 50 empty pages. The reading process had grown past its limit and was stopped, was started again in the same way, was stopped again, and then the file was read without OCR. Three faults, each harmless alone.

* The inference library keeps the largest block it ever needed for each model. Pages of different sizes let it grow with every page. It now gives the memory back after each run. Other settings of the library and of the memory allocator changed nothing.
* The second attempt after a stop now runs with one page at a time. The same 50 pages need 0.95 GB then, and their Markdown is identical.
* The third attempt leaves out OCR, models and pictures. The report now says so and names the pages that were not read. A reader who sees empty pages cannot know why.

## Two rules for records that were not built, 2026-12-28

The records of annual reports were compared with the annotations of FinTabNet.c, on the development companies only.

**Sections after a total.** Of 1,584 amounts with a wrong section, 769 stand below a total at which the program ends the section. The annotation continues the section there: 606 of the amounts follow the total, and 163 are totals themselves. In print, the row after a total often belongs to the whole table. Nothing on the page decides it, so the program keeps its reading. A rule fitted to the annotation would raise the score and tell the reader nothing.

**Bare years as sections.** A row that holds only "2017" can head the rows below it. In the annual reports 262 amounts in 5 tables would gain from such a rule. Among 5,183 tables from web pages one such row exists, and it does head the rows below. Among 317 tables of our kept set four exist, and none of them does. The rule was left out.

## Words read inside a picture, 2026-12-28

A diagram whose words were read by OCR stood as loose lines in the running text, with its picture at the top of the page. On pages without the layout model such an image is now a picture that holds its words, unless it carries a table, dense text or type that the file prints over it (304a493).

| Odd half of opendataloader-bench, 100 pages | Before | After |
| --- | --- | --- |
| Headings | 0.8866 | 0.8925 |
| Reading order | 0.9279 | 0.9291 |
| Tables | 0.9715 | 0.9715 |

Five pages change and none loses. The benchmark did not show the fault of the first version: it also took printed type into the picture, on 13 of 95 web pages with images. That was seen only by reading pages outside the benchmark. With the check that removed it, 44 of the 95 pages change. Of ten that were read, nine are better and one is mixed.

**Failed: three quarters read.** The check leaves an image alone if any word on it is printed type. Images that hold both kinds fall into two groups by the share of their ink that was read, so a limit of three quarters looked better. It moved no benchmark figure and changed four of the 95 web pages, two for the better and two for the worse: a report lost its title into the picture, and a page number became picture text. It was dropped.

## Threads that wait, 2026-12-28

ONNX Runtime keeps the threads of a model busy while they wait for work. Since bb2309a they sleep. Five scans and five native pages, OCR and all models, one worker, both programs by turns, order reversed in the second round, load 16 to 22 on four cores:

| Per page | Round | Before | After |
| --- | --- | --- | --- |
| Processor time | 1 | 7.65 s | 5.28 s |
| Processor time | 2 | 8.08 s | 5.10 s |
| Wall time | 1 | 24.5 s | 31.0 s |
| Wall time | 2 | 34.4 s | 18.5 s |

A third less processor time, and the results are the same byte for byte. Wall time shows no clear difference, and an idle machine was not measured. The 8-bit layout model alone took 2.65 s of processor time per page before and 0.88 s after.

## The page layout model: its cost and its two files, 2026-12-28

Section 7.18 of `docs/PARSING_FOUNDATION.md` has the figures. In short:

* **PP-DocLayoutV4 is slower than Heron**, by about 30 % of the structure stage. The cheap levers are used up. Threads sleep now. The input is fixed at 800 by 800 pixels in both published files. Treating denormal numbers as zero changes nothing, 0.90 s of processor time either way. An output that the parser never reads costs about 2 %. No single operator stands out. A profile by the clock seemed to show slow ones, but on a busy machine that only shows where the process waited.
* **The 8-bit file loses a little.** On 428 pages of DocLayNet with regions marked by people: 0.0045 less F1 per page, standard error 0.0028. On the development half: 0.0051 less on `layout`, standard error 0.0029, and 0.0029 less on `layout2`, standard error 0.0025. All three point the same way, so a small loss is likely. It is not a shift that a limit could correct: the scores differ by chance around zero, and text turns into headings as often as headings into text. The file was kept by a rule set before the count was complete: go back if the loss reaches twice its standard error.
* **The number of workers stays.** Ten scans with OCR and all models, five rounds: two workers were 0.7 to 1.5 times as fast as one, four workers 0.9 to 1.8 times. Four gained only while the machine was calmer. Peak memory 1.4, 2.2 and 3.2 GB.

## A judge between the readings of a table, 2026-12-28

**Negative result: it does not ship.** A judge of 60 KB measures 87 things about each reading of a table (how the grid lies on the words, whether columns are of one kind, whether sums come out, how far the readings agree) and picks one. It was fitted on tagged web files, FinTabNet and made pages, on readings of several versions of the table network, and asked about a version it had not seen (q7-a). The first reading, that of the rules, stands unless another is better with a chance of 0.7. It beats the rules. It does not beat the two margins of the table reader, which let the network change a table only where the network finds its own reading much more likely than that of the rules.

| Check | Rules | Network alone | Judge | Margins |
| --- | --- | --- | --- | --- |
| Web files looked at, 513 tables right | 64.9 % | 65.2 % | 66.4 % | 66.9 % |
| Web files not looked at, 371 tables right | 63.2 % | | 65.6 % | 66.4 % |
| Pages the rules read right before, 364 tables | 91.9 % | 72.4 % | 86.8 % | 87.4 % |
| Annual reports, 228 tables wholly right | 62.7 % | | 71.9 % | 75.4 % |
| False tables per 1,000 web pages without one | 78 | 255 | 87 | 64 |
| False tables per 1,000 DocLayNet pages without one | 132 | 262 | 125 | 125 |
| ParseBench 1 tables, development, 211 pages | 0.8347 | 0.8538 | 0.8622 | 0.8638 |

* On files of unseen authors the gain over the rules is small and sits in few files: 18 tables gained in 9 files and 1 lost, of 884. The margins gain 21 and lose 1.
* On the development half the judge gains 0.027 over the rules (95 % interval over pages 0.010 to 0.047). Against the margins it is 0.002 worse (0.011 worse to 0.007 better).
* On top of the margins there is nothing left to gain. Judge and margins differ in 34 of 1,248 tables; the judge is right in 15 of them and the margins in 19. A perfect choice between the two programs would reach 0.874 on the development half.
* **"No table here" has a price.** Without such pages in training the judge let nearly every false table of the network through. With them it turns down nearly every table that only the network sees, the real ones too: of the real ones in training files left out of the fit it took 12 %, for 3 % of the false ones on web pages; at half of the real ones it was 16 %.
* **Its certainty is no flag for a reviewer yet.** Over places with and without a table it was right in 87 % of the cases where it was at least 0.8 sure, and in 94 % at 0.95. On pages with a table alone it was right in 59 % at 0.8. Measured before the threshold of 0.7 was built in.
* Nothing measurable came from the answers of the network, its opinion on each word, counts of faults, and readings with an error put in.

**Without web files, and with drawn tables left to the rules.** The figures above are for a network that also learned from web files (q7-a). The earlier q4 learned from FinTabNet and made pages only. With it and the same margins the development half reaches 0.862 (0.029 over the rules, 95 % interval 0.010 to 0.050), but the web files looked at fall to 63.0 % and the pages the rules read right before to 81.0 %. Then only tables that the rules read without drawn lines were given to the reader:

| Tables read by q4, whole tables right | Rules | Margins everywhere | Margins, no drawn lines | Perfect choice there |
| --- | --- | --- | --- | --- |
| Web files looked at | 64.9 % | 63.0 % | 66.3 % | 66.4 % |
| Web files not looked at | 63.2 % | 65.1 % | 65.0 % | 65.0 % |
| Pages the rules read right before | 91.9 % | 81.0 % | 82.4 % | 91.9 % |

On files of unseen authors a perfect choice adds at most 0.1 points to that, so no judge can be worth it there. There is room on two sets. On the pages the rules read right before, nearly all of it is leaving the rules alone. On held-out annual reports a perfect choice has 0.040 of worth over the rules (0.899), and the judge gets 0.021 of it (0.007 to 0.037). On web files it gets 0.003 (0.002 worse to 0.008 better), and on the pages the rules read right before it loses 0.018. The gain stays with the kind of document the readers were trained on. The judge used here had seen web files; one fitted on licensed data alone was not made.

Limits of the comparison. The margins come from a state of `work/tables` that was not committed, of 12:07, whose rules also know contents lists better; on the development half those rules alone reach 0.8324. We have not checked on which pages the margins were set. The third check favours the rules, because its pages were chosen for being right. The pages with model regions (`--structure`) were not measured with this judge.

The code and the scripts are on the branch `work/judge` (`tools/train/judge/README.md`). That branch is not published, because its weights learned from web files whose license question is open. It becomes interesting again when a third reader joins that errs in other places than these two.

## Stability under small disturbances, 2026-12-28

Hypothesis: a wrong reading of a table hangs on one marginal decision and changes when the page is disturbed a little; a right one does not. 859 tagged tables of 430 web files, read by the rules and by a network that never saw web pages, once as they are and six times disturbed (words moved, lines left out, scaled, handed over in another order). `tools/train/judge/stability.py` on the branch `work/judge`, which is not published, repeats it.

* The difference in stability tells the better of the two readings with an area under the curve of 0.664 (0.590 to 0.734 when files are drawn again), against 0.623 for the stability of the rules alone and 0.524 for that of the network alone.
* Beside a judge that measures the page and had not seen these files it adds nothing: 0.898 without, 0.895 with stability, on 204 open places.
* A wrong reading is mostly wrong in a stable way. The words are where they are, and the same mistake is made again.

## Sums that prove a table, 2026-12-28

A total proves the amounts above it. This needs no model and no answer key, and it holds for a table nobody has seen. `crates/librarian-core/src/layout/sums.rs` looks for such sums in every table; section 6.1 of `docs/PARSING_FOUNDATION.md` has the rule and the measurement, `tools/bench/sums.py` repeats it.

* On 2,108 tables of annual reports 62.5 % of the amounts are proved. With all digits drawn at random 0.09 % are.
* The first version reported 32 broken sums in 14 of these tables. Nearly all were false: costs written with the other sign, a comma taken for a decimal sign, years taken for amounts. The present version reports 5 in 3 tables. In all of them the printed amounts really do not add up.
* The strongest evidence is a crossing: the sum of a column and the sum of a row fail, and both ask for the same value in the cell where they meet. On 597 files from the web this found one table, the accounts of an association with a wrong total.
* Not yet used: choosing between two readings of a scan by their sums, and between two structures of a table.

## Blackened and covered text, 2026-12-28

The rule for painted boxes and for the text behind them comes from the branch `claude/determined-tesla-dpbywq` (8512334, ddea220, 47a9372). Added here: bars drawn with the strokes of a pen, and regions that the layout model takes for pictures although they hold only such bars. An indictment from the web, a scan with names blackened by hand, showed both faults: the bars were left out of the Markdown, so that a sentence read as if nothing were missing.

* Of 598 files from the web, read without OCR, the program sets aside 292 covered words and marks on 18 pages of 15 files. Each was looked up on a drawing of its page at four times the size. In 146 places nothing stands, in 137 another word that is read. The other nine are the words of one title whose lower edge shows under the box. Most covered words are an earlier text under a new one. On one data sheet a dealer had painted over the name and address of the maker.
* Of 74 scanned files, read with local OCR, four got a mark. Three have passages blackened by a pen or a box. In the fourth, a newsletter, three dark edges of a photograph were taken for bars. A first remedy, light paper around the bar, kept these three and lost a real one, because text stood close below it. Now the ink of a bar has to end with it. That removes the three and keeps the 24 marks on the other scans.
* Not solved: a pen that leaves parts of the letters visible. On one of the three scans two such places are still read as letters.

Joining this with the rule for labels painted twice (`parse/halo.rs`) showed six faults, all repaired:

* PDFium leaves out a letter that equals one of the last seven and stands in the same place. "2020" printed on a box over "2019" was read as "20" with the rule for boxes and as "201920" without it. The new text is now moved by a tenth of its size while the letters are read. Eight made files with years, amounts and a drawn bar come out right.
* Where letters are printed on others and no box lies between them, both can be seen and neither can be read. The ninth made file is such a page ("2020" over "2019" gives "201920"). Such pages are reported for review: 254 pages in 9 of the 598 files, 236 of them in one damaged file.
* A box can be cut off by a clipping path, and then hides nothing. On two pages of a United Nations report visible letters were set aside ("information" became "i formation"). The place must now have the colour of the box.
* A drawing under an annotation was read as a chart after its labels had been set aside: four slices of 25 percent without names. It is left out.
* A letter that the new text prints again was taken for the second letter of a ligature ("offfset").
* A minus sign has so few pixels that they prove nothing, and "-4.4%" in one chart became "4.4%". Fewer than 12 pixels no longer set a word aside, unless another word stands in its place.

Not solved: a dash under a box can stay behind when the words beside it are set aside (seen on two pages of the benchmarks).

Two rules find a text that is printed twice. `covers::repeated` compares whole words and also finds copies that are shifted; `halo` compares letters and also finds the copy in which the first letter is missing. On the 598 files 2,985 doubled words remain with `halo` alone, 2,039 with `repeated` alone and 2,038 with both. Both are kept.

A redaction annotation that was never applied still stops the parse. The branch had read such files and reported the count; the refusal stands, because the text under the mark is meant to be secret.

## Two checks for covered text, 2026-12-29

The main branch checks the order of paint (`parse/paint.rs`): it takes a text object, or the shapes painted over it later, from the page and compares the drawings. Ours (`parse/covers.rs`) compares the colours that the page shows with the box and the word. `parse` and the fast pipeline now use both. A word that either check finds is left out of the Markdown, stays in the record as covered, and its page goes to review. Studio, and jobs of the editorial and the archival pipeline, stop as before.

Words found on 7,003 native files of the benchmarks and the web and on 598 further files from the web, without OCR. ParseBench 1 and 2 share pages, so some words count twice.

| Found by | Open half | Held half |
| --- | --- | --- |
| both | 543 | 282 |
| only the colours | 2,926 | 120 |
| only the order of paint | 308 | 136 |
| of these, left in the text | 80 | 3 |

Why the order of paint misses what the colours find:

| Kind | Open half | Held half |
| --- | --- | --- |
| The check is not completed on the page | 2,694 | 77 |
| The text is inside a form object | 153 | 4 |
| The shape covers only a part of the text object, for example half a line | 32 | 4 |
| The cover is an annotation, a picture or inside a form object | 43 | 31 |
| Enclosed, but not confirmed | 4 | 4 |

* Neither check replaces the other. In samples of the open pages nearly all words that only the order of paint finds could not be seen: old labels under new bars, old text under a new panel.
* One kind was wrong. Some programs draw letters once more as filled shapes over the live text. The text is then hidden exactly, and the reader still sees the words. Such a word stays, and the page goes to review: the outline of the hidden letters must lie on edges that the page shows, and no word may be read there. Examples are page 17 of the Digital News Report 2022 and the page number of page 85 of the Solvay report.
* The check stops at 96 windows, 24 million pixels or 8 million pairs of a page. It is not completed on 59 open and 78 held pages. On these the colours decide alone. 2,600 of the 2,694 words are on pages 50, 52, 53 and 57 of `pymupdf/0095-test_3594.pdf`, a file to use when the limits are looked at again.
* The time does not change measurably: 68 files took 34.7 seconds of processor time without the second check and 36.0 with it, with 1 to 6 seconds between equal runs.

The main branch also refused a whole file when one page cannot be opened. `parse` still reads the other pages and reports the damaged one.

## The joined programs, 2026-12-29

| Commit | What it brings |
| --- | --- |
| aa16fbc | The rules for covered text and for text printed twice, joined |
| 7c3f2c9 | The readers and models that worked on a file, in the JSON summary |
| 2b26e09 | Trees for bold and italic type on scans, fitted to pages made for the purpose |
| f6d550f | main at c6e25c0: tables beside each other, the order of paint, titles from bookmarks, the memory of the reader |
| 9984e73 | main at e57c151: `studio check` compares an offline copy with an approved inventory |
| 88d77a9 | main at 1b702e4: grouped rules of tables, comparison of printed pages; electronic invoices; covered text |
| 8eac9ac | The text line (0998569): formulas, fonts without names, scripts, paragraphs |
| fa700c1 | main at 0d55e30: tables with rows on two lines, amounts in percent, checks of totals; digital signatures and earlier states of a file |
| 0591b7a | main at 7ebaed9: labelled fields, letters beside measurements, memory limits, underlined financial schedules; totals that their sum proves; the order of an invoice |
| 01f1574 | The figures line (03c9257): running heads and feet, text over photographs, boxes, doubtful digits settled by sums |
| 0584989 | The tables line (ffa40d0): rules for tables that the text shows |
| bfcca05 | The schema line (c29c7cd): receipts, check digits, columns over several pages |
| ad1fb56 | main at f00eadb: identifiers at line ends, heading levels, rejected OCR strips |
| 3c25277 | Repairs of the joined state; the first of these steps after 0591b7a that was published |
| The two commits after ea39900 | main at d152461: labels with aligned amounts, interleaved OCR columns, stacked labels |

* aa16fbc on opendataloader-bench with OCR and models, for reading order, tables and headings: 0.927, 0.971 and 0.906 on the open half, 0.904, 0.729 and 0.813 on the held half. Of 121 web files 116 were parsed, 4 need a password and one passed the limit of 180 seconds. There was no crash and no failure of the word accounting. The slow file is `pypdf/0052-issue-604.pdf`. Alone it takes 169 to 180 seconds of processor time, and 159 to 170 with dd5625a, so nothing became slower.
* 7c3f2c9 changes none of the 7,003 native files. 2b26e09 changes 123, and in all of them only pages whose text comes from an old OCR layer.
* Fault left by 2b26e09: on such scans a line whose bold type is judged differently starts a new paragraph. In the 41 changed files of ParseBench 1 there are 863 paragraphs instead of 814. Four of eight pages looked at have a break inside a sentence.
* A line took its type size from all of its words. The size of a word that OCR read from a picture is the height of its ink, so that a logo beside a label made the label a heading. Now the words of the file alone set the size and the base line where a line has both.
* 8eac9ac, fa700c1 and 0591b7a have the same totals on opendataloader-bench: 0.928, 0.971 and 0.909 on the open half, 0.905, 0.729 and 0.814 on the held half. 3c25277: 0.928, 0.960 and 0.917 open, 0.906, 0.732 and 0.807 held. The open tables fall on one page, 01030000000117. A heading line whose words stand an ordinary blank apart is no longer divided there. The old rule was right in 37 of 168 cases on labelled pages.
* The held headings of that benchmark fall by 0.0078 on one page. A picture now counts only as far as its clipping window shows it. The same rule raises the open headings by 0.0062 and the order of the text on both halves of ParseBench. It stays.
* From 0591b7a to 3c25277 the tables of ParseBench rise on both halves: 0.831 to 0.840 open and 0.730 to 0.740 held for GriTS, 0.806 to 0.820 and 0.712 to 0.732 for ParseBench 2.
* **Open until measured again:** the order of the text on the held half falls from 0.6173 to 0.6131 in 3c25277, in ParseBench 2 from 0.6124 to 0.6113. The step is the tables line. One rule in it explains the whole fall: lines of words on the same columns were read as a table (9ae7f39). On ParseBench the gain on the open half came from one page, and every held total that moved was better without the rule. Its author had measured it on labelled web pages: of 31 new blocks on 290 pages 30 lie in a table, and on 945 pages without tables it found 3. So the evidence is divided. ea39900 removes it.
* 0591b7a lost visible words. Text that is painted twice was set aside, and in some files nothing else covered it: 145 words in 17 files of the open half of ParseBench 2, 133 of them with digits. In 3c25277 every word set aside has its other copy.
* The first tree with the reader of contents failed to lay out six of the 7,003 native files. Pieces were sorted with a tolerance, which is no order, and the sort of the standard library then stops the program. The pages were laid out from their words alone, so no crash was reported. Every round now counts such pages, and the number must be 0.
* The joined tables line refused one report whole. A line added to the last row ended inside the box of the table, its words were not marked as taken, and the picture around it read one of them again. The word count found it.
* Each step of main at d152461 and at 7ebaed9 was switched off in turn on 2,256 table pages. Seven change no page. Labels with aligned amounts and tiled dividers raise the open half and leave the held half alone. The rule for facing table borders (2001647) changes 4 pages. Without it the held half has GriTS .7502 instead of .7498 and ParseBench 2 .7422 instead of .7416, the open half .8467 instead of .8443. Only the held financial tables lose, .7408 instead of .7411. Both open pages had got worse: a rate table fell into blocks of figures without their row labels, and two tables lost their head. A version that asked for names in the first column of the right block repaired the open pages and not the held half. The rule is taken back.
* Checks of totals on the same layouts, 3,601 tables open and 3,448 held. 88d77a9: 164 checks open, 111 of them balanced; 50 and 18 held. fa700c1, where a check needs labels that tell the rows: 103 and 90, 25 and 11. 0591b7a, where a sum that is right in two or more columns counts as proof and a wrong one never as a finding: 118 and 105, 29 and 15. Reports of a wrong total: 35, 13, 13 open and 24, 14, 14 held.

## Pictures of a single line, 2026-12-28

Many brochures and data sheets print their titles as slim pictures. Pictures lower than 60 points were not read. Now those 5 to 60 points high and at least twice as wide are read by local OCR.

## Lists of contents, 2026-12-28

A printed list of contents was read as a table on 16 of 35 pages, as paragraphs on 13, as a list on 5 and as a caption on 1 (597 files from the web). `layout/contents.rs` reads the entries before tables and pictures are sought: the title with its wrapped lines, the page, and the level.

* On the 597 files it finds 910 entries in 29 files. No other file changes, and no word is lost or read twice. A menu and a questionnaire with dotted lines are left alone.
* Hypothesis: the list can stand in for bookmarks that a file lacks. Tested on 12 files that have both, with the bookmarks hidden. The headings found rise from 0.697 to 0.704 of the bookmarks. If the level is taken from the list too, the order of levels agrees with the bookmarks in 0.808 of the pairs instead of 0.914. So the list names headings, and their type gives the level.
* The larger gain is on the pages themselves: headings broken over two lines are joined, and lines of the list are no longer headings.

## Electronic invoices, 2026-12-29

Factur-X and ZUGFeRD files hold the same invoice twice: as a page for people and as XML for programs. Nothing forces the two to agree, and a reader of one does not see the other. The parser now reads the XML, finds each value on the page and reports differences. It also reads the pure XML invoices (XRechnung, Peppol), which nobody can read without a viewer. Section 3.6 of `docs/PARSING_FOUNDATION.md` has the rules.

* **The reader, against an outside set.** The crate `factur-x` 0.3.1 has 250 invoices, each in both forms of the standard. Read from the two forms, 10,333 of 10,376 values are the same. The other 43 are due dates that the UBL credit notes do not state.
* **First version of the comparison.** It asked whether each value of the data is on a page. No false finding on 250 made pages, but it missed 165 of 250 changed values: a total is usually printed twice, and the right one hid the wrong one.
* **The other direction** closes the gap: an amount printed in the column of the amounts that the data do not have. With it 233 of 250 were found, and 249 after amounts in the row of a line were included.
* **Fresh check.** `tools/bench/invoices.py`, written afterwards, with its own reader, other formats and other changes: 250 of 250 changed values reported, no finding on 500 right pages. Half of these also print amounts with tax, a rebate, a telephone number and a reference.
* **Limits.** The pages are made ones, with five national notations and three layouts, and none has a bank account. The one real sample at hand, of the French forum FNFE-MPE, is reported as in agreement. Discounts printed in the column of the amounts and absent from the data would be reported.
* In the XML files the letter count found one fault of the reader, a name of a tax scheme that was read and not written. It is repaired; all 500 files are accounted for.

## Weights that wait, 2026-12-29

Three trained files are finished and not part of the program: the table reader and the reading judge, which learned from tagged PDF files of the open web, and the sorter of documents, which learned from the file names of such files. Whether weights made from them may be shipped is a question for the owner. Until it is answered they stay local, and each push is checked for them. An earlier state of the table reader is in the public history, inside two patch files of the archive (commit 84e4e6d). It was decided to leave that history alone. In their place we make files of a known origin. The trees for bold and italic type are done (`tools/train/faces`). The table reader is being built again from FinTabNet and made pages.
## Misread amounts on scans, 2026-12-28

Printed pages of annual reports were drawn, worn and read, so every misreading is known. Of 396 misread amounts in the first set 60 percent were a wrong mark, not a wrong digit: a comma read as a point, or a dollar sign read as a digit.

* **Marks first.** A faint comma follows the commas in its line and its column, if the reader gave the comma some share at that place. A dollar sign is told from a digit by its height and by the signs above and below it.
* **Then digits.** The reader keeps the second likeliest digit. A sum that fails, but holds in the other columns, is a check digit for the reading.
* **A rule that was wrong.** The first version took the mark that the whole page uses. It harmed pages that print prices with three decimals beside grouped amounts. The mark now follows its neighbours.
* **Result on fresh pages**, 146 of them, used once: 226 misread amounts of 5,806 become 158 of 5,843. Marks fall from 137 to 74, dollar signs from 21 to 12, digits stay (64, 66). Of 12,599 numbers 81 are repaired and none is harmed. Three sets together: 253 repaired, 1 harmed of 34,927.
* **What a sum cannot show.** 35 of the 36 amounts that are proved and still wrong stand on one page, where every comma was read as a point. The sums hold there. A number with two points, such as `1.418.922`, now gives such a page away. That rule came after the measurement.

## Documents of many pages, 2026-12-28

ParseBench and opendataloader-bench consist of single pages. Neither shows a fault that appears only when a document has more. Reading 598 files of the open web, among them contracts, rules of associations, annual reports and manuals, showed these:

* **Sentences cut in two.** 1,817 places in 39,184 paragraphs. The rule for the step between lines took the step of the whole document. Now a sentence that runs on over full lines proves the step of its own passage. Together with the page breaks below, 384 places are left. Some of these are right as they are, such as a web address below a sentence.
* **Heads and feet.** A line that comes back at the same place on neighbouring pages is a head or foot, whatever its height on the page. 2,843 more lines of 598 files are taken out of the text. 25 of 25 drawn at random were right.
* **Clauses.** "14.2" at the start of a line opens a clause if 14.1 or 14.3 opens another. In 394 files 1,199 clauses open a block and 8 are stuck in a paragraph.
* **Titles in two lines.** "ARTICLE 14." and the title under it are one heading, in any language, if the document counts further with the same word.
* **A logo on every page** was given on every page, and it cut the sentence that ran over the page break. It is given once now. 1,613 of 3,716 pictures in these files come back at the same place.
* **A statement in two tables.** The file of a quarterly report declares one income statement as two tables. A second table without column names, with its figures ending at the same edges, continues the first.
* **Drawings and their windows.** A photograph is often larger than the part that shows. The box of a picture is now the visible part. The boxes change on more than 140 pages of the web files.
* **Type over photographs.** The smaller boxes brought out another fault: titles on cover photographs were taken for labels inside the picture. Titles and sentences over a photograph are text of the page now, and the small labels of a map stay with it.

## Electronic invoices: an examination from outside, 2026-12-29

A colleague examined the invoice reader on a real municipal invoice that it had never seen (`review/independent-invoice-examination/REPORT.md` on the branch `codex/independent-invoice-examination-20261228`, commit 9bd3e67). The report finds six faults, each shown by an experiment that can be repeated. All six are right. They explain why "250 of 250 changes found" said less than it seemed to: the made changes were changes of digits, and the faults lay in names, dates and labels, which nobody had changed.

* **The program looked for values and not for what the page calls them.** Tax and total could change places without a finding, and the date of issue was placed on the first day of the service period, three days from the date that the page prints. The words before an amount on its row now say which total it is, and those before a date whether it is the date of the invoice. The two ends of a period are no longer taken for a date of issue.
* **Codes counted as amounts.** A changed total of 380.00 passed because 380 is the code for "invoice". Elements whose names end in Code, ID, Date or Number are no longer amounts.
* **Whole numbers, and amounts a little to the side,** were not compared. An amount with a label no longer needs a neighbour above or below it, nor two decimals if it has a sign of a currency.
* **Names, tax numbers and addresses** were placed and not compared. Now a party is reported if none of the longer words of its name is on a page, an address if none of its lines is, and a tax number if the page has another one of the same form.
* **Files that only the catalog names** (`/AF`, allowed in PDF/A-3) were not found, because PDFium lists the name tree only. They are read from the bytes of the file.
* **The totals of the page as a table** were split at the blank of `1 234,00`. That belongs to the reader of tables and is worked on there.

`tools/bench/invoices.py tamper` makes these experiments on the 250 outside invoices, with one fault for each and once with harmless differences: a service period three days after the date of issue, a name in capitals, a charge for late payment and an order date. The faults were written after the repair had been designed, so this is a check of the repair and no blind test.

| | Before | Now |
| --- | --- | --- |
| 250 pages with one fault: the fault is named | 25 | 247 |
| 250 pages with harmless differences: a finding | 0 | 0 |
| 250 right pages, and 250 with further amounts: a finding | 0 | 0 |
| 250 pages with one changed value: reported | 250 | 250 |
| A second made set (500 right, 250 changed, own generator): finding, reported | 0, 250 | 0, 250 |

The three faults that were missed moved the seller to another street of another city, but the data name the same city for seller and buyer, so one line of the address was still on the page. The 25 that were named before are totals of 380.00 on credit notes and corrections, whose codes are 381 and 384. On the five invoices with the code 380 the same total passed, as the report says.

## In progress

| Workstream | Idea | Local branch |
| --- | --- | --- |
| Charts | Read the values from the geometry of the drawing: calibrate the axes from the tick labels, invert the marks. No model | `work/charts` |
| Tables | A small network over native words, trained on FinTabNet.c, PubTables-1M and rendered HTML; sparse tables; printed totals as proof of a structure | `work/tables` |
| Layout | PP-DocLayoutV4 fused with native words, then a pixel-free student network | `work/layout` |
| Text | Fonts without a character map solved as a substitution cipher by voting | `work/text` |
| Forms | A form model from words, drawn boxes and widgets, in Markdown and JSON | `work/forms` |

## Ideas not started

* **Descriptions of figures** from the tags of tagged PDFs.
* **Text objects as evidence.** Words drawn by one text command usually share a cell. A feature for the table network.
* **Heading levels** from the whole document at once, instead of page by page.
* **A judge between readings.** MiniCPM-OCR-Jev (2B, Apache-2.0) scores how likely a reading of a region is to be correct. First measure the ceiling with `tools/bench/rivals.py` and `tools/bench/oracle.py`.
* **Schemas by pointing.** A decision model chooses, for each field of a schema, among the exact values found in the document. Nothing is generated, so nothing is invented. Candidates: Laya (149M encoder, Apache-2.0), TinyJev 0.6B (MIT).
* **A router on page geometry**, only if the ceiling measurement shows that one engine per page is worth it.
* **Heads learned from corrections.** One small frozen encoder with a head of about 1 MB for each question, fitted locally in seconds from the values an owner corrects.

## Survey of small models, 2026-12-27

Sizes and licences are those of the model pages. Accuracy claims of the vendors are not repeated here, because none has been checked on our task.

| Model | Size | Licence | Possible use | State |
| --- | --- | --- | --- | --- |
| PP-LCNet_x0_25_textline_ori | 1.0 MB, ONNX | Apache-2.0 | Upside-down lines | Low priority. The direction of a page is already decided by reading up to five lines both ways |
| Magika standard v3.3 | 0.8 MB | Apache-2.0 | File type from bytes, 214 types | Not tested |
| DocumentFigureClassifier v2.5 | 17 MB, ONNX | MIT | Figure kind, 26 classes, among them line, bar, pie, scatter and box charts | For charts that are pictures |
| PP-LCNet_x1_0_table_cls | 6.8 MB, ONNX | Apache-2.0 | Ruled or unruled table | Native lines already say this; for scans only |
| image-script-identification | 3.7 MB, ONNX | Apache-2.0 | Script of a scan without Tesseract | Not tested; the page has no description |
| potion-base-2M | 7.6 MB | MIT | Static word embeddings for schema keys and captions | With the schema work |
| Laya multilingual | 322M parameters | Apache-2.0 | One-pass choice among options | With the schema work |
| TinyJev 0.6B | 1.2 GB | MIT | The same | With the schema work |
| MiniCPM-OCR-Jev | 2B parameters, 4.4 GB | Apache-2.0 | Judge between readings of a region | After the ceiling measurement |

## Charts: a zero and a missing value, 2026-12-28

The question and the first case come from the parallel work on raster charts: `origin/gutenberg/raster-charts` at e0b3a01, case_03 of `tools/bench/raster_charts/generate_cases.py`. One department produced zero units in the second quarter, the other has no figure for the third. The chart reader returned nothing for both. The diagnosis sent with it was right: a printed zero was accepted only where at least three other bars carried numbers that agreed.

`tools/bench/chart_zero.py` repeats the case with five programs, five forms of bar chart, value labels on and off, and zero, missing or both. It adds pages where the zero is drawn as a stroke, printed, both or neither, and decoys: pages with a 0 that means something else. The expected state of every value is worked out by the script.

The supposition to test was that a zero is drawn as a bar of no height, so that no number is needed to tell it from a missing value.

* It holds for matplotlib and LibreOffice. Both write a flat rectangle, and the reader already took it as 0.
* It fails for ECharts, Vega and Plotly. They draw the flat bar, but Chrome leaves an empty rectangle out of the PDF that it prints. Without a printed number the file is the same for a zero and for a missing value. The cell stays empty, and the JSON says `zero_or_missing`.

| Pages | Values | Before | After |
| --- | --- | --- | --- |
| Zero as stroke or printed 0 | 20 zeros | 8 read | 20 read |
| Decoys | 10 missing values | 1 read as zero | none read as zero |
| Decoys | 5 zeros | 3 read | 4 read |
| ECharts, with labels | 10 zeros | 8 read | 10 read |
| matplotlib, LibreOffice | 40 zeros, 40 missing | all right | all right |

The invented zero was a category called "0". The zero that is still lost stands above a table of the same data, whose rows are taken into the names of the categories.

The first version of the rule cost two pages of the development half: two zeros read from a false axis counted as evidence for that axis. A lone printed zero is now ignored where the numbers at the bars contradict the axis.

## Charts: how far measured values are off, 2026-12-28

`tools/bench/chart_labels.py` compares the values of a chart with the reference tables of ParseBench 2, development half, where the reference says that the page prints the numbers. It does so twice: as the page is, and with the printed numbers hidden, so that every value has to be measured.

| Share off by more than 2 % and the rounding of the label | As the page is | Numbers hidden |
| --- | --- | --- |
| Printed values | 1.0 % of 2,428 | |
| Measured values | 10.7 % of 460, in 25 charts | 5.1 % of 1,996, in 97 charts |
| of these, bars | 5 of 144 | 10 of 1,100 |
| of these, lines | 41 of 300 | 41 of 457 |
| of these, pies | 2 of 4 | 4 of 33 |
| of these, stacked bars | 1 of 12 | 46 of 398 |

The goal for the first column was well under 10 %. It is not met. 41 of the 49 values are points of lines on two pages of one report, the Digital News Report 2022, pages 11 and 24.

Open question: on these two pages every measured point lies on a whole number to 0.001, for example 21, 57, 62 and 64, where the reference has 22, 59, 64 and 66. The report gives whole per cent. From this I infer that the reference values were read by eye where the page prints none. There is no original data here to decide it, so the values count as differences.

The same check shows a fault of the reader. In 9 of the 14 charts with measured lines in this report the points lie on whole numbers. In the other 5 all points of a chart miss them by nearly the same amount, between 0.10 and 0.46. No tick marks or grid lines were recognised in any of the 14. In the 9 charts the numbers printed at both ends of the lines fixed the axis. In the 5 charts there are none or only two such numbers, so the axis rests on the middle of its labels, which is not the exact place of the value.

One check does not depend on a reference: page 23 of the 10-K report of Apple shows a chart and the table of the same data. The largest difference of 18 measured values is 0.7 on an axis that ends at 300.

**Values that nobody printed.** Smoothed and dashed lines have points between the years. The reader named them as half-years and quarters and gave them values. Now steps finer than the printed ones are used only where the points lie on them. 11 pages of the development half change: Digital News Report 2022, pages 11 and 24; World Inequality Report 2026, pages 23, 43, 105, 106, 107, 108 and 110; `pdf_f270146f8ca7`, page 25; Trade and Development Report 2023, page 22. Three pages keep steps between the printed ones, and their points or bars were checked to lie on them.

**A rule that was taken out again.** A printed number far from the length of its bar was to empty the value. The rule came from one synthetic chart, whose number was cut in two in the file. It took correct numbers from two pages of the development half. Joining the two parts of the number solves the case.

**Known faults.** On page 63 of the Digital News Report, bars drawn over each other are read as a stack, so that 66.7 and 16.7 stand where the page prints 50. On the same page the lines for devices carry names from the legend of the chart beside it. Both charts were read that way before these changes too.

**Wrong output that looks right.** Three pages of the development half are known to give a table that is wrong, and nothing in it tells the reader so. The mark `~` says only that a value was measured.

* SIA State of the Industry Report 2024, page 23: the file paints one line twice. The table shows it as two series, one with the title of the chart as its name and one without a name, and their values differ by less than 1.
* Digital News Report 2022, page 27: in four rows of the chart by country the last two parts of the bar are missing. A fifth column without a name holds a measured value instead, such as ~93.00% for the Czech Republic, where the page prints 6 and 4.
* Activate Technology & Media Outlook 2026, page 25: a small ring gets the names "CONSU" and "(H91", which are parts of words printed near it.

They were found by comparing the 18 pages whose tables score lower than before. Pages that were wrong before and after were not looked for in this way.

**Lost against the reader before.** E-Government Survey 2024, page 86: the column for Africa is missing from the table. Its name and values stand as loose text above it. Monthly Treasury Statement June 2025, page 6: the names of the months are missing from one of the charts. VPEG6 Information Memorandum, page 20: two line charts were read and are not found any more. Their grid is drawn cell by cell, and each cell is taken for a plotting area of its own. The page gives the labels as text. Of 1,139 pages that are not in ParseBench 17 have an axis that is cut up like this, and 13 of these are tables or tax forms. The cells must therefore not simply be joined.

## Charts in pictures: a correction, 2026-12-28

A first report said that a JPEG picture keeps about 14 % of the points of a chart. That was an error of the measurement of the picture, not a limit of JPEG. A picture counted as free of loss when nine out of ten similar neighbouring pixels were exactly equal. White paper meets that in a JPEG file as well, so the noise around every edge was read as drawing. The test now compares faint differences between neighbouring pixels with strong ones.

64 synthetic charts, 1,090 values, 150 dots per inch, with the words of the file in place of OCR:

| Picture | Values found | Values right among those written |
| --- | --- | --- |
| Without loss | 85.1 % | 76.3 % |
| JPEG, quality 75 | 72.7 % | 67.5 % |

One value in three wrong is too many. The reader of pictures is not part of the program.

## Digital signatures, 2026-12-29

A signed PDF that is changed later still opens as signed, because the change is appended. Most readers of documents show the changed page and say nothing. The parser now checks the signatures and compares the pages at the time of signing with those of today (section 3.7 of the parsing document).

* **Real files.** Of 54 files with the marks of a signature, mostly found on the web by chance, 40 list one in their form. In 17 of them something was appended after a signature, mostly certificates for later checks or another signature. In two a page had really changed: the title of a signed permit form had been replaced by another one, and a registration number had been stamped on an agenda. We looked at both.
* **Made changes.** One changed byte: 38 of 38 found. A sentence added after signing: the right page in 37 of 37.
* **A fault found by the check.** The first version saw no signatures in half of the files. The reader of the pages takes form fields off the open document, and the signatures were read after that. They are now read from the file opened anew.
* **Not done.** Who the signer is. That needs lists of trusted issuers and of revoked certificates, which change daily.


## What a file still says, 2026-12-29

Many programs save a change by appending it, so that the old page stays in the file. Whoever gets such a file can read what stood there before. The parser now opens the earlier states and names the words that are no longer shown (section 3.8 of the parsing document).

* **It happens.** Of 598 files from the web 171 have more than one state, and 14 have an earlier state with other words. In a price list "valid until 31.12.2020" became "available upon request". In a notice to the press 25.0 million users became 26.5 million. On one page an "11" became a "10".
* **Check.** 185 of 189 states have the same changed pages as `pdftotext` finds. The first version saw no changes in form fields and notes. The page is now flattened before its words are read.
* **Limits.** Words are compared and pictures are not. A file that was written anew keeps nothing.
## Drawn boxes, 2026-12-29

A flow chart, a slide with cards or a form with framed parts was read line by line across its boxes. A drawn box is now a container: what stands in it is laid out for itself and read in one piece (`layout/panels.rs`).

The difficulty is what is no container. A grid of a table is made of boxes too. A tinted row of a table is a box, and so is the grey behind a paragraph, whose last word may stand outside. A box therefore counts only if no line and no table row runs across its edge, and a form field with its label on the left belongs to the label.

* **Reach.** 28 of 5,470 pages of our 598 web files change. We compared 16 of them with the image of the page and read the text of ten more. The reading is clearly better on organization charts, flow charts, slides and cards, for example a letter that shows sample tables with a note beside each: the table now follows its heading. It is worse on one page, where a heading in two languages is merged.
* **Benchmarks.** opendataloader-bench without OCR does not change in any of the three values on either half. It has few such pages. This is a gain that no benchmark of ours shows.
* **Blocks side by side** are now read from the left, also when one of them ends a little higher than the other.
