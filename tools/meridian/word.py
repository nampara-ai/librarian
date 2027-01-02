"""Read one cropped line directly using one or several independent optical readers."""

import argparse
import hashlib
import json
from pathlib import Path

if __package__:
    from .assets import EXTRA_FOLDERS, VIEWS, expected_recipe
    from .lines import LineReader, view, visible
    from .recognize import failed, load_crop
    from .selection import check_policy, pick, read_status, transcript, valid
else:
    from assets import EXTRA_FOLDERS, VIEWS, expected_recipe
    from lines import LineReader, view, visible
    from recognize import failed, load_crop
    from selection import check_policy, pick, read_status, transcript, valid


class Committee:
    """Reuse recognizers across crops. Readers and votes retain the trained order."""

    def __init__(self, engines, policy=None, extras=None, sequence=None):
        self.policy_sha256 = None
        if policy:
            payload = Path(policy).read_bytes()
            spec = json.loads(payload)
            check_policy(spec, runtime=True)
            self.policy_sha256 = hashlib.sha256(payload).hexdigest()
            self.experts = spec["experts"]
            self.weights = spec["weights"]
        else:
            self.experts = ["small"]
            self.weights = None
        engines = Path(engines)
        paths = {"small": engines / "rec", "tiny": engines / "rec-quick"}
        if extras:
            paths.update({k: Path(extras) / folder for k, folder in EXTRA_FOLDERS.items()})
        self.readers = {}
        self.pins = {}
        self.recipes = {name: expected_recipe(name) for name in self.experts}
        for name in self.experts:
            if name in ("ar", "ctc"):
                if not sequence:
                    raise ValueError("provide the OpenOCRv2 model path")
                if __package__:
                    from .sequence import SequenceReader
                else:
                    from sequence import SequenceReader
                self.readers[name] = SequenceReader(Path(sequence), name)
                self.pins[name] = self.recipes[name]["weights"]
                continue
            base = VIEWS[name][0]
            if base not in paths:
                raise ValueError(f"missing reader configuration for {name}")
            if base not in self.readers:
                self.readers[base] = LineReader(paths[base], expected=base)
                self.pins[base] = self.recipes[name]["weights"]

    def observe(self, name, image):
        """Run one configured member and retain the error type if recognition failed."""
        if name not in self.experts:
            raise ValueError(f"Reader {name!r} is absent from this policy")
        try:
            image = visible(image)
            if name in VIEWS:
                base, transform, stretch = VIEWS[name]
                item = self.readers[base].batch([view(image, transform)], stretch, 64)[0]
            else:
                item = self.readers[name].read(image)
            if not valid(item) and not (item.get("error") or item.get("unresolved")):
                item = failed("invalid_evidence")
        except Exception as exc:  # noqa: BLE001
            item = failed(type(exc).__name__)
        return dict(item, reader=name)

    def combine(self, obs):
        """Combine a complete list in policy order. Mark uncalled members skipped=True."""
        if [o.get("reader") for o in obs] != list(self.experts):
            raise ValueError("Expected observations in policy order")
        choice = (
            pick(obs, self.weights)
            if self.weights is not None
            else (0 if transcript(obs[0]).strip() else None)
        )
        active = [o for o in obs if not o.get("skipped")]
        return dict(
            text=obs[choice]["text"] if choice is not None else "",
            selected=self.experts[choice] if choice is not None else None,
            status=read_status(obs, choice),
            needs_review=choice is None
            or any(not valid(o) for o in active)
            or len({transcript(o) for o in active}) > 1
            or float(obs[choice]["confidence"]) < 0.85,
            observations=obs,
            models=self.pins,
            recipes=self.recipes,
            policy_sha256=self.policy_sha256,
        )

    def read(self, image):
        rgb = visible(image)
        return self.combine([self.observe(name, rgb) for name in self.experts])


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("image", type=Path)
    p.add_argument("engines", type=Path)
    p.add_argument("--policy", type=Path)
    p.add_argument("--extras", type=Path)
    p.add_argument("--sequence", type=Path)
    a = p.parse_args()
    rgb, sha, error = load_crop(a.image)
    if error:
        p.error(f"Could not load crop ({error})")
    result = Committee(a.engines, a.policy, a.extras, a.sequence).read(rgb)
    print(json.dumps(dict(result, source_sha256=sha), ensure_ascii=False, allow_nan=False))


if __name__ == "__main__":
    main()
