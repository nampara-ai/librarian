"""Pinned local recognition assets and reproducible preprocessing settings."""

import hashlib
import json
from functools import lru_cache
from pathlib import Path

HERE = Path(__file__).resolve().parent
NATIVE = HERE.parents[1] / "crates/librarian-native/src/engine-assets.json"
EXTRAS = HERE / "model-sources.json"

# The first field identifies the network. The remaining fields specify its view.
VIEWS = {
    "small": ("small", "original", 1.0),
    "tiny": ("tiny", "original", 1.0),
    "medium": ("medium", "original", 1.0),
    "english": ("english", "original", 1.0),
    "contrast": ("small", "contrast", 1.0),
    "edge": ("small", "edge", 1.0),
    "wide": ("small", "original", 1.45),
}
EXTRA_FOLDERS = {
    "medium": "PP-OCRv6_medium_rec_onnx",
    "english": "en_PP-OCRv5_mobile_rec_onnx",
}


@lru_cache(maxsize=1)
def model_pins():
    names = {"rec": "small", "rec-quick": "tiny", "det": "detector"}
    pairs = {}
    for entry in json.loads(NATIVE.read_bytes())["common"]:
        folder = entry["folder"]
        if folder in names:
            config = next(p for p in entry["parts"] if p["path"] == "inference.yml")
            pairs[names[folder]] = (entry["sha256"], config["sha256"])
    source = json.loads(EXTRAS.read_bytes())
    for name, folder in EXTRA_FOLDERS.items():
        files = source[folder]["files"]
        pairs[name] = (files["inference.onnx"], files["inference.yml"])
    return pairs


def verified_pair(folder, expected=None):
    """Return the checked bytes so inference and provenance use the same snapshot."""
    folder = Path(folder)
    model = (folder / "inference.onnx").read_bytes()
    config = (folder / "inference.yml").read_bytes()
    observed = (hashlib.sha256(model).hexdigest(), hashlib.sha256(config).hexdigest())
    for name, pin in model_pins().items():
        if observed == pin and (expected == name or (expected is None and name != "detector")):
            return name, model, config
    raise ValueError(f"Model and configuration do not match a pinned {expected or 'reader'} pair")


def recipe(model, transform="original", stretch=1.0, pad=64):
    net, config = model_pins()[model]
    return {
        "kind": "direct_ctc.1",
        "weights": net,
        "config": config,
        "view": transform,
        "stretch": stretch,
        "pad": pad,
    }


def sequence_recipe(name):
    files = json.loads(EXTRAS.read_bytes())["OpenOCRv2"]["files"]
    return {
        "kind": "sequence.1",
        "weights": files[f"rec_{name}/model.safetensors"],
        "config": files[f"rec_{name}/config.json"],
        "code": files[f"modeling_openocrv2_rec_{name}.py"],
    }


def expected_recipe(name):
    if name in VIEWS:
        return recipe(*VIEWS[name])
    if name in ("ar", "ctc"):
        return sequence_recipe(name)
    raise ValueError(f"Unsupported runtime reader {name!r}")
