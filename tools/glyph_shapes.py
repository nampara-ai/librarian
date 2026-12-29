"""The network of `parse/cipher/shape.rs`: the likelihood of each character for the
drawing of a glyph, learned from the fonts of Fontsource.

    python tools/glyph_shapes.py fetch FOLDER         the packages of glyph_shapes.txt
    python tools/glyph_shapes.py draw FOLDER GLYPHS   the glyphs of the fonts, .npz
    python tools/glyph_shapes.py train GLYPHS NET     the network, .npz
    python tools/glyph_shapes.py write NET TABLE      the file of the program

`fetch` needs the network and nothing else, `draw` needs fonttools and brotli, and the
last three need numpy. Every eighth family of letters and every sixth file of the other
signs is kept from the training and serves as a test after each round. The test chooses
nothing: the number of rounds is fixed, and the network of the last round is kept."""

import base64
import contextlib
import hashlib
import io
import math
import pathlib
import random
import re
import struct
import sys
import tarfile
import time
import urllib.request
import zlib

LIST = pathlib.Path(__file__).with_suffix(".txt")
# The cells of a drawing in each direction, and the numbers beside them.
CELLS = 20
PROPORTIONS = 12
HIDDEN = 160
ROUNDS = 12
BATCH = 256
# The drawings of other signs that are taken from one font.
OTHERS = 260


def span(first: int, last: int, without: tuple[int, ...] = ()) -> str:
    return "".join(chr(c) for c in range(first, last) if c not in without)


LATIN = span(33, 127) + "¡¢£¤¥§©«®°±´µ¶·¸º»¼½¾¿" + span(0xC0, 0x100)
DIGRAPHS = (0x132, 0x133, 0x138, 0x13F, 0x140, 0x149, 0x17F)
EXTENDED = span(0x100, 0x180, DIGRAPHS) + "ȘșȚțẞ"
SIGNS = "–—‘’‚“”„†‡•…‰‹›⁄€™−≤≥≠≈∞√∂∑∏∫◊ªΩπ\ufb00\ufb01\ufb02\ufb03\ufb04"  # noqa: RUF001
GREEK = "ΓΔΘΛΞΠΣΦΨΩαβγδεζηθικλμνξπρςστυφχψωάέήίύώόΆΈΉΊΌΎΏϊϋΐΰ"  # noqa: RUF001
CYRILLIC = "БГДЖЗИЙЛПФЦЧШЩЪЫЬЭЮЯбвгджзийклмнптфцчшщъыьэюяЁёЂЃЄІЇЈЉЊЋЌЎЏђѓєіїјљњћќўџҐґУ"  # noqa: RUF001
# Characters of the same look are one class.
SAME = dict(
    zip(
        "ΑΒΕΖΗΙΚΜΝΟΡΤΥΧονμκГПΦΩАВЕКМНОРСТХаеорсухЅѕІіЈјїЇёЁќ−˙⁄Ά",  # noqa: RUF001
        "ABEZHIKMNOPTYXovµкΓΠФΩABEKMHOPCTXaeopcyxSsIiJjïÏëËќ–·/Ά",  # noqa: RUF001
        strict=True,
    )
)
KNOWN = LATIN + EXTENDED + SIGNS + GREEK + CYRILLIC
CLASSES = list(dict.fromkeys(SAME.get(c, c) for c in KNOWN + "".join(SAME)))


def packages() -> list[list[str]]:
    lines = LIST.read_text(encoding="utf-8").splitlines()
    return [line.split() for line in lines if line and not line.startswith("#")]


def fetch(folder: pathlib.Path) -> None:
    letters = re.compile(r"-(latin|latin-ext|greek|cyrillic)-(400|700)-(normal|italic)\.woff2$")
    others = re.compile(r"-(400|700)-normal\.woff2$")
    known = r"-(latin|latin-ext|vietnamese|greek|cyrillic|cyrillic-ext|\d+)-(400|700)-"
    for name, version, _, kind, count, digest in packages():
        url = f"https://registry.npmjs.org/@fontsource/{name}/-/{name}-{version}.tgz"
        with urllib.request.urlopen(url, timeout=90) as answer:  # noqa: S310
            package = answer.read()
        sha = base64.b64encode(hashlib.sha512(package).digest()).decode()
        if digest != "sha512-" + sha:
            raise SystemExit(f"{name}: not the package of the list")
        target = folder / kind / name if kind == "letters" else folder / kind
        target.mkdir(parents=True, exist_ok=True)
        taken = 0
        with tarfile.open(fileobj=io.BytesIO(package)) as files:
            for item in files:
                file = pathlib.PurePosixPath(item.name)
                wanted = letters if kind == "letters" else others
                if file.parent.name != "files" or not wanted.search(file.name):
                    continue
                if kind == "other" and re.search(known, file.name):
                    continue
                if source := files.extractfile(item):
                    (target / file.name).write_bytes(source.read())
                    taken += 1
        if taken != int(count):
            raise SystemExit(f"{name}: {taken} files in place of {count}")


