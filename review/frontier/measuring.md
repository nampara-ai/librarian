# Measuring without fooling oneself

Mistakes made on this branch between 27 and 29 December 2026, each of which gave a wrong number before it was found.

## The program

* **An old result under a new name.** `parse` keeps a result file that fits the source and the parser revision. Two builds with the same `PARSE_REVISION` that write to the same folder give the result of the first one twice. Use a new empty folder for each program.
* **A model that is not there.** The program does without the page layout model when the engine library has no folder `page-layout`, and says so only in the log. Several of our early figures were measured that way. Look at `model_calls` and `structure_pages` in the summary.
* **A page that was not read.** On an overloaded machine the reader of a scan can run out of time. The file is then read without OCR, and the log says "Degraded". One such file of 14 made a comparison of two versions come out the wrong way round. Search the log for it before comparing.
* **Switches that do not arrive.** PDF files are parsed in a worker process with a cleaned environment. A test switch in an environment variable has no effect there. Use a file or an example program.
* **The same document, already touched.** The reader of the pages takes notes and form fields off the open document. Whatever needs the file as it was must open it anew. The first check of digital signatures missed half of them for this reason.

## The build

* **Two trees, one build folder.** Cargo compares times, not contents. A second working tree that shares the build folder can be linked with objects of the first. Touch all sources when the tree changes.
* **Edits during a build.** The program may hold the old and the new state of two files. Build again before a measurement counts.

## The sets

* **Single pages.** ParseBench and opendataloader-bench consist almost wholly of single pages. Running heads, tables that go on, clause numbers and heading trees cannot be measured there. 394 of our web files have several pages and are used for that.
* **A rule that fits what it was made from.** Halves are separated before the first look: by the hash of the name for ParseBench, by the parity of the number for opendataloader-bench. The held half is read as a total only.
* **A baseline that is punished for a convention.** See "A check that measured a convention" in the log. Look at what the loser is punished for before a large gain is believed.
* **Making a test out of one's own assumptions.** A changed copy tests only the kinds of change that its author thought of. Real files found by chance are worth more, even when they are few.

## The machine

* **Priorities.** `nice` does not divide the processor between sessions when the kernel groups them (`autogroup`). A background job then takes as much as a build. The value in `/proc/self/autogroup` counts, not that of `nice`.
