"""Compile and fit the CPU reader on locally installed fonts."""

import argparse
import hashlib
import json
import shutil
import subprocess
import sys
from pathlib import Path

import numpy as np
from backend import CLASSES, DIM, FloatPtr, load_library
from PIL import Image, ImageDraw, ImageFilter, ImageFont

SOURCE = Path(__file__).resolve().parent
DEFAULT_FONTS = Path("/usr/share/fonts/truetype")


def fonts(root: Path = DEFAULT_FONTS, baseline: bool = False) -> list[Path]:
    paths = []
    styles = (".ttf", "-Regular.ttf", "-Bold.ttf")
    if not baseline:
        styles += ("-Italic.ttf", "-Oblique.ttf")
    for family in (
        "dejavu/DejaVuSans",
        "dejavu/DejaVuSerif",
        "dejavu/DejaVuSansMono",
        "liberation/LiberationSans",
        "liberation/LiberationSerif",
        "liberation/LiberationMono",
        "open-sans/OpenSans",
        "noto/NotoSans",
    ):
        for suffix in styles:
            path = root / (family + suffix)
            if path.is_file():
                paths.append(path)
    for family in ("NimbusSans", "NimbusRoman", "NimbusMonoPS", "NimbusSansNarrow"):
        path = root.parent / "opentype/urw-base35" / f"{family}-Regular.otf"
        if path.is_file():
            paths.append(path)
    for family in ("jost", "roboto", "lora", "ibm-plex-sans", "poppins"):
        paths.extend(sorted((root / "artifacts" / family).glob("*_400Regular.ttf")))
    if not baseline:
        for family in ("jost", "roboto", "lora", "ibm-plex-sans", "poppins"):
            paths.extend(sorted((root / "artifacts" / family).glob("*_700Bold.ttf")))
    return paths


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def compile_reader(directory: Path, baseline: bool = False) -> None:
    compiler = shutil.which("cc")
    if compiler is None:
        raise RuntimeError("Training needs a C11 compiler named cc")
    subprocess.run(  # noqa: S603
        [
            compiler,
            "-std=c11",
            *(["-DMO_BASELINE"] if baseline else []),
            "-O3",
            "-ffp-contract=off",
            "-fPIC",
            "-dynamiclib" if sys.platform == "darwin" else "-shared",
            str(SOURCE / "optical.c"),
            "-lm",
            "-o",
            str(directory / "optical.so"),
        ],
        check=True,
    )


def samples(lib, paths: list[Path], baseline: bool = False) -> np.ndarray:
    settings = [
        (14, "H", 0),
        (19, "Hj", 0.45),
        (24, "", 0.65),
        (30, "Hx", 0),
        (37, "x", 0.4),
        (43, "Hg", 0),
    ]
    if not baseline:
        settings.extend([(22, "H", 0.55), (28, "Xj", 0.8)])
    rows = np.empty((CLASSES, len(paths) * len(settings), DIM), np.float32)
    for j, path in enumerate(paths):
        for k, (size, context, blur) in enumerate(settings):
            face = ImageFont.truetype(str(path), size, layout_engine=ImageFont.Layout.BASIC)
            for i in range(CLASSES):
                symbol = chr(i + 33)
                canvas = Image.new("L", (2 * size, 2 * size), 255)
                x, y = size // 3, size + size // 4
                ImageDraw.Draw(canvas).text((x, y), symbol, fill=0, font=face, anchor="ls")
                if blur:
                    canvas = canvas.filter(ImageFilter.GaussianBlur(blur))
                _, top, _, bottom = face.getbbox(context + symbol, anchor="ls")
                result = rows[i, j * len(settings) + k]
                ok = lib.mo_train_sample(
                    canvas.tobytes(),
                    *canvas.size,
                    top + y,
                    bottom + y,
                    result.ctypes.data_as(FloatPtr),
                )
                if ok != 1:
                    raise ValueError(f"Cannot render {symbol!r} at {size}px in {path}")
    return rows.astype(np.float64)


def centroids(rows: np.ndarray, count: int) -> np.ndarray:
    # Deterministic farthest-first seeding. Empty clusters keep their old centroid.
    centers = [rows.mean(axis=0)]
    distances = np.full(len(rows), np.inf)
    while len(centers) < count:
        distances = np.minimum(distances, ((rows - centers[-1]) ** 2).sum(axis=1))
        centers.append(rows[distances.argmax()])
    for _ in range(8):
        clusters = ((rows[:, None] - np.array(centers)) ** 2).sum(axis=-1).argmin(axis=1)
        for i in range(count):
            members = rows[clusters == i]
            if len(members):
                centers[i] = members.mean(axis=0)
    return np.array(centers)


def train(directory: Path, paths: list[Path], baseline: bool = False) -> None:
    if not paths:
        raise ValueError("Supply paths to local Latin .ttf or .otf files")
    directory.mkdir(parents=True, exist_ok=True)
    for name in ("optical.so", "parameters.npz", "identity.json"):
        if (directory / name).exists() or (directory / name).is_symlink():
            raise FileExistsError(f"Use a fresh model directory. Found {name}.")
    compile_reader(directory, baseline)
    rows = samples(load_library(directory), paths, baseline)
    x = rows.reshape(-1, DIM)
    gram = x.T @ x + 10 * np.eye(DIM)
    linear = np.linalg.solve(gram, rows.sum(axis=1).T).T
    templates = np.stack([centroids(section, 10) for section in rows])
    np.savez(
        directory / "parameters.npz", linear=linear.astype("f"), templates=templates.astype("f")
    )
    write_manifest(directory, paths, len(x), baseline)


def write_manifest(
    directory: Path, paths: list[Path], sample_count: int, baseline: bool = False
) -> None:
    identity = {
        "fonts": [{"name": p.name, "sha256": digest(p)} for p in paths],
        "samples": sample_count,
        "mode": "baseline_with_repair" if baseline else "expanded",
        "source": {
            f: digest(SOURCE / f) for f in ("train.py", "optical.c", "optical.h", "backend.py")
        },
    }
    (directory / "identity.json").write_text(json.dumps(identity, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("fonts", nargs="*", type=Path)
    parser.add_argument(
        "--baseline",
        action="store_true",
        help="Original training and recognition settings with recovery on failure",
    )
    args = parser.parse_args()
    train(args.directory, args.fonts or fonts(baseline=args.baseline), args.baseline)
