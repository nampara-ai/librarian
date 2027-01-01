"""Format one Librarian run, then execute the pinned OpenOCRv2-Eval scorer.

The adapter reads only model output, public task names, and questions. Scoring
runs in a separate process after every prediction has been written.
"""

import argparse
import hashlib
import json
import math
import re
import subprocess
import sys
import unicodedata
from collections import Counter, defaultdict
from pathlib import Path
from tempfile import TemporaryDirectory

from rapidfuzz.distance import Levenshtein


def rectangle(words):
    xs, ys, rights, bottoms = zip(*(word["box"] for word in words), strict=True)
    return [min(xs), min(ys), max(rights), max(bottoms)]


def lines(words):
    """Recover consecutive lines in reader order, preferring native line IDs."""
    line = []
    for word in words:
        if line:
            previous = line[-1]
            if word.get("line") is not None and previous.get("line") is not None:
                together = word["line"] == previous["line"]
            else:
                _, y0, r, b0 = previous["box"]
                x, y1, _, b1 = word["box"]
                height = min(b0 - y0, b1 - y1)
                overlap = min(b0, b1) - max(y0, y1)
                together = overlap >= height / 2 and -height <= x - r <= 2 * height
            if not together:
                yield line
                line = []
        line.append(word)
    if line:
        yield line


def line_regions(words):
    for group in lines(words):
        yield {"box": rectangle(group), "text": " ".join(w["text"] for w in group)}


def normalize(box, width, height):
    return [
        max(0, min(1000, round(1000 * value / size)))
        for value, size in zip(box, (width, height, width, height), strict=True)
    ]


def icdar(word):
    left, top, right, bottom = word["box"]
    return {
        "polygon": [[left, top], [right, top], [right, bottom], [left, bottom]],
        "text": word["text"],
    }


def compact(text):
    return re.sub(r"\W+", "", unicodedata.normalize("NFKC", text).casefold())


def locate(words, query):
    """Choose a single contiguous span of observed words within one line."""
    target = compact(query)
    best = None
    best_score = 0.0
    for line in lines(words):
        for start in range(len(line)):
            span = ""
            for end in range(start, len(line)):
                span += line[end]["text"]
                if span == query:
                    return rectangle(line[start : end + 1])
                candidate = compact(span)
                if len(candidate) > len(target) + len(target) // 4:
                    break
                if not candidate or not target:
                    continue
                # Short labels require exact normalized text. Allow one edit per
                # five characters for longer queries. Break ties in reader order.
                score = Levenshtein.normalized_similarity(target, candidate)
                if score >= (1.0 if len(target) < 5 else 0.8) and score > best_score:
                    best = line[start : end + 1]
                    best_score = score
    return rectangle(best) if best else None


def ocrbench(row, words):
    subset = row["subset"]
    text = row["prediction"]
    if subset == "region_recognition_en":
        if text and not row.get("cropped"):
            raise ValueError("Region recognition requires a question-directed crop before OCR")
        return text
    if subset in {"crop_recognition_en", "page_ocr_en", "page_ocr_cn"}:
        return text
    question = row["question"]
    if subset == "text_counting_en":
        if not text.strip():
            return ""
        if question.startswith("How many words"):
            return len(text.split())
        match = re.search(r"character '(.)' appear", question)
        if match:
            return text.casefold().count(match[1].casefold())
    elif subset == "text_grounding_en":
        match = re.search(r"region of the text '(.*?)'\?", question)
        if match:
            box = locate(words, match[1])
            return normalize(box, row["width"], row["height"]) if box else []
    elif subset == "text_spotting_en":
        if "word-level" in question or "line-level" in question:
            regions = words if "word-level" in question else line_regions(words)
            return [
                [*normalize(word["box"], row["width"], row["height"]), word["text"]]
                for word in regions
            ]
    raise ValueError(f"Unknown OCRBench task or question for {subset}")


