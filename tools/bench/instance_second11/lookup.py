"""Call the frozen scope evaluator with this study's manifest and keys."""

import argparse
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from instance_receipts10 import lookup  # noqa: E402

if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    for key in ("root", "layouts", "indices"):
        ap.add_argument("--" + key, type=Path, required=True)
    # The original evaluator takes its manifest from the module directory.
    lookup.HERE = HERE
    result = lookup.evaluate(**vars(ap.parse_args()))
    result["launcher"] = lookup.digest(Path(__file__))
    print(json.dumps(result, sort_keys=True, indent=2))
