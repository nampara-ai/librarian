"""Use the comparative issuer scorer unchanged with this panel's source lock."""

import sys
from pathlib import Path

import prepare

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensic_issuers import score  # noqa: E402

if __name__ == "__main__":
    prepare.require(
        score.MANIFEST == Path(__file__).resolve().with_name("inputs.json"), "Wrong manifest"
    )
    score.main()