def adapt(row, counts):
    benchmark = row["benchmark_id"]
    text = row["prediction"]
    if not isinstance(text, str) or not isinstance(row["words"], list):
        raise ValueError("Expected raw text and a words list")
    counts["samples"] += 1
    counts["status/" + str(row["status"])] += 1
    counts["empty_text"] += int(not text.strip())
    counts["marked_unread"] += int(bool(row.get("unread")))
    counts["pre_cropped"] += int(bool(row.get("cropped")))
    words = []
    for word in row["words"]:
        x, y, r, b = word["box"]
        if not all(math.isfinite(v) for v in (x, y, r, b)):
            raise ValueError("Non-finite word box")
        if not word["text"].strip() or x >= r or y >= b:
            counts["skipped_empty_or_degenerate_words"] += 1
            continue
        words.append(word)
    counts["words"] += len(words)
    counts["text_without_boxes"] += int(bool(text.strip()) and not words)
    result = {"benchmark_id": benchmark, "sample_id": row["sample_id"], "prediction": text}
    if benchmark == "icdar_series":
        regions = line_regions(words) if row["subset"] == "sroie" else words
        result["regions"] = [icdar(region) for region in regions]
        counts["empty_regions"] += int(not result["regions"])
    elif benchmark == "ocrbench_v2":
        result["prediction"] = ocrbench(row, words)
    elif benchmark != "cc_ocr":
        raise ValueError(f"Unknown benchmark {benchmark}")
    prediction = result["prediction"]
    counts["empty_prediction"] += int(prediction == [] or prediction == "")
    return result


def export(raw_files, predictions):
    counters = defaultdict(Counter)
    seen = set()
    with predictions.open("w", encoding="utf-8") as out:
        for raw in raw_files:
            with raw.open(encoding="utf-8") as stream:
                for index, line in enumerate(stream, 1):
                    try:
                        row = json.loads(line)
                        key = row["benchmark_id"], str(row["sample_id"])
                        if key in seen:
                            raise ValueError(f"Duplicate {key}")
                        seen.add(key)
                        result = adapt(row, counters[f"{key[0]}/{row['subset']}"])
                        out.write(json.dumps(result, ensure_ascii=False, allow_nan=False) + "\n")
                    except (ValueError, KeyError, TypeError, ZeroDivisionError) as exc:
                        raise ValueError(f"{raw} line {index}: {exc}") from exc
    if not seen:
        raise ValueError("Empty run")
    with predictions.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    benchmarks = defaultdict(Counter)
    totals = Counter()
    for key, counts in counters.items():
        benchmarks[key.split("/", 1)[0]].update(counts)
        totals.update(counts)
    return {
        "samples": len(seen),
        "predictions_sha256": digest,
        "totals": totals,
        "benchmarks": benchmarks,
        "tasks": counters,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--raw", type=Path, action="append", required=True, help="Repeat for shards"
    )
    parser.add_argument("--output-dir", type=Path, required=True)
    parser.add_argument("--dataset", type=Path, help="Trusted local OpenOCRv2-Eval snapshot")
    parser.add_argument("--allow-partial", action="store_true", help="Score submitted IDs only")
    parser.add_argument(
        "--adapt-only", action="store_true", help="Export without loading evaluator"
    )
    args = parser.parse_args()
    if not args.adapt_only and not args.dataset:
        parser.error("Scoring requires --dataset")
    out = args.output_dir
    out.mkdir(exist_ok=True, parents=True)
    names = ["predictions.jsonl", "audit.json", "scores.json"]
    if any((out / name).exists() for name in names):
        parser.error("Choose a fresh output directory for each run")
    with TemporaryDirectory(dir=out) as temp:
        predictions = Path(temp) / names[0]
        report = export(args.raw, predictions)
        audit = Path(temp) / names[1]
        audit.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        predictions.replace(out / names[0])
        audit.replace(out / names[1])
    if not args.adapt_only:
        subprocess.run(
            [
                sys.executable,
                str(args.dataset / "evaluation/evaluate.py"),
                "--data-root",
                str(args.dataset / "data/core_annotations"),
                "--predictions",
                str(out / names[0]),
                "--output",
                str(out / names[2]),
                *(["--allow-partial"] if args.allow_partial else []),
            ],
            check=True,
        )


if __name__ == "__main__":
    main()
