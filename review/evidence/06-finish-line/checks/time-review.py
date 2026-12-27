"""Summarize a compare-speed.py receipt. Exit 0 for supported, 1 for adverse,
2 for uncertain or invalid. Checks throughput and the per-file time tail."""
import argparse
import json
import math
from pathlib import Path
import random
from statistics import median

def assess(pairs, name):
    old = [p["before"][name] for p in pairs]
    new = [p["after"][name] for p in pairs]
    if not all(math.isfinite(x) and x > 0 for x in old + new):
        raise ValueError(f"Invalid measurements of {name}")
    def relative(indices):
        return median(new[i] for i in indices) / median(old[i] for i in indices) - 1
    r = random.Random(20261226)
    idx = range(len(pairs))
    samples = sorted(relative(r.choices(idx,k=len(idx))) for _ in range(10000))
    lo, hi = samples[249], samples[9749]
    return dict(previous=median(old), candidate=median(new), relative=relative(idx),
                faster_pairs=sum(a < b for a,b in zip(new,old)),
                tied_pairs=sum(a == b for a,b in zip(new,old)),
                slower_pairs=sum(a > b for a,b in zip(new,old)),
                lower=lo, upper=hi)

def review(data):
    pairs = data["pairs"]
    if not pairs or len(pairs) % 2:
        raise ValueError("Expected full paired runs in alternating order.")
    scan = data["ocr"] != "off"
    reads = {tuple(v[key] for key in ("pages","ocr_pages","words"))
             for p in pairs for v in [p["before"],p["after"]]}
    if len(reads) != 1:
        raise ValueError("Page, OCR or word counts changed. Review outputs first.")
    total,ocr,words = next(iter(reads))
    if total < data["files"] or total <= 0 or words < 0 or not 0 <= ocr <= total or bool(ocr) != scan:
        raise ValueError("Coverage does not match the intended mode.")
    metrics = {k:assess(pairs,k) for k in ("seconds","parser_ms_p95")}
    # A two-pair diagnostic can never be promoted to release evidence here.
    if len(pairs)<8 or data["files"] < 20:
        status = "small sample"
    elif any(v["lower"]>0 for v in metrics.values()):
        status = "slower"
    elif all(v["upper"]<=0 for v in metrics.values()):
        status = "supported on sample"
    else:
        status = "unresolved"
    return dict(status=status, pairs=len(pairs), files=data["files"], ocr=data["ocr"],
                pages=total, ocr_pages=ocr, words=words, metrics=metrics)

if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipt",type=Path)
    args=parser.parse_args()
    try:
        result=review(json.loads(args.receipt.read_bytes()))
    except (OSError, ValueError, KeyError, TypeError) as ex:
        parser.error(str(ex))
    print(json.dumps(result, indent=2))
    raise SystemExit({"supported on sample":0, "slower":1}.get(result["status"],2))
