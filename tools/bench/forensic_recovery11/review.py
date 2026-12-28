"""Build a bank evidence reader from independently pinned private artifacts.

Accept an explicit row address and reporting boundary. A refused decision contains
no amount. A repaired endpoint is always a separate candidate for human review.
"""

import json
import sys
from collections import Counter
from pathlib import Path

from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from forensic_recovery11 import crossfoot, owner11, reader11  # noqa: E402

ledger = reader11.ledger


def prepare(pdf, layout, report, *, source_digest, layout_digest, projection_digest):
    """Return one local callable over a checked, private snapshot. No key files are read."""
    data = layout.read_bytes()
    doc = json.loads(data)
    rep = json.loads(report.read_bytes())
    if not (
        blake3(pdf.read_bytes()).hexdigest() == source_digest == doc["source_blake3"]
        and blake3(data).hexdigest() == layout_digest == rep["layout_blake3"]
        and ledger.digest(rep) == projection_digest
    ):
        raise ValueError("Unbound document inputs")
    idx, _ = reader11.select(doc, rep, layout_digest, Counter(), pdf)
    identity = ledger.digest(idx)

    def review(label, *, issuer, role, unit, row_address):
        if not all(
            isinstance(v, str) and v.strip() for v in (label, issuer, role, unit, row_address)
        ) or role not in ("parent", "consolidated"):
            raise ValueError(
                "Expected label, named issuer, parent or consolidated role, scale and physical row address"
            )
        request = dict(issuer=issuer, role=role, unit=unit, row_address=row_address)
        receipt = dict(
            view=identity,
            address=row_address,
            source=source_digest,
            layout=layout_digest,
            projection=projection_digest,
        )
        try:
            ans = owner11.lookup(doc, idx, label, **request)
            evidence = dict(status="qualified", record=ans["row"], proof=ans["certificate"])
        except ValueError:
            try:
                ans = crossfoot.lookup(doc, idx, label, **request)
            except ValueError:
                return dict(receipt, status="withheld")
            if "arithmetic" in ans["certificate"]:
                evidence = dict(
                    status="review", candidate=ans["attested"], proof=ans["certificate"]
                )
            else:
                evidence = dict(
                    status="qualified", record=ans["attested"], proof=ans["certificate"]
                )
        # Return an independent copy of every reference into the read-only snapshot.
        return dict(receipt, **json.loads(ledger.wire(evidence)))

    return review
