"""Replay the Colab folds or CPU pilot through a local Rust executable."""

import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import run as reference  # noqa: E402

POLICY = "bc9bd4a3c544150df6e6ad1b9403f35673582c26b4a6a3fcda50122e1c1b171e"


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def payload(rows, evidence, recrops):
    return json.dumps(
        dict(rows=rows, evidence=evidence, recrops=recrops),
        ensure_ascii=False,
        allow_nan=False,
        separators=(",", ":"),
    ).encode()


def invoke(binary, index, data, repetitions=None):
    command = [str(binary.resolve()), "select" if repetitions is None else "bench", str(index)]
    if repetitions is not None:
        command.append(str(repetitions))
    return reference.load(subprocess.check_output(command, input=data))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("inputs", type=Path)
    p.add_argument("binary", type=Path)
    p.add_argument("index", type=Path)
    p.add_argument("output", type=Path)
    modes = p.add_mutually_exclusive_group(required=True)
    modes.add_argument("--pilot", type=Path)
    modes.add_argument("--colab", type=Path)
    p.add_argument("--epoch", type=int)
    p.add_argument("--recrops", type=Path)
    args = p.parse_args()
    if digest(Path(reference.__file__).with_name("ranker.py")) != POLICY:
        p.error("Reference policy changed. Repeat parity testing before replay.")
    rows = reference.development(args.inputs)
    if args.colab:
        path = args.colab
        evidence, epoch = reference.read_colab(path, rows, args.epoch)
    else:
        if args.epoch is not None:
            p.error("--epoch requires --colab")
        path = args.pilot
        rows = [r for r in rows if r["fold"] == 0]
        evidence = reference.load(path.read_bytes())
        epoch = 1
    recrops = reference.load(args.recrops.read_bytes()) if args.recrops else {}
    decisions = invoke(args.binary, args.index, payload(rows, evidence, recrops))
    if set(decisions) != {r["id"] for r in rows}:
        raise ValueError("Native output membership mismatch")
    selected = {uid: d["selected"] for uid, d in decisions.items()}
    args.output.mkdir(parents=True, exist_ok=False)
    reference.write(args.output / "decisions.json", decisions)
    reference.write(args.output / "selected.json", selected)
    reference.write(
        args.output / "run.json",
        dict(
            epoch=epoch,
            n=len(rows),
            data=reference.BUNDLE,
            observations=digest(path),
            recrops=digest(args.recrops) if args.recrops else None,
            ranker=POLICY,
            implementation="rust",
            executable_sha256=digest(args.binary),
            index_directory_sha256=directory_digest(args.index),
        ),
    )
    print(
        len(selected),
        "words |",
        sum(d["prior"] != d["selected"] for d in decisions.values()),
        "changes relative to disagreement",
    )


def directory_digest(path):
    with path.open("rb") as f:
        prefix = f.read(12)
        if prefix[:8] != b"MERIDN01":
            raise ValueError("Unknown index format")
        f.seek(12 + int.from_bytes(prefix[8:], "little") + 65536 * 36)
        return f.read(32).hex()


if __name__ == "__main__":
    main()
