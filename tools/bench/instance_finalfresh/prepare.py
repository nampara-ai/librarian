"""Bind the physical instance reference builder to the final confirmation manifest."""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from instance_fresh.prepare import (  # noqa: E402
    amount,
    build,
    fingerprint,
    locate,
    norm,
    printed,
    require,
    save,
    sha,
)

MANIFEST = Path(__file__).with_name("inputs.json")
__all__ = ["amount", "norm", "printed", "require", "sha", "fingerprint", "MANIFEST"]

if __name__ == "__main__":
    work = Path(sys.argv[1])
    manifest = json.loads(MANIFEST.read_bytes())
    truth = build(work, manifest["sources"])
    require(fingerprint(truth) == manifest["lock"], "Wrong answer digest")
    labels = locate(work, manifest["sources"], truth)
    require(fingerprint(labels) == manifest["label_lock"], "Wrong label digest")
    save(work, truth, labels)
