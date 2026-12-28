"""Check the separately implemented evidence union using the already frozen reports."""

import argparse
import json
import subprocess
import sys
from collections import Counter
from pathlib import Path

from transfer_eval import digest, dump, project, verify


def audit(output, script, pins):
    expected = json.loads(pins.read_bytes())
    verify(script, expected["evidence"])
    verify(script.with_name("record_observations.py"), expected["script"])
    measurements = output / "results.json"
    scores = json.loads(measurements.read_bytes())
    assert scores["pins"] == expected
    checks = {}
    for key, meta in scores["cases"].items():
        report = output / (key + ".records.json")
        observations = output / (key + ".observations.json")
        verify(report, meta["records_sha256"])
        verify(observations, meta["experiment_sha256"])
        data = json.loads(report.read_bytes())
        props = json.loads(observations.read_bytes())["observations"]
        arms, _ = project(data, props)
        extra = arms["union"][len(arms["ordinary"]) :]
        answer = subprocess.run(  # noqa: S603 - current interpreter and digest-checked script
            [sys.executable, "-B", script, report], capture_output=True, check=True, timeout=60
        ).stdout
        verify(report, meta["records_sha256"])
        response = json.loads(answer)
        assert response["schema"] == "librarian-evidence-experiment-v1"
        added = response["additional_observations"]
        checks[key] = {
            "unchanged": response["report"] == data,
            "agrees": Counter(map(dump, added)) == Counter(map(dump, extra)),
            "ordinary": len(arms["ordinary"]),
            "expected_added": len(extra),
            "actual_added": len(added),
            "agreements": response["agreements"],
            "held": len(response["held"]),
            "observations": len(props),
            "complete": len(props) == len(added) + response["agreements"] + len(response["held"]),
            "output_sha256": digest(answer),
        }
    result = dump({"checks": checks, "results_sha256": digest(measurements.read_bytes())})
    (output / "audit.json").write_bytes(result)
    print(digest(result))


if __name__ == "__main__":
    cli = argparse.ArgumentParser()
    for arg in ("output", "script", "pins"):
        cli.add_argument(arg, type=Path)
    p = cli.parse_args()
    audit(p.output.resolve(), p.script.resolve(), p.pins)