def outline(glyphs, name: str) -> list:
    """The strokes of a glyph as straight lines."""
    from fontTools.pens.basePen import BasePen

    class Lines(BasePen):
        def __init__(self) -> None:
            super().__init__(glyphs)
            self.lines = []
            self.at = self.start = (0.0, 0.0)

        def _moveTo(self, to) -> None:
            self.at = self.start = to

        def _lineTo(self, to) -> None:
            self.lines.append((self.at, to))
            self.at = to

        def _curveToOne(self, b, c, d) -> None:
            a = self.at
            for k in range(1, 6):
                t = k / 5
                u = 1 - t
                self._lineTo(
                    tuple(
                        u * u * u * a[i]
                        + 3 * u * u * t * b[i]
                        + 3 * u * t * t * c[i]
                        + t * t * t * d[i]
                        for i in (0, 1)
                    )
                )

        def _qCurveToOne(self, b, c) -> None:
            a = self.at
            for k in range(1, 6):
                t = k / 5
                u = 1 - t
                self._lineTo(tuple(u * u * a[i] + 2 * u * t * b[i] + t * t * c[i] for i in (0, 1)))

        def _closePath(self) -> None:
            if self.at != self.start:
                self._lineTo(self.start)

        _endPath = _closePath

    pen = Lines()
    glyphs[name].draw(pen)
    return pen.lines


def cage(lines: list) -> tuple | None:
    xs = [p[0] for line in lines for p in line]
    ys = [p[1] for line in lines for p in line]
    return (min(xs), min(ys), max(xs), max(ys)) if xs else None


def drawing(lines: list, box: tuple) -> list[float]:
    """The share of each cell that the glyph covers, from the top row to the last."""
    n = CELLS
    wide, high = max(box[2] - box[0], 1e-6), max(box[3] - box[1], 1e-6)
    row_size = n + 1
    acc = [0.0] * (row_size * n + 2)
    for (x0, y0), (x1, y1) in lines:
        x0, x1 = (x0 - box[0]) / wide * n, (x1 - box[0]) / wide * n
        y0, y1 = (box[3] - y0) / high * n, (box[3] - y1) / high * n
        if y0 == y1:
            continue
        sign = 1.0
        if y0 > y1:
            x0, y0, x1, y1 = x1, y1, x0, y0
            sign = -1.0
        slope = (x1 - x0) / (y1 - y0)
        for row in range(max(0, int(y0)), min(n, math.ceil(y1))):
            top, end = max(y0, row), min(y1, row + 1)
            dy = end - top
            if dy <= 0:
                continue
            xa, xb = x0 + (top - y0) * slope, x0 + (end - y0) * slope
            if xa > xb:
                xa, xb = xb, xa
            xa, xb = min(max(xa, 0.0), n), min(max(xb, 0.0), n)
            i0 = min(int(xa), n - 1)
            i1 = max(math.ceil(xb), i0 + 1)
            base = row * row_size
            s = sign * dy
            if i1 <= i0 + 1:
                m = (xa + xb) / 2 - i0
                acc[base + i0] += s * (1 - m)
                acc[base + i0 + 1] += s * m
            else:
                k = 1 / (xb - xa)
                f = xa - i0
                a0 = 0.5 * k * (1 - f) ** 2
                acc[base + i0] += s * a0
                g = xb - i1 + 1
                am = 0.5 * k * g * g
                if i1 == i0 + 2:
                    acc[base + i0 + 1] += s * (1 - a0 - am)
                else:
                    a1 = k * (1.5 - f)
                    acc[base + i0 + 1] += s * (a1 - a0)
                    for x in range(i0 + 2, i1 - 1):
                        acc[base + x] += s * k
                    a2 = a1 + (i1 - i0 - 3) * k
                    acc[base + i1 - 1] += s * (1 - a2 - am)
                acc[base + i1] += s * am
    out = []
    for row in range(n):
        total = 0.0
        for x in range(n):
            total += acc[row * row_size + x]
            out.append(min(abs(total), 1.0))
    return out


