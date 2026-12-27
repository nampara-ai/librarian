# Studio on DP-Bench

See the [December 2026 parser comparison](PARSER_COMPARISON.md) for local timings, scores, coverage and known omissions.

The ordinary export run on 24 December 2026 produced 198 of 200 editions. Studio stopped publication on two PDFs with covered text. The benchmark recorded both refusals and gave that run no score. A second run on the public set allowed two explicitly labeled internal copies, one per half. Both Markdown files matched byte for byte for each of the other 198 PDFs.

## What ordinary publication delivered

Studio delivered 198 of 200 editions. For a separate measure of delivery, we matched each of the 198 ordinary files byte for byte to the predictions used below, summed their per-document scores and divided by 200. Each refusal therefore contributes zero. This local calculation gives **0.9111 for text** and **0.9034 with images**. The upstream evaluator did not score the incomplete run.

## Scores with two internal working copies

We used the [OpenDataLoader corpus and evaluator](https://github.com/opendataloader-project/opendataloader-bench/tree/7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109) on an Apple M2 with 8 GB of memory running macOS 26.5. Each Studio import used `--ocr missing --reader vision` with network access denied. We scored the two unedited exports of each project without model cleanup. The Direct row uses the general CLI on the same PDFs. We developed on odd IDs. We monitored the even half in aggregate across revisions, so it is a recurring regression check.

| Output | Odd 100 | Even 100 | All 200 | NID | TEDS | MHS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Direct extraction | 0.9070 | 0.8684 | 0.8877 | 0.9252 | 0.7834 | 0.8204 |
| Studio with images | 0.9476 | 0.8739 | 0.9108 | 0.9376 | 0.8025 | 0.8705 |
| Studio text | 0.9569 | 0.8799 | 0.9184 | 0.9453 | 0.8025 | 0.8808 |

The evaluator averages per-document scores. NID includes 200 documents, TEDS 42 and MHS 107. None measures how many words are safe to publish. The last published Studio text table on 23 December reported 0.9226 on development, 0.8847 on even IDs and 0.9036 overall. Since that table, development improved by 0.0343 and the even result fell by 0.0048. The uneven gains are a reason to test on fresh documents.

An intermediate run on the same PDFs produced a text fingerprint of `9246b78f82f0f051a5654d52f4d2ec3248441bf8ea90b7f4cba280df0403ec09`. Relative to that run, development rose from 0.9556 to 0.9569. The even half fell from 0.8838 to 0.8799, with heading similarity falling from 0.8073 to 0.7904. The overall score fell from 0.9197 to 0.9184. Table similarity remained 0.7028 on the 25 even documents with tables.

For context, [Nutrient’s published results](https://github.com/PSPDFKit/pdf-to-markdown/blob/main/docs/benchmarks.md) give 0.889 for Standard 1.3.0 and 0.933 for Vision 1.3.1. Those runs used an M3 Ultra. We ran the public evaluator independently. We did not time either Nutrient product or feed its output to Studio.

## Repeat the comparison

Use the [benchmark environment](PARSING_FOUNDATION.md#7-measurements), a reviewed checkout of the pinned evaluator, the general CLI for Direct and a staged Mac Studio kit with its PDFium and Vision helpers. Keep PDFs, reports and predictions outside the repository. Use fresh output directories. First measure ordinary publication.

```sh
python3 tools/bench/studio.py --standalone --librarian "$KIT/librarian" \
  --bench "$BENCH" --out "$ORDINARY" --ocr missing --reader vision
```

On this corpus the first command exits with a failure. Inspect the report before proceeding. Only for a reviewed public benchmark, run the following separately. Keep every working copy private. The benchmark passes the exception only for covered words where every page has a complete annotation survey with zero redaction marks. It never retries a failed export with weaker options. This check cannot certify a redaction.

```sh
python3 tools/bench/studio.py --standalone --librarian "$KIT/librarian" \
  --bench "$BENCH" --out "$OUT" --ocr missing --reader vision --sensitive-copy
python3 tools/bench/benchmark.py --librarian "$DIRECT" --bench "$BENCH" \
  --studio-run "$OUT" --upstream-evaluator "$BENCH/src/evaluator.py" --out "$SCORES"
```

Studio checks source word references and the export receipt, including the exact sensitive pages, before collecting `edition.md` and `text.md`. The scorer requires a complete run, explicit policy and consistent counts across splits, the same PDF set and matching edition fingerprints. Regenerate older reports that lack these fields. Files that alias the references fail the check. Keep scoring independent of development because these checks cannot detect copied reference text.

The second run took 50.54 seconds before scoring, including 36.30 seconds of imports and 13.58 seconds of exports. All 64,843 native word positions were accounted for once. One region remained unexamined. The report records SHA-256 fingerprints over ordered filename and digest pairs.

| Input or output | Fingerprint |
| --- | --- |
| PDFs | `2bfcd9dc7438598686530ab99d1a619111342f713915e55a20587221f4d4ef1e` |
| References | `38d7a0aae087998046d4f1739bd96a1f9e2342055a8861771214eb77b9cac8ac` |
| Illustrated | `ff4481406bc696c1efefba4fc1f4a3edde12b05d8396625bc6d0eb98605c12fc` |
| Text | `91d1f9c7f6b0dcf00862938cec5cbfa57d6a98e50258d6a3169d58a0dcbc3903` |

The folder timings below come from the earlier import experiment.

## Measure folder import separately

Use `"$KIT/librarian" --json rip "$BENCH/pdfs" --output "$PROJECTS" --ocr missing --reader vision`. Start with a new destination on the internal SSD. Time one process from launch until it exits. This includes projects, preserved PDFs, maps, schemas and raw Markdown. It excludes separate edition exports and scoring.

| Implementation | Run 1 | Run 2 | Run 3 | Median |
| --- | ---: | ---: | ---: | ---: |
| Previous Studio | 36.95 s | 36.63 s | 33.73 s | 36.63 s |
| With reader reuse and outlined text detection | 23.88 s | 22.95 s | 21.22 s | 22.95 s |

The order was previous/new, new/previous, previous/new. System caches were left intact. All source copies matched their inputs. Each build reproduced its own block maps, raw Markdown and both schemas across all three runs. The two implementations agreed for 199 documents. The remaining page had 370 words with the new routing, up from two. This is an import benchmark on one machine.
