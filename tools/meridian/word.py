"""Read one cropped line directly using one or several independent optical readers."""

import argparse
import json
from pathlib import Path

from PIL import Image

if __package__:
    from .capture import digest, flatten
    from .lines import LineReader, view
    from .selection import pick
else:
    from capture import digest, flatten
    from lines import LineReader, view
    from selection import pick


class Committee:
    """Reuse the loaded recognizers across crops. Each action emits one attested string."""

    def __init__(self, engines, policy=None, extras=None, sequence=None):
        if policy:
            spec = json.loads(policy.read_text())
            self.experts = spec["experts"]
            self.weights = spec["weights"]
        else:
            self.experts = ["small"]
            self.weights = None
        if not self.experts or len(self.experts) != len(set(self.experts)):
            raise ValueError("expected a distinct set of readers")
        paths = {"small": engines / "rec", "tiny": engines / "rec-quick"}
        if extras:
            paths.update(
                medium=extras / "PP-OCRv6_medium_rec_onnx",
                english=extras / "en_PP-OCRv5_mobile_rec_onnx",
            )
        self.readers = {}
        self.pins = {}
        for name in self.experts:
            if name in ("ar", "ctc"):
                if not sequence:
                    raise ValueError("provide the OpenOCRv2 model path")
                if __package__:
                    from .sequence import PINS, SequenceReader
                else:
                    from sequence import PINS, SequenceReader
                self.readers[name] = SequenceReader(sequence, name)
                self.pins[name] = PINS[name][-1]
                continue
            base = "small" if name in ("contrast", "edge", "wide") else name
            if base not in paths:
                raise ValueError(f"missing reader configuration for {name}")
            if base not in self.readers:
                self.readers[base] = LineReader(paths[base])
                self.pins[base] = digest(paths[base] / "inference.onnx")

    def read(self, image):
        obs = []
        for name in self.experts:
            try:
                if name in ("edge", "contrast"):
                    item = self.readers["small"].read(view(image, name))
                elif name == "wide":
                    item = self.readers["small"].batch([image], 1.45)[0]
                else:
                    item = self.readers[name].read(image)
            except Exception as exc:  # noqa: BLE001
                item = dict(text="", confidence=0.0, floor=0.0, error=type(exc).__name__)
            obs.append(dict(item, reader=name))
        choice = (
            pick(obs, self.weights) if self.weights is not None else (0 if obs[0]["text"] else None)
        )
        return dict(
            text=obs[choice]["text"] if choice is not None else "",
            selected=self.experts[choice] if choice is not None else None,
            needs_review=choice is None
            or len({o["text"] for o in obs}) > 1
            or obs[choice]["confidence"] < 0.85,
            observations=obs,
            models=self.pins,
        )


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("image", type=Path)
    p.add_argument("engines", type=Path)
    p.add_argument("--policy", type=Path)
    p.add_argument("--extras", type=Path)
    p.add_argument("--sequence", type=Path)
    a = p.parse_args()
    with Image.open(a.image) as source:
        rgb = flatten(source)
    result = Committee(a.engines, a.policy, a.extras, a.sequence).read(rgb)
    print(
        json.dumps(dict(result, source_sha256=digest(a.image)), ensure_ascii=False, allow_nan=False)
    )


if __name__ == "__main__":
    main()