class Glyphs:
    def __init__(self) -> None:
        self.cells, self.sizes, self.files = [], [], []

    def add(self, glyphs, name: str, em: int, least: float, file: int) -> bool:
        """Whether the glyph has a drawing of more than the least size."""
        import numpy as np

        lines = None
        with contextlib.suppress(Exception):
            lines = outline(glyphs, name)
        box = cage(lines) if lines else None
        if not box or box[2] - box[0] <= least * em or box[3] - box[1] <= least * em:
            return False
        cells = np.round(np.array(drawing(lines, box)) * 255).astype(np.uint8)
        self.cells.append(cells)
        self.sizes.append([v / em for v in box] + [glyphs[name].width / em])
        self.files.append(file)
        return True


def draw(folder: pathlib.Path, target: pathlib.Path) -> None:
    import numpy as np
    from fontTools.ttLib import TTFont

    at = {c: i for i, c in enumerate(CLASSES)}
    sources = sorted(set(KNOWN) | set(SAME))
    letters, classes = Glyphs(), []
    # The order counts in the training: that of the whole path, where `-` precedes `/`.
    files = sorted((folder / "letters").glob("*/*.woff2"), key=str)
    for number, file in enumerate(files):
        font = TTFont(file, lazy=True)
        table, glyphs, em = font.getBestCmap(), font.getGlyphSet(), font["head"].unitsPerEm
        for c in sources:
            name = table.get(ord(c))
            if name and letters.add(glyphs, name, em, 0.0, number):
                classes.append(at[SAME.get(c, c)])
    # Signs that are none of the classes.
    chance = random.Random(1)  # noqa: S311
    others = Glyphs()
    for number, file in enumerate(sorted((folder / "other").glob("*.woff2"))):
        font = TTFont(file, lazy=True)
        glyphs, em = font.getGlyphSet(), font["head"].unitsPerEm
        known = {g for u, g in font.getBestCmap().items() if chr(u) in sources or u < 0x250}
        names = [g for g in font.getGlyphOrder() if g not in known]
        chance.shuffle(names)
        for name in names[:OTHERS]:
            others.add(glyphs, name, em, 0.03, number)
    np.savez(
        target,
        cells=np.array(letters.cells),
        sizes=np.array(letters.sizes, np.float32),
        classes=np.array(classes, np.int16),
        files=np.array(letters.files, np.int16),
        families=np.array([file.parent.name for file in files]),
        other_cells=np.array(others.cells),
        other_sizes=np.array(others.sizes, np.float32),
        other_files=np.array(others.files, np.int16),
    )
    print(len(letters.cells), "letters", len(others.cells), "other signs")


