"""Optional local line models. Requires a verified OpenOCRv2 checkout and CPU PyTorch."""

import argparse
import hashlib
import importlib.util
import json
import math
import time
from itertools import islice
from pathlib import Path

import numpy as np

if __package__:
    from .assets import sequence_recipe
    from .capture import digest
    from .lines import visible
    from .recognize import blocks, failed, inputs, new_output, write_block
else:
    from assets import sequence_recipe
    from capture import digest
    from lines import visible
    from recognize import blocks, failed, inputs, new_output, write_block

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


def observation(item, model):
    try:
        text, score = item
        if isinstance(text, str) and math.isfinite(score):
            return dict(text=text, confidence=float(score), error=False, model=model)
    except (TypeError, ValueError, OverflowError):
        return None
    return None


def resolve_item(item, retry, model, variant, reason="invalid_evidence"):
    """Retry one malformed or nonfinite sequence output, retaining unresolved AR empties."""
    obs = observation(item, model)
    if obs is not None:
        return obs
    try:
        single = retry()
        obs = observation(single, model)
        if obs is None:
            # AR returns ("", NaN) for both an empty decode and a failed
            # microbatch. The caller cannot distinguish those outcomes.
            if variant == "ar" and single[0] == "":
                obs = dict(text="", confidence=0.0, unresolved=True, error=False)
            else:
                obs = failed("invalid_evidence")
    except Exception as exc:  # noqa: BLE001
        obs = failed(type(exc).__name__)
    obs.update(model=model, retried=True, retry_reason=reason)
    return obs


class SequenceReader:
    def __init__(self, folder, variant):
        import torch
        from safetensors.torch import load_file

        if variant not in PINS:
            raise ValueError("Unknown sequence reader")
        torch.set_num_threads(1)
        source = folder / f"modeling_openocrv2_rec_{variant}.py"
        params = folder / f"rec_{variant}"
        config = params / "config.json"
        weights = params / "model.safetensors"
        payload = source.read_bytes()
        config_bytes = config.read_bytes()
        hashes = (
            hashlib.sha256(payload).hexdigest(),
            hashlib.sha256(config_bytes).hexdigest(),
            digest(weights),
        )
        settings = sequence_recipe(variant)
        if hashes != PINS[variant] or hashes != tuple(
            settings[k] for k in ("code", "config", "weights")
        ):
            raise ValueError("Review the reader version and checkpoint hashes")
        spec = importlib.util.spec_from_file_location(source.stem, source)
        code = importlib.util.module_from_spec(spec)
        # Execute only the exact, source-pinned bytes. Ignore local bytecode caches.
        exec(compile(payload, str(source), "exec"), code.__dict__)  # noqa: S102
        self.variant = variant
        self.name = "OpenOCRv2-" + variant
        net = getattr(code, f"OpenOCRv2Rec{variant.upper()}Model")
        self.model = net(code.OpenOCRv2RecConfig(**json.loads(config_bytes)))
        self.model.load_state_dict(load_file(weights), strict=True)
        self.model.eval()

    def _infer(self, frames):
        out = self.model.recognize(frames, batch_size=32, micro_batch_size=8)
        if len(out) != len(frames):
            raise ValueError("Incomplete sequence recognition batch")
        return out

    def batch(self, images):
        frames = [np.ascontiguousarray(np.asarray(visible(im))[:, :, ::-1]) for im in images]
        if not frames:
            return []
        try:
            batch = self._infer(frames)
        except Exception as exc:  # noqa: BLE001
            # The whole batch gets a singleton retry. Keep the original error type.
            reason = type(exc).__name__
            batch = [None] * len(frames)
        else:
            reason = "invalid_evidence"
        return [
            resolve_item(
                item, lambda im=frame: self._infer([im])[0], self.name, self.variant, reason
            )
            for frame, item in zip(frames, batch, strict=True)
        ]

    def read(self, image):
        return self.batch([image])[0]


def sequence_block(model, block):
    valid = [im for im, _, error in block if not error]
    results = iter(model.batch(valid)) if valid else iter(())
    return [failed(error) if error else next(results) for _, _, error in block]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("model", type=Path)
    p.add_argument("variant", choices=sorted(PINS))
    p.add_argument("source", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--limit", type=int)
    opt = p.parse_args()
    if opt.limit is not None and opt.limit < 1:
        p.error("limit must be positive")
    model = SequenceReader(opt.model, opt.variant)
    paths = islice(inputs(opt.source), opt.limit)
    settings = sequence_recipe(opt.variant)
    started = time.monotonic()
    count = 0
    with new_output(opt.out) as f:
        for block in blocks(paths):
            observations = sequence_block(model, block)
            write_block(f, block, observations, settings)
            count += len(block)
            print(
                model.name,
                count,
                sum(bool(v["error"]) for v in observations),
                round(time.monotonic() - started, 3),
                flush=True,
            )


if __name__ == "__main__":
    main()
