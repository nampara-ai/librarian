"""Rebuild five public two-page statement slices and independent ownership keys."""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from instance_parallel.prepare import build, fingerprint, require  # noqa: E402

MANIFEST = Path(__file__).with_name("inputs.json")


def main(root):
    manifest = json.loads(MANIFEST.read_bytes())
    for s in manifest["sources"].values():
        require(
            len(s["panels"]) == 2 and s["panels"][1]["carry"],
            "Expected headerless continuation",
        )
    truth, labels = build(root, manifest["sources"])
    for name, data in (("truth", truth), ("label_boxes", labels)):
        require(fingerprint(data) == manifest[name], "Changed reference " + name)
        (root / (name + ".json")).write_text(json.dumps(data, sort_keys=True, indent=2) + "\n")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