def train(source: pathlib.Path, target: pathlib.Path) -> None:
    import numpy as np

    chance = np.random.default_rng(3)
    g = np.load(source)
    count = len(CLASSES) + 1
    kept = np.array([zlib.crc32(f.encode()) % 8 == 0 for f in g["families"]])[g["files"]]
    rest = g["other_files"] % 6 == 0
    none = np.full(len(rest), count - 1)
    cells = np.concatenate([g["cells"][~kept], g["other_cells"][~rest]])
    sizes = np.concatenate([g["sizes"][~kept], g["other_sizes"][~rest]])
    truth = np.concatenate([g["classes"][~kept].astype(int), none[~rest]])
    tests = {
        "letters": (g["cells"][kept], g["sizes"][kept], g["classes"][kept].astype(int)),
        "other signs": (g["other_cells"][rest], g["other_sizes"][rest], none[rest]),
    }

    def features(cells, sizes, varied: bool):
        x = cells.astype(np.float32) / 255
        if varied:
            x = x ** np.exp(chance.uniform(-0.7, 0.7, (len(x), 1))).astype(np.float32)
        left, bottom, right, top, advance = sizes.T
        if varied:
            v = chance.uniform(0.9, 1.12, len(left))
            h = chance.uniform(0.88, 1.15, len(left))
            left, right, advance, bottom, top = (
                left * h,
                right * h,
                advance * h,
                bottom * v,
                top * v,
            )
        wide, high = right - left, top - bottom
        proportions = [
            wide,
            high,
            bottom,
            top,
            left,
            advance - right,
            np.log(np.maximum(wide, 0.01) / np.maximum(high, 0.01)) * 0.5,
            np.tanh(8 * bottom),
            np.tanh(8 * (top - 0.6)),
            np.tanh(20 * bottom),
            np.tanh(20 * (high - 0.15)),
            np.tanh(20 * (wide - 0.15)),
        ]
        return np.concatenate([x * 2 - 1, np.stack(proportions, 1).astype(np.float32) * 3], 1)

    def start(a: int, b: int):
        return (chance.standard_normal((a, b)) * np.sqrt(2 / a)).astype(np.float32)

    net = {"A": start(CELLS * CELLS + PROPORTIONS, HIDDEN), "a": np.zeros(HIDDEN, np.float32)}
    net |= {"B": start(HIDDEN, HIDDEN), "b": np.zeros(HIDDEN, np.float32)}
    net |= {"K": start(HIDDEN, count) * 0.3, "k": np.zeros(count, np.float32)}

    def forward(x, drop: float = 0.0):
        first = np.maximum(x @ net["A"] + net["a"], 0)
        mask = 1.0
        if drop:
            mask = (chance.random(first.shape) > drop).astype(np.float32) / (1 - drop)
            first = first * mask
        second = np.maximum(first @ net["B"] + net["b"], 0)
        z = second @ net["K"] + net["k"]
        e = np.exp(z - z.max(1, keepdims=True))
        return first, mask, second, e / e.sum(1, keepdims=True)

    weight = (1 / np.sqrt(np.maximum(np.bincount(truth, minlength=count), 1)))[truth]
    mean = {k: np.zeros_like(v) for k, v in net.items()}
    square = {k: np.zeros_like(v) for k, v in net.items()}
    step, steps = 0, ROUNDS * (len(cells) // BATCH)
    row = np.arange(BATCH)
    for turn in range(ROUNDS):
        began = time.time()
        order = chance.permutation(len(cells))
        for i in range(0, len(cells) - BATCH, BATCH):
            j = order[i : i + BATCH]
            x, y = features(cells[j], sizes[j], True), truth[j]
            first, mask, second, p = forward(x, 0.1)
            step += 1
            d = p.copy()
            d[row, y] -= 0.95
            d -= 0.05 / count
            d *= (weight[j] / weight[j].mean() / BATCH)[:, None]
            d = d.astype(np.float32)
            slope = {"K": second.T @ d, "k": d.sum(0)}
            back = (d @ net["K"].T) * (second > 0)
            slope |= {"B": first.T @ back, "b": back.sum(0)}
            back = (back @ net["B"].T) * (first > 0) * mask
            slope |= {"A": x.T @ back, "a": back.sum(0)}
            rate = 2e-3 * 0.5 * (1 + np.cos(np.pi * step / steps)) + 1e-6
            for k in net:
                mean[k] = 0.9 * mean[k] + 0.1 * slope[k]
                square[k] = 0.999 * square[k] + 0.001 * slope[k] ** 2
                root = np.sqrt(square[k] / (1 - 0.999**step)) + 1e-8
                net[k] -= rate * (mean[k] / (1 - 0.9**step)) / root
                if k.isupper():
                    net[k] *= 1 - rate * 0.01
        right = {
            n: forward(features(x, m, False))[3].argmax(1) == y for n, (x, m, y) in tests.items()
        }
        shares = "  ".join(f"{name} {hit.mean():.4f}" for name, hit in right.items())
        print(turn + 1, f"{time.time() - began:.0f} s ", shares, flush=True)
    np.savez(target, classes=np.array(CLASSES), **net)


def write(source: pathlib.Path, target: pathlib.Path) -> None:
    """The classes, then each matrix by its outputs, 8 bits and one scale for each."""
    import numpy as np

    net = np.load(source)
    classes = "".join(net["classes"]).encode()
    out = [struct.pack("<H", len(classes)), classes]
    for weights, bias in ("Aa", "Bb", "Kk"):
        m = net[weights].T.astype(np.float32)
        scale = np.abs(m).max(1) / 127
        scale[scale == 0] = 1
        small = np.round(m / scale[:, None]).astype(np.int8)
        out += [struct.pack("<HH", *m.shape), scale.astype("<f4").tobytes()]
        out += [net[bias].astype("<f4").tobytes(), small.tobytes()]
    target.write_bytes(b"".join(out))


def main() -> None:
    task, *paths = sys.argv[1:]
    {"fetch": fetch, "draw": draw, "train": train, "write": write}[task](*map(pathlib.Path, paths))


if __name__ == "__main__":
    main()
