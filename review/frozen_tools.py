"""Verify both the original measurement sources and the maintained scripts."""
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
SNAPSHOT = "5e01991435a0a44d0c903a0efd57cceac7e8bd2b"
MAINTAINED = json.loads((ROOT / "review" / "maintained-tools.json").read_bytes())


def measurement_digest(path):
    relative = path.resolve().relative_to(ROOT).as_posix()
    current = sha256(path.read_bytes()).hexdigest()
    if relative not in MAINTAINED:
        return current
    if current != MAINTAINED[relative]:
        raise ValueError(f"Maintained tool differs from checked version: {relative}")
    # An exported tree can use a local archive from the frozen commit.
    if folder := os.environ.get("LIBRARIAN_MEASUREMENT_TREE"):
        original = (Path(folder) / relative).read_bytes()
    else:
        original = subprocess.check_output(
            ["git", "-C", str(ROOT), "cat-file", "blob", f"{SNAPSHOT}:{relative}"],
            env={**os.environ, "GIT_NO_LAZY_FETCH": "1"},
        )
    return sha256(original).hexdigest()
