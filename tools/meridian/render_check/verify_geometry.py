"""Exercise integer output areas and tile bounds without rendering or model calls."""

import math
import random

from dpi_compare import CAP, fit_scale, tile_windows


def main():
    rng = random.Random(20270101)  # noqa: S311
    cap_active = 0
    soft_excesses = 0
    n = 50000
    for _ in range(n):
        w, h = [10 ** rng.uniform(-1, 5.999) for j in range(2)]
        dpi = rng.choice([72, 144, 180, 216, 300, 600])
        soft = min(dpi / 72, math.sqrt(CAP / (w * h)), 12000 / max(w, h))
        sw, sh = math.ceil(w * soft), math.ceil(h * soft)
        cap_active += int(soft < dpi / 72)
        soft_excesses += int(sw * sh > CAP or max(sw, sh) > 12000)
        scale = fit_scale(w, h, dpi)
        x, y = math.ceil(w * scale), math.ceil(h * scale)
        assert 0 < scale <= soft
        assert 0 < x * y <= CAP and max(x, y) <= 12000
        if sw * sh <= CAP and max(sw, sh) <= 12000:
            assert scale == soft

    for w, h in [(0, 300), (600, float("inf")), (-1, 852), (608, float("nan"))]:
        try:
            fit_scale(w, h)
        except ValueError:
            continue
        raise AssertionError("accepted invalid dimensions")
    for w, h in [(6840, 4680), (7000, 1600), (2100, 2120), (821, 7211), (1, 1)]:
        total = 0
        for (x, y, r, b), (left, top, right, bottom) in tile_windows(w, h):
            assert 0 <= left <= x < r <= right <= w
            assert 0 <= top <= y < b <= bottom <= h
            assert (right - left) * (bottom - top) <= CAP
            total += (r - x) * (b - y)
        assert total == w * h

    print(
        f"{n} checks passed. Soft limits active on {cap_active}. "
        f"Integer geometry exceeded a soft limit on {soft_excesses}."
    )


if __name__ == "__main__":
    main()
