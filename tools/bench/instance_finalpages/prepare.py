"""Build the next four panel pairs using the unchanged prior transcription contract."""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from instance_parallel.prepare import build, fingerprint, require  # noqa: E402

MANIFEST = Path(__file__).with_name("inputs.json")

if __name__ == "__main__":
    work = Path(sys.argv[1])
    manifest = json.loads(MANIFEST.read_bytes())
    truth, labels = build(work, manifest["sources"])
    for key, data in [("truth", truth), ("label_boxes", labels)]:
        require(fingerprint(data) == manifest[key], "Unexpected " + key + " digest")
        (work / (key + ".json")).write_text(json.dumps(data, sort_keys=True, indent=2) + "\n")
