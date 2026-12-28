"""Rebuild the private review panel with the frozen issuer transcription rules."""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensic_final.prepare import (  # noqa: E402
    amount,
    build,
    fingerprint,
    norm,
    printed,
    require,
    sha,
)

MANIFEST = Path(__file__).with_name("inputs.json")
__all__ = ["amount", "fingerprint", "norm", "printed", "require", "sha", "MANIFEST"]

if __name__ == "__main__":
    work = Path(sys.argv[1])
    spec = json.loads(MANIFEST.read_bytes())
    key = build(work, spec)
    require(fingerprint(key) == spec["lock"], "Wrong reference")
    (work / "truth.json").write_text(json.dumps(key, sort_keys=True, indent=2) + "\n")
