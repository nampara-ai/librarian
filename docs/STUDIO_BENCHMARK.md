# Studio on DP-Bench

On 23 December 2026 we scored two unedited Markdown exports from the same set of 200 real, single-page PDFs. Each import used `--ocr missing --reader vision` on an 8 GB Apple M2 running macOS 26.5. Network access was denied. The comparison used the [OpenDataLoader corpus and upstream evaluator](https://github.com/opendataloader-project/opendataloader-bench/tree/7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109) and no model cleanup. Odd document IDs were used for development. We read even IDs only in aggregate.

| Output | Odd 100 | Even 100 | All 200 | NID | TEDS | MHS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Direct extraction | 0.9070 | 0.8684 | 0.8877 | 0.9252 | 0.7834 | 0.8204 |
| Studio with images | 0.9146 | 0.8787 | 0.8966 | 0.9355 | 0.8025 | 0.8241 |
| Studio text | 0.9226 | 0.8847 | 0.9036 | 0.9430 | 0.8025 | 0.8325 |

NID includes 200 documents, TEDS 42 and MHS 107. The overall score averages per-document results. Do not read it as a percentage of accurately transcribed words. Tables were the largest weakness on the even half, with TEDS of 0.7028 on 25 documents. After recovering a development infographic, we improved detection of ruled tables with fragmented dividers. This raised Studio TEDS from 0.7973 to 0.8025 on the full set. Scores on the even half were unchanged.

For context, [Nutrient’s published results](https://github.com/PSPDFKit/pdf-to-markdown/blob/main/docs/benchmarks.md) give 0.889 for Standard 1.3.0 and 0.933 for Vision 1.3.1. Those results used an M3 Ultra. We ran the public evaluator independently. We did not time either Nutrient product or feed its output to Studio.

## Repeat the comparison

Use the [benchmark environment](PARSING_FOUNDATION.md#7-measurements), a reviewed checkout of the pinned evaluator, the general CLI for Direct and a staged Mac Studio kit with its PDFium and Vision helpers. Keep the PDFs, private reports and predictions outside the repository. Use fresh paths for both output directories.

```sh
python3 tools/bench/studio.py --standalone --librarian "$KIT/librarian" \
  --bench "$BENCH" --out "$OUT" --ocr missing --reader vision
python3 tools/bench/benchmark.py --librarian "$DIRECT" --bench "$BENCH" \
  --studio-run "$OUT" --upstream-evaluator "$BENCH/src/evaluator.py" --out "$SCORES"
```

Studio checks the project word references and the complete export before copying `edition.md` to `md/` and `text.md` to `text/`. The scorer requires an OK report, the same PDF set and matching fingerprints of both staged editions. It rejects source files that alias the ground truth. These checks detect accidental mix-ups. They cannot establish independence from copied reference text. Keep the scoring process separate from development.

The linked repeat took 49.04 seconds for per-file import, export and checks before scoring. Both Markdown sets and all scores matched the first run. The report records SHA-256 fingerprints over ordered filename and digest pairs.

| Input or output | Fingerprint |
| --- | --- |
| PDFs | `2bfcd9dc7438598686530ab99d1a619111342f713915e55a20587221f4d4ef1e` |
| References | `38d7a0aae087998046d4f1739bd96a1f9e2342055a8861771214eb77b9cac8ac` |
| Illustrated | `3bdae8753f83230dcee5ee1ce3925b319b7af208a4065732d1ad60ddf4f09ad5` |
| Text | `de5ab08ecabc146338b92cb220bffdc2056be0707f372d32d3cd45e6fcce476c` |

## Measure folder import separately

Use `"$KIT/librarian" --json rip "$BENCH/pdfs" --output "$PROJECTS" --ocr missing --reader vision`. Start with a new destination on the internal SSD. Time one process from launch until it exits. This includes projects, preserved PDFs, maps, schemas and raw Markdown. It excludes separate edition exports and scoring.

| Implementation | Run 1 | Run 2 | Run 3 | Median |
| --- | ---: | ---: | ---: | ---: |
| Previous Studio | 36.95 s | 36.63 s | 33.73 s | 36.63 s |
| With reader reuse and outlined text detection | 23.88 s | 22.95 s | 21.22 s | 22.95 s |

The order was previous/new, new/previous, previous/new. System caches were left intact. All source copies matched their inputs. Each build reproduced its own block maps, raw Markdown and both schemas across all three runs. The two implementations agreed for 199 documents. The remaining page had 370 words with the new routing, up from two. This is an import benchmark on one machine.
