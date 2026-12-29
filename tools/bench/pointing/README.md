# Measuring `extract`

These scripts fill the schemas of [ExtractBench](https://huggingface.co/datasets/llamaindex/ExtractBench) and score the result. The data, the scorer of the benchmark and all outputs stay outside the repository. Copy the folder to a working folder and run the scripts there with a Python that has the requirements of the benchmark's scorer.

1. Put `short.jsonl` of the data set and the PDF files under `data/eb/`, and the scorer of the benchmark under `scorer/`.
2. `python split.py` writes `split.json`, the types and the two halves.
3. `librarian parse FOLDER -o layouts/NAME --words --structure=all --ocr` parses the documents. Use `--ocr=off` without `--structure` to measure `--fast`. A file with a `note` in `librarian-parse.jsonl` was read without OCR or models, for example because the machine was too busy. Read it again before you compare two runs.
4. `cargo build --release -p librarian-core --example pointing` builds the program that fills many schemas in one process.
5. `python run.py layouts/NAME runs/NAME --bin PROGRAM` fills and scores the development half. `--half hold` does the same for the held-out half. Read only its totals.

| Script | What it prints |
| --- | --- |
| `run.py`, `score.py` | The figures of section 7.17 of the parsing reference. `--per-type`, `--per-doc` and `--curve` give more |
| `trust_dev.py` | The share of right values by confidence |
| `time_per_page.py` | Processor time per page |
| `learn_dev.py` | The figures after learning from corrected documents |
| `describe.py` | The share of the true values that the reading without a schema returns |
| `figures.py` | The tables of section 7.17 on confidence and review marks, from a default run and a `--fast` run |
| `by_doc.py` | The values won and lost between two runs, for each document. Read it after every run, also when the totals rise: a document that got worse does not show in them |
| `photos_get.py`, `photos.py` | Photographed receipts: the download, and the score of the reports that `extract` wrote with `photos_schema.json` |
| `changed.py`, `missing.py`, `invented.py`, `singles.py`, `why.py` | Where two runs differ, and which values are missing or wrong |
| `ieb.py` | The same for the Invoice Extraction Benchmark, with the schema in `ieb_schema.json` |

`tools/train/pointing/` makes the synthetic pages and fits the weights. Nothing of a benchmark is used for that.
