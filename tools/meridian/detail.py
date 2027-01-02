"""Use adaptive visual rereads on a local crop with a previously fitted decision rule."""

import argparse
import json
from pathlib import Path

if __package__:
    from .adaptive import NAMES
    from .capture import digest
    from .lines import visible
    from .recognize import load_crop
    from .refine import reread
    from .selection import check_policy, pick, read_status
    from .word import Committee
else:
    from adaptive import NAMES
    from capture import digest
    from lines import visible
    from recognize import load_crop
    from refine import reread
    from selection import check_policy, pick, read_status
    from word import Committee


class Refined(Committee):
    def __init__(self, engines, policy, extras, sequence, refinement):
        super().__init__(engines, policy, extras, sequence)
        params = json.loads(refinement.read_bytes())
        check_policy(params)
        if tuple(self.experts) != NAMES or tuple(params["experts"]) != (*NAMES, "detail", "axis"):
            raise ValueError("Expected AR, CTC, medium, small and both visual variants")
        self.refined_weights = params["weights"]
        self.refinement = digest(refinement)

    def read(self, image):
        rgb = visible(image)
        originals = [self.observe(name, rgb) for name in self.experts]
        try:
            extra = reread(self.readers["ar"], rgb, originals)
            if len(extra) != 2:
                raise ValueError("Incomplete set of views")
        except Exception as e:  # noqa: BLE001
            extra = [dict(text="", confidence=0.0, error=type(e).__name__) for _ in range(2)]
        observations = originals + [
            dict(r, reader=name) for r, name in zip(extra, ("detail", "axis"), strict=True)
        ]
        choice = pick(observations, self.refined_weights)
        active = [o for o in observations if not o.get("skipped")]
        needs_review = (
            choice is None
            or any(o.get("error") or o.get("unresolved") for o in active)
            or len({o["text"] for o in active}) > 1
            or observations[choice]["confidence"] < 0.85
        )
        return dict(
            text=observations[choice]["text"] if choice is not None else "",
            selected=observations[choice]["reader"] if choice is not None else None,
            status=read_status(observations, choice),
            models=self.pins,
            observations=observations,
            needs_review=needs_review,
            refinement_sha256=self.refinement,
        )


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("image", "engines", "extras", "sequence", "policy", "refinement"):
        p.add_argument(name, type=Path)
    a = p.parse_args()
    rgb, sha, error = load_crop(a.image)
    if error:
        p.error(f"Input decode failed ({error})")
    reader = Refined(a.engines, a.policy, a.extras, a.sequence, a.refinement)
    print(
        json.dumps(dict(reader.read(rgb), source_sha256=sha), allow_nan=False, ensure_ascii=False)
    )


if __name__ == "__main__":
    main()
