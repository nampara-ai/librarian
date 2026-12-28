"""Rebuild three printed annual statements in the independent repeat."""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from instance_receipts10.prepare import assemble, fingerprint, require  # noqa: E402

MANIFEST = Path(__file__).with_name("inputs.json")
if __name__ == "__main__":
    root = Path(sys.argv[1])
    manifest = json.loads(MANIFEST.read_bytes())
    for key, records in assemble(root, manifest["sources"]).items():
        require(fingerprint(records) == manifest[key], "Reference disagreement")
        (root / (key + ".json")).write_text(json.dumps(records, sort_keys=True, indent=2) + "\n")
