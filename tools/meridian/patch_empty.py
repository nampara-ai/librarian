"""Revisit empty stock transcriptions with a visible-pixel detector. Preserve other results."""

import argparse
import json
import time
from pathlib import Path

if __package__:
    from .openocr_run import read
    from .spot import Spotter
    from .spot_run import process
else:
    from openocr_run import read
    from spot import Spotter
    from spot_run import process


def recover(row, engine, path):
    if row["prediction"].strip() or row["words"]:
        return row
    history = dict(status=row["status"], unread=row.get("unread"), engines=row.get("engines"))
    try:
        candidate = process(engine, path, row["cropped"])
    except Exception as exc:  # noqa: BLE001
        return dict(row, recovery=dict(history, error=type(exc).__name__))
    if candidate["prediction"].strip():
        return {
            **row,
            **candidate,
            "engines": ["pixel_recovery"],
            "recovery": history,
            "needs_review": True,
        }
    return dict(row, recovery=dict(history, attempt=candidate["status"]))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("source", type=Path)
    p.add_argument("engines", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--lane", type=int, required=True)
    p.add_argument("--edge", type=int, default=704)
    p.add_argument("--quick", action="store_true")
    args = p.parse_args()
    if not 320 <= args.edge <= 1920:
        p.error("Bad detector size")
    engine = Spotter(
        args.engines / "det", args.engines / ("rec-quick" if args.quick else "rec"), args.edge
    )
    selected = [
        r
        for r in json.loads((args.source / "index.json").read_text())
        if r["lane"] == args.lane and r["benchmark_id"] in {"icdar_series", "cc_ocr"}
    ]
    if not selected:
        p.error("Empty lane")
    retry = args.source / "retry" / "index.json"
    retried = json.loads(retry.read_text()) if retry.exists() else []
    t = time.monotonic()
    count = returned = errors = 0
    with args.out.open("x") as f:
        path = args.source / str(args.lane)
        for i, r in enumerate(selected, 1):
            try:
                row = read(r, args.source / "retry" / "0" if r in retried else path)
            except FileNotFoundError:
                row = dict(r, status="missing", words=[], prediction="")
            patch = recover(row, engine, path / "images" / row["name"])
            f.write(json.dumps(patch, allow_nan=False, ensure_ascii=False) + "\n")
            if "recovery" in patch:
                count += 1
                returned += int(bool(patch["prediction"].strip()))
                errors += int("error" in patch["recovery"])
                if count % 20 == 0:
                    print(
                        i,
                        len(selected),
                        count,
                        returned,
                        errors,
                        round(time.monotonic() - t, 2),
                        flush=True,
                    )
                    f.flush()
        print(i, len(selected), count, returned, errors, round(time.monotonic() - t, 2), flush=True)


if __name__ == "__main__":
    main()
