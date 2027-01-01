"""Python binding for the optical C ABI. Load a locally built, trusted directory."""

import ctypes as ct
from pathlib import Path
from statistics import median

import numpy as np
from PIL import Image

DIM = 320
CLASSES = 94
K = 5
FloatPtr = ct.POINTER(ct.c_float)


class _Glyph(ct.Structure):
    _fields_ = [
        ("x0", ct.c_int),
        ("y0", ct.c_int),
        ("x1", ct.c_int),
        ("y1", ct.c_int),
        ("id", ct.c_int * K),
        ("score", ct.c_float * K),
    ]


def load_library(directory: Path) -> ct.CDLL:
    lib = ct.CDLL(str((directory / "optical.so").resolve()))
    image = [ct.c_char_p, ct.c_int, ct.c_int]
    lib.mo_train_sample.argtypes = [*image, ct.c_int, ct.c_int, FloatPtr]
    lib.mo_train_sample.restype = ct.c_int
    lib.mo_read.argtypes = [*image, FloatPtr, FloatPtr, ct.c_int, ct.POINTER(_Glyph), ct.c_int]
    lib.mo_read.restype = ct.c_int
    if hasattr(lib, "mo_read_ex"):
        lib.mo_read_ex.argtypes = [*lib.mo_read.argtypes, ct.POINTER(ct.c_uint)]
        lib.mo_read_ex.restype = ct.c_int
    return lib


class Reader:
    """Read one horizontal line or token at a time. Margins are uncalibrated."""

    def __init__(self, directory: str | Path):
        directory = Path(directory)
        with np.load(directory / "parameters.npz", allow_pickle=False) as data:
            self._weights = np.ascontiguousarray(data["linear"], dtype=np.float32)
            self._templates = np.ascontiguousarray(data["templates"], dtype=np.float32)
        if self._weights.shape != (CLASSES, DIM):
            raise ValueError("Unexpected linear classifier shape")
        t = self._templates
        if t.ndim != 3 or t.shape[::2] != (CLASSES, DIM) or not 1 <= t.shape[1] <= 32:
            raise ValueError("Unexpected template shape")
        if not np.isfinite(t).all() or not np.isfinite(self._weights).all():
            raise ValueError("Non-finite parameters")
        self._lib = load_library(directory)

    def read(self, image: Image.Image) -> dict:
        w, h = image.size
        if not 1 <= w <= 4096 or not 1 <= h <= 512:
            raise ValueError("Expected one 1 to 4096 pixel wide, 1 to 512 pixel high crop")
        # Discard invisible color channels before any image processing.
        if "A" in image.getbands() or "transparency" in image.info:
            white = Image.new("RGBA", image.size, "white")
            image = Image.alpha_composite(white, image.convert("RGBA"))
        slots = (_Glyph * w)()
        args = (
            image.convert("L").tobytes(),
            w,
            h,
            self._weights.ctypes.data_as(FloatPtr),
            self._templates.ctypes.data_as(FloatPtr),
            self._templates.shape[1],
            slots,
            w,
        )
        flags = ct.c_uint()
        if hasattr(self._lib, "mo_read_ex"):
            size = self._lib.mo_read_ex(*args, ct.byref(flags))
        else:
            size = self._lib.mo_read(*args)
        if size < 0:
            raise RuntimeError(f"Optical reader failed with status {size}")
        if size == 0:
            return {"text": "", "glyphs": [], "margin": 0.0, "recovery": []}
        height = max(g.y1 for g in slots[:size]) - min(g.y0 for g in slots[:size])
        # A fixed-pitch face may leave large side bearings around punctuation.
        # Estimate pitch from glyph centers when the distances agree.
        centers = [(g.x0 + g.x1) / 2 for g in slots[:size]]
        step = [centers[i] - centers[i - 1] for i in range(1, size)]
        pitch = median(step) if step else 0
        fixed = len(step) >= 4 and median(abs(x - pitch) for x in step) < 0.07 * pitch
        text = []
        glyphs = []
        for i, g in enumerate(slots[:size]):
            if i:
                gap = g.x0 - slots[i - 1].x1
                boundary = step[i - 1] > 1.39 * pitch if fixed else gap > 0.36 * height
                if boundary:
                    text.append(" ")
            text.append(chr(g.id[0]))
            glyphs.append(
                {
                    "text": text[-1],
                    "box": [g.x0, g.y0, g.x1, g.y1],
                    "margin": g.score[0] - g.score[1],
                    "alternatives": [{"text": chr(g.id[k]), "score": g.score[k]} for k in range(K)],
                }
            )
        return {
            "text": "".join(text),
            "recovery": [
                name for bit, name in ((1, "segmentation"), (2, "work_limit")) if flags.value & bit
            ],
            "glyphs": glyphs,
            "margin": min(g["margin"] for g in glyphs),
        }
