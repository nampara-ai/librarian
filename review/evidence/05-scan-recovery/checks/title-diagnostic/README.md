# Native heading diagnostic

This development analysis reads saved Markdown, PDF word coordinates and layout blocks. It runs on CPU 8 in the analysis workspace. It makes no network calls and runs no PDF parser, OCR engine, inference runtime or training job. The bundled result contains aggregate counts and scores. The source documents, word dumps and labels remain in the analysis workspace.

## Scope and provenance

The script constructs the 100 odd-numbered identifiers from the 200-page OpenDataLoader benchmark. It retains the 79 single-page captures whose cached summary reports zero OCR pages. This operational definition of native input describes this run. Of those pages, 51 have reference headings, with 96 titles in total. The remaining 28 contribute to title precision. The benchmark excludes these 28 pages from MHS. All results here are development observations. The headings work used this split for diagnosis.

The source commit for Librarian was `903197c06ba38055b88f220b42950bb384ba4a96`. The candidate was the isolated heading reconciliation patch `heading4.patch`, SHA-256 `ece395dc3daf2f7c7c994315fc467e20c7a0a82b647bbb5fc1b51effde5a01ea`. Both cached replays used the core relayout example with plain Markdown and furniture enabled on the same captured inputs. The candidate predates the separate OCR heading experiment. A separate check of these 79 pages confirmed the elements retained identical text, word indices and block counts. This is why the coverage analysis can use the original cached blocks for both replays.

The benchmark checkout was `7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109`. Input fingerprints in `aggregate.json` hash concatenated binary SHA-256 digests of each file in ascending identifier order. The layout fingerprint includes the 100 eligibility records. The Markdown fingerprints include the 79 selected pages. The evaluator fingerprint covers `evaluator_heading_level.py` followed by `converter_markdown_table.py`.

## Reproduction

The script expects these paths relative to the supplied workspace root.

| Path | Contents |
| --- | --- |
| `od/src` | Benchmark evaluator modules |
| `od/ground-truth/markdown` | Reference Markdown |
| `bench-raw/paddle/md` | Original per-page `.layout.json` files with words and source line IDs |
| `hbuild/initial` | Baseline Markdown replay |
| `hbuild/eval4` | Candidate Markdown replay |

The recorded environment used Python 3.12.16, rapidfuzz 4.0.1 and apted 1.1.0. From the workspace root with that environment active, run

```sh
taskset -c 8 python -B title-diagnostic/diagnose.py --root "$PWD" --output /tmp/title-check.json
cmp /tmp/title-check.json title-diagnostic/aggregate.json
```

The options `--before`, `--after` and `--layouts` accept alternate paths to the three input caches. The script records interpreter and package versions, so byte equality requires those versions as well. The benchmark checkout and saved inputs are required for a rerun.

## Results

| Measure | Baseline | Heading reconciliation |
| --- | ---: | ---: |
| Titles matched | 85 of 96 | 90 of 96 |
| Titles emitted | 98 | 99 |
| Title precision | 0.8673 | 0.9091 |
| Title recall | 0.8854 | 0.9375 |
| Title F1 | 0.8763 | 0.9231 |
| MHS | 0.8719 | 0.9149 |
| MHS-S | 0.9306 | 0.9604 |

Title matching is a local diagnostic. It extracts Markdown heading lines, applies Unicode NFKC normalization and case folding, keeps alphanumeric characters and matches headings within a page by maximum cardinality. Each reference and prediction can match once. The minimum RapidFuzz ratio is 85 out of 100.

The benchmark's MHS compares flat, ordered section trees. It ignores hash depth. It scores title text and the associated content, including a possible preamble. MHS-S counts structure with text costs set to zero. A missing or extra preamble can incur an edit even when all titles match.

The candidate's mean MHS loss of 0.085051 includes 0.039552 from structure, 0.014705 from title text and 0.030794 from content text. To attribute interacting costs, the script adds title and content penalties in both orders and averages their marginal effects, reoptimizing the tree edit path each time. This is a descriptive decomposition. The categories do not establish individual root causes. Forty-five of the 51 scored pages have complete one-to-one title matches. These pages contribute 0.038878 to the full mean loss, about 46 percent. The JSON uses the same 51-page denominator for both partitions.

## Candidate coverage

This oracle uses reference labels to count how many titles could be selected from hypothetical candidates. It gives no penalty for unused alternatives. The selector in a product would have to identify the right titles without labels. These figures measure candidate availability. They provide no estimate of precision, runtime improvement or generalization.

| Candidate pool | Fuzzy matches | Exact after normalization | Distinct alternatives across scored pages |
| --- | ---: | ---: | ---: |
| Heading, paragraph and list blocks | 90 | 87 | 663 |
| All text-bearing blocks | 90 | 87 | 745 |
| All blocks plus adjacent pairs and triples | 90 | 87 | 2,092 |
| All blocks plus source lines within each block | 91 | 89 | 2,151 |
| Add splits at wide horizontal gaps | 93 | 91 | 2,270 |
| Add source lines reassembled across blocks | 96 | 93 | 2,278 |
| Add aligned two-line continuations | 96 | 95 | 3,442 |

The adjacent-block experiment joins runs of two or three nonempty blocks in reading order. The geometry experiment starts independently from all formed blocks. It adds alternatives from source words assigned to headings, paragraphs and list items. The script groups words by recorded line ID and sorts them left to right. It splits a gap wider than twice the larger adjacent type size. It next repeats this grouping across blocks, then tries adjacent runs in line ID order when their starting sizes agree within 20 percent, their left edges agree within one type size and their baselines advance by half to two and a half type sizes.

The script checks each result with a second search requiring disjoint, nonempty source-word sets. All fuzzy counts survive that constraint. Exact matching here preserves letters and numbers after normalization. The gap between 96 fuzzy matches and 93 exact matches at the reassembly stage shows why the 85 percent threshold can accept an incomplete title. The alternative pool grows to 3,442 for 96 reference titles. Selection quality and independent validation remain open questions.
