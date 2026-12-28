# Where net.bin, slants.bin and strokes.bin come from

Asked for by Root on 28 December 2026. This note holds text only. It adds no weights and no documents. It extends the artifact register in [wip-inventory.md](wip-inventory.md).

**Later on 28 December: `slants.bin` and `strokes.bin` have been replaced.** The two files in the source tree are now fitted only to pages made with openly licensed typefaces and with text of this repository. The scripts, the versions of the typefaces, the seeds and the list of pages are in [tools/train/faces](../../tools/train/faces/README.md). They can be shipped: nothing of another person's document went into them.

| File | Bytes, SHA-256, Git blob |
| --- | --- |
| `slants.bin` | 75,294<br>`60d2bea694b8621ad28b3eb2d815a7fc391b72b78929b93256c4e3bae06278ab`<br>`9404ded64301c667c2459e24035a2a149f973eab` |
| `strokes.bin` | 87,111<br>`4575b77e7acfacacfd13cdd6367ce833a2aae31738fcb2bbe5df3dfc39b1ab04`<br>`229e0dac601faf8fae05ba442072c3e4b41fa755` |

The rest of this note describes the files that stood there before, for those who still carry them.

## Answer

| | `net.bin` | `slants.bin` | `strokes.bin` |
| --- | --- | --- | --- |
| Purpose | Reads tables from words and lines | Italic type on scans | Bold type on scans |
| Training inputs known exactly | **Yes, to the file**, with a gap of two pages | **No** | **No** |
| Permission to distribute the weights on file | **No** | **No** | **No** |
| The build can omit it | **Yes, as it is.** An empty file is enough | **Yes, with a change of six lines** | **The same change** |
| In this branch today | No. Only inside two archive patches | Yes | Yes |
| On `main` at `67d0ce1` | No | No | No |

**Do not put an empty placeholder in place of the two tree files.** A file with no trees compiles and runs, and then every word on a scan is marked bold and italic. See below.

## The files

| File | Bytes, SHA-256, Git blob | Where |
| --- | --- | --- |
| `crates/librarian-core/src/layout/reader/net.bin` | 1,201,446<br>`5ade746dd675137f768516f1e23ca42418086b1c81530a4b3f07ff97287df412`<br>`1ad74b42e974e41f469789711e0b09070a2c6e62` | In `review/frontier/wip/tables.patch` and `judge.patch` since `84e4e6d`. Not in the source tree of any published commit |
| `crates/librarian-core/src/layout/trees/slants.bin` | 75,244<br>`1eda12c6c2df296d0d86a861a329b70b696902841b79e8cfdd513c2c43f2e882`<br>`d76c8b49a9f8410e8953dcf63a542a0d0a581d19` | Added by `262fd66`, 27 December, 08:27 UTC. In this branch and in `claude/determined-tesla-dpbywq` |
| `crates/librarian-core/src/layout/trees/strokes.bin` | 67,324<br>`0c2937c5f0fed9205234fedc00c654ec2cf82b8946240962db187dec9c07b9af`<br>`76ed3858baba17f1da17600d013ab571b66e6de7` | The same |

## net.bin

A network of 600,711 numbers, made in this project. `export.py` wrote it from step 1,000 of training run q6. The scripts are in `tools/train/tables/` inside `tables.patch`.

### Training inputs

It was trained in four runs, each starting from the one before. q3 started from random numbers, so no foreign weights are in it.

| Run | Steps used | Shares of the draws |
| --- | --- | --- |
| q3 | 1,500 | FinTabNet 100 % |
| q4 | 2,500 | FinTabNet 45 %, the first 1,439 pages of p1 55 % |
| q5 | 250 | FinTabNet 35 %, p1 65 % |
| q6 | 1,000 | FinTabNet 15 %, p1 15 %, p2 25 %, web files 45 % |

| Set | Pages in training | What it is |
| --- | --- | --- |
| FinTabNet | 8,086 of 113 companies, 447 yearly reports | Single pages of annual reports, fetched from the mirror `Leon1207/FinTabNet` on Hugging Face (`fetch_fintabnet.py`, 400 blocks, seed 7). Labels from FinTabNet.c |
| p1 | 2,898 | Pages made by `synth.py`, seeds 1000 to 1079, 40 pages each |
| p2 | 2,909 | The same, seeds 1080 to 1159 |
| Web files | 2,478 | PDF files whose authors tagged their tables, from CC-MAIN-2021-31-PDF-UNTRUNCATED. The labels are the authors' own tags |

[weights/net-inputs.txt](weights/net-inputs.txt) lists every page of FinTabNet, every web file and the seeds.

* **The list of FinTabNet pages is exact.** It comes from the training set of the following run, which has the same 8,086 pages and the same exclusion stamp.
* **The list of web files was made again for this note**, because the training set itself was deleted for lack of disk space. The rules of the script, applied to the stored labels, give 754 files with 2,480 usable pages. The log of the run says 2,478. The labels had been written anew in between, so up to a few pages may differ.
* **The origin inside the collection is recorded for 747 of the 754 files.** For the other seven only the hash is known. They came from Common Crawl.
* **The made pages contain foreign text.** `synth.py` takes tables and phrases from the annotations of FinTabNet.c and alters them. Only companies of the training part were used. The pages were printed with fonts installed on the machine.
* **One indirect input.** The network is given the tables that the rules of the parser find, as a hint. These rules use the older trees `cells.bin` and `tables.bin`, fitted to DocLayNet, FinTabNet and PubTables-v2.
* **No benchmark page was used by intention.** 113 companies and 46 web files that share text with a benchmark PDF were left out. `excluded.json`, SHA-256 `22b0dd62acd81de3d57203d61cf7b1a6e1380dd7209664f62e7d48fb627d46e4`, names the companies.

