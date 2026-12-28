"""Compose the candidate with the pinned Fast research reader."""

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from forensic_receipts import pipeline  # noqa: E402
from forensic_recovery11 import absent, bands, heading, scope  # noqa: E402

ledger = pipeline.ledger
lookup = pipeline.lookup
monetary = scope.lookup


def policy():
    return dict(
        base=pipeline.policy(),
        recovery={
            f.name: ledger.reader.sha(f)
            for f in [Path(m.__file__) for m in (absent, bands, heading, scope)] + [Path(__file__)]
        },
    )


def select(doc, report, h, stats, path=None):
    """Pass verified native reader inputs. Supplying a PDF enables the selective vector check."""
    if doc["source_blake3"] != report["source_blake3"] or report["layout_blake3"] != h:
        raise ValueError("Unbound input")
    idx, used = heading.select(doc, report, h, stats, pipeline.select)
    idx = scope.attach(doc, report, idx, stats)
    idx = bands.audit(doc, idx, path, stats)
    idx = absent.audit(doc, idx, stats)
    if "view_digest" in idx:
        idx = dict(
            idx,
            view_digest=ledger.digest(
                [
                    idx["base_projection"],
                    idx["rows"],
                    idx["tables"],
                    idx.get("unresolved_accounts", {}),
                ]
            ),
        )
    return idx, used
