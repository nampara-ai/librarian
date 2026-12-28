"""Build issuer-scoped answer keys from full publisher reports in a private folder."""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from instance_parallel.prepare import build, fingerprint, require  # noqa: E402

MANIFEST = Path(__file__).with_name("inputs.json")


def assemble(root, specs):
    sources = {}
    for name, spec in specs.items():
        panels = spec.get("panels", [spec])
        require(all(not p.get("carry") for p in panels), "Expected printed headings")
        sources[name] = dict(spec, panels=panels)
    truth, labels = build(root, sources)
    for name, spec in specs.items():
        if "panels" not in spec:
            for values in (truth, labels):
                values[name] = values.pop(name + "@1")
    return dict(truth=truth, label_boxes=labels)


def main(root):
    manifest = json.loads(MANIFEST.read_bytes())
    records = assemble(root, manifest["sources"])
    for name, data in records.items():
        require(fingerprint(data) == manifest[name], "Changed reference " + name)
        (root / (name + ".json")).write_text(json.dumps(data, sort_keys=True, indent=2) + "\n")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