### Permissions on file

| Input | Recorded terms |
| --- | --- |
| FinTabNet, IBM | CDLA-Permissive-1.0, as `docs/THIRD_PARTY.md` states. The files were read from a mirror, whose own terms were not recorded |
| FinTabNet.c, Brandon Smock and colleagues | CDLA-Permissive-2.0, as `docs/THIRD_PARTY.md` states |
| Web files, 45 % of the draws of q6 | **None from their authors.** The collection is offered for research under the terms of use of Common Crawl. The documents belong to whoever wrote them |
| The weights themselves | **None.** No decision that they may be distributed is on file |

The licence texts themselves are not in the repository. The entry about `net.bin` in `docs/THIRD_PARTY.md` inside `tables.patch` names the web files. The entry inside `judge.patch` does not, and is wrong in that point.

### Can the build omit it?

Yes. This branch has no reader and builds without it.

In the archived code the file is included when the program is compiled, so it must exist, but it may be empty. `Net::read` then returns nothing and the parser uses its rules alone. I built `examples/relayout.rs` from the commit of `tables.patch` with the file and with an empty one in its place. Both laid out the 222 development pages of the ParseBench 2 part `tables` without an error. 117 pages came out differently, which shows that the network was really gone in the second.

## slants.bin and strokes.bin

Two sets of decision trees, 190 trees for italic and 170 for bold type. Each looks at 40 measures of a word in an image: width and density of the strokes, slant, size, and the same of its neighbours. They were made in the Tesla session, not in this one, and came here when its branch was joined.

### Training inputs

This is everything on file:

* `docs/PARSING_FOUNDATION.md`, section 7.11: "Bold and italic on scans were measured on 320 page images made from PDFs whose fonts are known. The images were blurred, darkened, thinned or given noise, as scanners and copiers do. The decision trees were fitted to 600 other pages. […] The trees in the program are fitted to both sets." That makes 920 page images.
* `docs/THIRD_PARTY.md`: the trees in that folder were fitted with LightGBM (MIT) to DocLayNet v1.2, FinTabNet with FinTabNet.c, and PubTables-v2. The sentence is older than these two files and was not changed when they were added.
* The same entry: "The scripts that fitted the trees are not in this repository."

**Not on file:** which PDF files the 920 images were made from, where these files came from, their terms, the script, its settings and its seeds. I read the commit, its documents and the present state of the Tesla branch. I did not ask that session. It was still running at 17:00 UTC on 28 December, so whoever leads it can still ask, and its machine may still hold the script and the list.

### Permissions on file

None that can be tied to these inputs. The three collections named in `docs/THIRD_PARTY.md` have permissive terms, but nothing shows that the 920 pages came from them.

### Can the build omit them?

Yes, with this change to `crates/librarian-core/src/layout/judge.rs`, and both files deleted:

```diff
-forest!(STROKES, "strokes.bin", FACE);
-forest!(SLANTS, "slants.bin", FACE);
@@
-pub fn bold(traits: &[f32; FACE]) -> f32 {
-    STROKES.total(traits)
+pub fn bold(_: &[f32; FACE]) -> f32 {
+    -1.0
@@
-pub fn italic(traits: &[f32; FACE]) -> f32 {
-    SLANTS.total(traits)
+pub fn italic(_: &[f32; FACE]) -> f32 {
+    -1.0
```

I built the program at `f87910a` in three forms and gave each the same 12 pages, printed from web PDFs to images of 200 dots per inch. They hold 5,087 words.

| Build | Words | Marked bold | Marked italic |
| --- | --- | --- | --- |
| With both files | 5,087 | 766 | 610 |
| Without them, with the change above | The same 5,087 | 0 | 0 |
| With two placeholders that hold no trees (`28 00 00 00`) | The same 5,087 | 4,928 | 4,928 |

* **What is lost:** bold and italic type on scans and on the image behind a hidden text layer. On 4 of the 12 pages the arrangement of the Markdown changed too, and 38 headings were marked instead of 48, because bold type helps to find headings. PDF files with real text are not touched: their type comes from the fonts.
* **Why the placeholder fails:** `trace` in `crates/librarian-native/src/parse/ink/weigh.rs` adds 0.4 to every answer. An answer of zero then counts as bold.
* **There is an older rule without weights.** Commit `ddc5758`, the parent of `262fd66`, has `crates/librarian-native/src/parse/ink/stroke.rs`. On its own test of 88 images it found 71 % of the bold words and was right in 86 % of its reports; for italic 94 % and 93 %. The trees were tested on another set of 320 images: 84 and 96 % for bold, 84 and 94 % for italic. The two tests cannot be compared directly.

## What would settle it

1. **`net.bin`:** nothing is needed for the release, which does not contain it. A later reader can go in only after a decision on weights trained on PDF files of the open web, or if it is trained without them.
2. **`slants.bin` and `strokes.bin`:** either the Tesla session names the PDF files and their terms, or the two are fitted again on pages printed with openly licensed fonts, with script and list in the repository. Until one of these is done, the change above lets a release go out without them.
