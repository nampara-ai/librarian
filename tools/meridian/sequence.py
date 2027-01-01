"""Optional local line models. Requires a verified OpenOCRv2 checkout and CPU PyTorch."""

import argparse
import importlib.util
import json
import math
import time
from pathlib import Path

import numpy as np
from PIL import Image

if __package__:
    from .capture import digest, flatten
    from .recognize import inputs
else:
    from capture import digest, flatten
    from recognize import inputs

REVISION = "e315659c76f611c02b1062e11cc95d4d71aab605"
PINS = {
    "ar": (
        "f540cc03116f7a9111eacf1397aad84a515014449792ea061b986013217ca5ed",
        "2d2ddacc0ccf79b3c3c660176426705038cec8f868dd81d8a8c79b7065593ce4",
        "a7b3c3276dcb7e2341da435e38ce878b986b19174e9e61ab7c3c347f02f3b0a1",
    ),
    "ctc": (
        "46f60ad2ca0813c50cedc47466bf1d3f0e5aa27b16adf9f6c90b02e98e1af542",
        "e74fda3c8a98ff632346cd9edda1cf494147bf757d3eff0fc2b227c987a2f8a0",
        "6fc673c155236dcd019e93569ad42a09eebca6f657296afd8d4e61f5a925d2aa",
    ),
}


class SequenceReader:
    def __init__(self, folder, variant):
        import torch
        from safetensors.torch import load_file

        torch.set_num_threads(1)
        source = folder / f"modeling_openocrv2_rec_{variant}.py"
        params = folder / f"rec_{variant}"
        config = params / "config.json"
        weights = params / "model.safetensors"
        if tuple(digest(p) for p in (source, config, weights)) != PINS[variant]:
            raise ValueError("Review the reader version and checkpoint hashes")
        spec = importlib.util.spec_from_file_location(source.stem, source)
        code = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(code)
        self.name = "OpenOCRv2-" + variant
        net = getattr(code, f"OpenOCRv2Rec{variant.upper()}Model")
        self.model = net(code.OpenOCRv2RecConfig(**json.loads(config.read_text())))
        self.model.load_state_dict(load_file(weights), strict=True)
        self.model.eval()

    def batch(self, images):
        frames = [np.ascontiguousarray(np.asarray(im.convert("RGB"))[:, :, ::-1]) for im in images]
        out = self.model.recognize(frames, batch_size=32, micro_batch_size=8)
        return [
            dict(
                text=t,
                confidence=float(score) if math.isfinite(score) else 0.0,
                error=not math.isfinite(score),
                model=self.name,
            )
            for t, score in out
        ]

    def read(self, image):
        return self.batch([image])[0]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("model", type=Path)
    p.add_argument("variant", choices=sorted(PINS))
    p.add_argument("source", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--limit", type=int)
    opt = p.parse_args()
    model = SequenceReader(opt.model, opt.variant)
    paths = list(inputs(opt.source))[: opt.limit]
    started = time.monotonic()
    opt.out.parent.mkdir(exist_ok=True, parents=True)
    with opt.out.open("x") as f:
        for start in range(0, len(paths), 128):
            block = paths[start : start + 128]
            images = []
            for path in block:
                with Image.open(path) as original:
                    images.append(flatten(original))
            observations = model.batch(images)
            for path, r in zip(block, observations, strict=True):
                r.update(sha256=digest(path))
                f.write(json.dumps(r, ensure_ascii=False) + "\n")
            f.flush()
            print(
                model.name,
                start + len(block),
                sum(v["error"] for v in observations),
                round(time.monotonic() - started, 3),
                flush=True,
            )


if __name__ == "__main__":
    main()
