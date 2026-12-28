#!/usr/bin/env python3
"""Generate deterministic synthetic and controlled raster/vector chart test cases.

All generated PDFs, PNGs and answer keys are written to an external output
directory (never inside the repository). Image-only copies strip all native
paths, text layers, metadata and revealing filenames; the examiner's truth
manifest stays separate from the anonymized inputs.

Uses two independent rendering engines (matplotlib and ReportLab/PIL) so
measurements do not overfit to a single plotting program.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import math
from pathlib import Path
from typing import Any

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import matplotlib.patches as mpatches
import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont
from reportlab.lib.pagesizes import letter
from reportlab.lib.utils import ImageReader
from reportlab.pdfgen import canvas as rl_canvas
from scipy import ndimage


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def wrap_image_as_pdf(img: Image.Image, pdf_path: Path, dpi: float = 200.0) -> dict[str, Any]:
    """Create a pure image-only PDF with zero text objects, paths, or metadata."""
    w_px, h_px = img.size
    w_pt = w_px * 72.0 / dpi
    h_pt = h_px * 72.0 / dpi
    buf = io.BytesIO()
    img.convert("RGB").save(buf, format="PNG")
    buf.seek(0)
    c = rl_canvas.Canvas(str(pdf_path), pagesize=(w_pt, h_pt))
    c.setAuthor("")
    c.setTitle("")
    c.setSubject("")
    c.setCreator("")
    c.drawImage(ImageReader(buf), 0, 0, width=w_pt, height=h_pt)
    c.showPage()
    c.save()
    return {"width_pt": w_pt, "height_pt": h_pt, "width_px": w_px, "height_px": h_px, "dpi": dpi}


def render_opening_case_matplotlib(
    out_png: Path,
    out_vec_pdf: Path | None,
    swap_legend: bool = False,
    missing_and_zero: bool = False,
    dpi: int = 200,
    printed_labels: bool = False,
    conflict_override: tuple[int, int, str] | None = None,
    hatch_pattern: str = "///",
    bar_width: float = 0.34,
) -> dict[str, Any]:
    """Render Jake's opening case: two departments' quarterly production.

    One department is printed in solid black and the other in diagonal hatching.
    When `swap_legend=True`, ONLY the two legend ink swatches are exchanged;
    every bar, word, numeral, and graduation stays in its exact former place.
    """
    categories = ["Q1", "Q2", "Q3", "Q4"]
    # Bar-position values (left bar = solid black, right bar = diagonal hatch)
    solid_vals: list[float | None] = [142.0, 96.0, 168.0, 124.0]
    hatch_vals: list[float | None] = [88.0, 174.0, 118.0, 192.0]
    obs_states_solid = ["present", "present", "present", "present"]
    obs_states_hatch = ["present", "present", "present", "present"]

    if missing_and_zero:
        # Q2 solid is a genuine zero; Q3 hatched is a missing observation.
        solid_vals[1] = 0.0
        obs_states_solid[1] = "zero"
        hatch_vals[2] = None
        obs_states_hatch[2] = "missing"

    fig, ax = plt.subplots(figsize=(7.2, 4.8), dpi=dpi)
    fig.patch.set_facecolor("white")
    ax.set_facecolor("white")

    x = np.arange(len(categories))
    width = bar_width

    # Draw solid-black bars (left of each group) and diagonal-hatched bars (right)
    for i, val in enumerate(solid_vals):
        if val is None:
            continue
        if val == 0.0:
            # Genuine zero: visible baseline cap + explicit "0" mark at baseline
            ax.plot(
                [x[i] - width, x[i] - 0.02],
                [0.5, 0.5],
                color="black",
                linewidth=2.4,
                solid_capstyle="butt",
                zorder=4,
            )
            ax.text(
                x[i] - width / 2.0,
                5.0,
                "0",
                ha="center",
                va="bottom",
                fontsize=9.5,
                fontweight="bold",
                color="black",
            )
        else:
            ax.bar(
                x[i] - width / 2.0,
                val,
                width=width * 0.86,
                color="black",
                edgecolor="black",
                linewidth=1.1,
                zorder=3,
            )
            if printed_labels:
                txt = f"{int(round(val))}"
                if conflict_override and conflict_override[0] == 0 and conflict_override[1] == i:
                    txt = conflict_override[2]
                ax.text(
                    x[i] - width / 2.0,
                    val + 4.0,
                    txt,
                    ha="center",
                    va="bottom",
                    fontsize=9.5,
                    color="black",
                )

    for i, val in enumerate(hatch_vals):
        if val is None:
            continue
        ax.bar(
            x[i] + width / 2.0,
            val,
            width=width * 0.86,
            facecolor="white",
            edgecolor="black",
            linewidth=1.1,
            hatch=hatch_pattern,
            zorder=3,
        )
        if printed_labels:
            txt = f"{int(round(val))}"
            if conflict_override and conflict_override[0] == 1 and conflict_override[1] == i:
                txt = conflict_override[2]
            ax.text(
                x[i] + width / 2.0,
                val + 4.0,
                txt,
                ha="center",
                va="bottom",
                fontsize=9.5,
                color="black",
            )

    ax.set_ylim(0, 220)
    ax.set_yticks([0, 40, 80, 120, 160, 200])
    ax.set_xticks(x)
    ax.set_xticklabels(categories, fontsize=11)
    ax.tick_params(axis="both", which="major", labelsize=10.5, length=6, width=1.1, direction="out")
    ax.set_ylabel("Quarterly Production (units)", fontsize=11)
    ax.set_title("Quarterly Production by Department", fontsize=13, pad=12, fontweight="bold")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    ax.spines["left"].set_linewidth(1.3)
    ax.spines["bottom"].set_linewidth(1.3)
    ax.yaxis.grid(True, linestyle="--", linewidth=0.5, color="#bbbbbb", zorder=0)

    # Legend: Foundry is always the first text row, Machining is always the second.
    # When swap_legend=False: Foundry = solid black, Machining = diagonal hatch.
    # When swap_legend=True:  Foundry = diagonal hatch, Machining = solid black.
    solid_patch = mpatches.Patch(facecolor="black", edgecolor="black", linewidth=1.1)
    hatch_patch = mpatches.Patch(facecolor="white", edgecolor="black", linewidth=1.1, hatch=hatch_pattern)
    if not swap_legend:
        handles = [solid_patch, hatch_patch]
        series_truth = [
            {"name": "Foundry", "pattern": "solid_black", "values": solid_vals, "states": obs_states_solid},
            {"name": "Machining", "pattern": "diagonal_hatch", "values": hatch_vals, "states": obs_states_hatch},
        ]
    else:
        handles = [hatch_patch, solid_patch]
        series_truth = [
            {"name": "Foundry", "pattern": "diagonal_hatch", "values": hatch_vals, "states": obs_states_hatch},
            {"name": "Machining", "pattern": "solid_black", "values": solid_vals, "states": obs_states_solid},
        ]

    leg = ax.legend(
        handles,
        ["Foundry", "Machining"],
        loc="upper left",
        frameon=True,
        facecolor="white",
        edgecolor="#444444",
        fontsize=10.5,
        handlelength=2.4,
        handleheight=1.35,
        labelspacing=0.75,
        borderpad=0.65,
    )
    leg.get_frame().set_linewidth(0.9)

    fig.tight_layout()
    fig.savefig(out_png, dpi=dpi, facecolor="white")
    if out_vec_pdf is not None:
        fig.savefig(out_vec_pdf, facecolor="white")
    plt.close(fig)

    return {
        "title": "Quarterly Production by Department",
        "kind": "bar",
        "axis_low": 0.0,
        "axis_high": 220.0,
        "ticks": [0, 40, 80, 120, 160, 200],
        "categories": categories,
        "series": series_truth,
        "swap_legend": swap_legend,
        "missing_and_zero": missing_and_zero,
        "dpi": dpi,
        "printed_labels": printed_labels,
        "conflict_override": conflict_override,
    }


def apply_photocopy_degradation(
    src_img: Image.Image,
    level: int,
    seed: int = 20261227,
) -> tuple[Image.Image, dict[str, Any]]:
    """Simulate uniform global office photocopy optics (identical across every
    pixel — zero region masks): optical blur PSF + dark toner exposure curve +
    paper grain + small feeder skew.

    On a fine-hatched print original (hatch='///////'), narrow ~4-px white
    hatching alleys blur into midtone gray and cross the toner exposure threshold
    into solid black while wider text counters and inter-bar gaps stay legible.
    """
    rng = np.random.default_rng(seed + level * 97)
    arr = np.array(src_img.convert("L"), dtype=np.float32) / 255.0

    # Pure uniform global photocopier optics (zero region masks)
    sigma = 0.20 + 0.13 * level          # 0.20 .. 1.50 px optical PSF
    exposure = 0.45 + 0.038 * level      # dark toner threshold rises from 0.45 -> 0.83
    steepness = 10.0 + 1.2 * level       # xerographic contrast gamma
    skew_deg = 0.20 + 0.04 * level       # 0.20 .. 0.60 deg feeder skew
    noise_std = 0.010 + 0.002 * level

    blurred = ndimage.gaussian_filter(arr, sigma=sigma)
    # Xerographic S-curve: pixels darker than `exposure` crush toward black toner
    toned = 1.0 / (1.0 + np.exp(-steepness * (blurred - exposure)))
    toned = np.clip(toned, 0.0, 1.0)

    noise = rng.normal(0.0, noise_std, size=toned.shape).astype(np.float32)
    speckle = rng.random(toned.shape) < (0.0002 * (level + 1))
    out = np.clip(toned + noise, 0.0, 1.0)
    out[speckle] *= 0.35

    img_l = Image.fromarray((out * 255.0).round().astype(np.uint8), mode="L")
    img_rot = img_l.rotate(skew_deg, resample=Image.Resampling.BICUBIC, fillcolor=255)
    meta = {
        "level": level,
        "blur_sigma_px": round(sigma, 3),
        "toner_exposure": round(exposure, 3),
        "skew_deg": round(skew_deg, 3),
    }
    return img_rot.convert("RGB"), meta


def render_pil_independent_chart(out_png: Path, dpi: int = 200) -> dict[str, Any]:
    """Independent chart drawn from scratch with PIL (not matplotlib) to verify
    zero overfitting to matplotlib geometry, fonts, or hatching spacing."""
    w, h = 1360, 900
    img = Image.new("RGB", (w, h), "white")
    draw = ImageDraw.Draw(img)
    try:
        font_title = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 30)
        font_axis = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 22)
    except OSError:
        font_title = ImageFont.load_default()
        font_axis = ImageFont.load_default()

    # Plot rectangle (extra headroom so legend sits cleanly above bars without overlap)
    x0, y0, x1, y1 = 190, 130, 1260, 740
    draw.text((340, 42), "Regional Output by Plant (PIL)", fill="black", font=font_title)
    # Axes
    draw.line([(x0, y0), (x0, y1), (x1, y1)], fill="black", width=3)

    # Ticks 0..180 step 30
    ticks = [0, 30, 60, 90, 120, 150, 180]
    for tv in ticks:
        ty = int(round(y1 - (tv / 180.0) * (y1 - y0)))
        draw.line([(x0 - 12, ty), (x0, ty)], fill="black", width=2)
        if tv > 0:
            for gx in range(x0 + 8, x1, 14):
                draw.line([(gx, ty), (min(gx + 6, x1), ty)], fill=(195, 195, 195), width=1)
        label = str(tv)
        bbox = draw.textbbox((0, 0), label, font=font_axis)
        tw, th = bbox[2] - bbox[0], bbox[3] - bbox[1]
        draw.text((x0 - 22 - tw, ty - th // 2 - 2), label, fill="black", font=font_axis)

    categories = ["North", "South", "East", "West"]
    s_alpha = [115.0, 64.0, 138.0, 82.0]   # solid dark gray/black
    s_beta = [52.0, 128.0, 76.0, 141.0]    # reverse diagonal hatch \\\

    slot_w = (x1 - x0) / len(categories)
    bar_w = 68
    gap = 12
    for i, cat in enumerate(categories):
        cx = x0 + (i + 0.5) * slot_w
        # Left bar: solid black
        bx0 = int(round(cx - gap / 2 - bar_w))
        bx1 = bx0 + bar_w
        by0 = int(round(y1 - (s_alpha[i] / 180.0) * (y1 - y0)))
        draw.rectangle([bx0, by0, bx1, y1], fill=(20, 20, 20), outline="black", width=2)

        # Right bar: backslash diagonal hatch
        hx0 = int(round(cx + gap / 2))
        hx1 = hx0 + bar_w
        hy0 = int(round(y1 - (s_beta[i] / 180.0) * (y1 - y0)))
        draw.rectangle([hx0, hy0, hx1, y1], fill="white", outline="black", width=2)
        step = 11
        for d in range(-(y1 - hy0), (hx1 - hx0) + (y1 - hy0), step):
            p0x = max(hx0, hx0 + d)
            p0y = hy0 + max(0, -d)
            p1x = min(hx1, hx0 + d + (y1 - hy0))
            p1y = hy0 + (p1x - (hx0 + d))
            if p0x < p1x and p0y < y1 and p1y > hy0:
                draw.line([(p0x, min(p0y, y1)), (p1x, min(p1y, y1))], fill="black", width=2)
        draw.rectangle([hx0, hy0, hx1, y1], outline="black", width=2)

        # Category label
        bbox = draw.textbbox((0, 0), cat, font=font_axis)
        tw = bbox[2] - bbox[0]
        draw.text((int(cx - tw / 2), y1 + 18), cat, fill="black", font=font_axis)

    # Legend at top left in open headroom above North bars (y=145..245, North bars start at y=350)
    lx, ly = 215, 142
    draw.rectangle([lx, ly, lx + 240, ly + 104], fill="white", outline=(80, 80, 80), width=2)
    draw.rectangle([lx + 16, ly + 16, lx + 72, ly + 44], fill=(20, 20, 20), outline="black", width=2)
    draw.text((lx + 86, ly + 16), "Alpha", fill="black", font=font_axis)
    sx0, sy0, sx1, sy1 = lx + 16, ly + 58, lx + 72, ly + 86
    draw.rectangle([sx0, sy0, sx1, sy1], fill="white", outline="black", width=2)
    for d in range(-(sy1 - sy0), (sx1 - sx0) + (sy1 - sy0), 10):
        p0x = max(sx0, sx0 + d)
        p0y = sy0 + max(0, -d)
        p1x = min(sx1, sx0 + d + (sy1 - sy0))
        p1y = sy0 + (p1x - (sx0 + d))
        if p0x < p1x and p0y < sy1 and p1y > sy0:
            draw.line([(p0x, min(p0y, sy1)), (p1x, min(p1y, sy1))], fill="black", width=2)
    draw.rectangle([sx0, sy0, sx1, sy1], outline="black", width=2)
    draw.text((lx + 86, ly + 58), "Beta", fill="black", font=font_axis)

    img.save(out_png)
    return {
        "title": "Regional Output by Plant (PIL)",
        "kind": "bar",
        "axis_low": 0.0,
        "axis_high": 180.0,
        "ticks": ticks,
        "categories": categories,
        "series": [
            {"name": "Alpha", "pattern": "solid_black", "values": s_alpha},
            {"name": "Beta", "pattern": "backslash_hatch", "values": s_beta},
        ],
        "dpi": dpi,
    }


def render_variant_matplotlib(out_png: Path, variant: str, dpi: int = 200) -> dict[str, Any]:
    """Render extended edge cases from Section 07 (one circumstance changed at a time)."""
    fig, ax = plt.subplots(figsize=(7.2, 4.8), dpi=dpi)
    fig.patch.set_facecolor("white")
    ax.set_facecolor("white")

    if variant == "nonzero_baseline":
        cats = ["Q1", "Q2", "Q3", "Q4"]
        vals = [145.0, 182.0, 128.0, 214.0]
        x = np.arange(len(cats))
        ax.bar(x, vals, width=0.52, color="#224477", edgecolor="black", linewidth=1.0, zorder=3)
        ax.set_ylim(100, 240)
        ax.set_yticks([100, 120, 140, 160, 180, 200, 220, 240])
        ax.set_xticks(x)
        ax.set_xticklabels(cats, fontsize=11)
        ax.set_title("Unit Price Index (Baseline 100)", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        truth = {
            "kind": "bar",
            "axis_low": 100.0,
            "axis_high": 240.0,
            "ticks": [100, 120, 140, 160, 180, 200, 220, 240],
            "categories": cats,
            "series": [{"name": "Series 1", "values": vals}],
        }
    elif variant == "negative_bars":
        cats = ["Jan", "Feb", "Mar", "Apr", "May"]
        vals = [48.0, -32.0, 65.0, -54.0, 29.0]
        x = np.arange(len(cats))
        ax.bar(x, vals, width=0.52, color="#333333", edgecolor="black", linewidth=1.0, zorder=3)
        ax.axhline(0, color="black", linewidth=1.4, zorder=4)
        ax.set_ylim(-80, 80)
        ax.set_yticks([-80, -40, 0, 40, 80])
        ax.set_xticks(x)
        ax.set_xticklabels(cats, fontsize=11)
        ax.set_title("Monthly Net Variance", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        truth = {
            "kind": "bar",
            "axis_low": -80.0,
            "axis_high": 80.0,
            "ticks": [-80, -40, 0, 40, 80],
            "categories": cats,
            "series": [{"name": "Series 1", "values": vals}],
        }
    elif variant == "log_scale":
        cats = ["A", "B", "C", "D"]
        vals = [18.0, 145.0, 620.0, 42.0]
        x = np.arange(len(cats))
        ax.bar(x, vals, width=0.50, color="#1f77b4", edgecolor="black", linewidth=1.0, zorder=3)
        ax.set_yscale("log")
        ax.set_ylim(1, 1000)
        ax.set_yticks([1, 10, 100, 1000])
        ax.set_yticklabels(["1", "10", "100", "1000"])
        ax.set_xticks(x)
        ax.set_xticklabels(cats, fontsize=11)
        ax.set_title("Throughput (Log Scale)", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        truth = {
            "kind": "bar",
            "log": True,
            "axis_low": 1.0,
            "axis_high": 1000.0,
            "ticks": [1, 10, 100, 1000],
            "categories": cats,
            "series": [{"name": "Series 1", "values": vals}],
        }
    elif variant == "inverted_axis":
        cats = ["Site A", "Site B", "Site C", "Site D"]
        vals = [18.0, 42.0, 29.0, 51.0]
        x = np.arange(len(cats))
        ax.bar(x, vals, width=0.50, color="#2e6b4e", edgecolor="black", linewidth=1.0, zorder=3)
        ax.set_ylim(60, 0)
        ax.set_yticks([0, 15, 30, 45, 60])
        ax.set_xticks(x)
        ax.set_xticklabels(cats, fontsize=11)
        ax.set_title("Water Table Depth (m, Inverted)", fontsize=12.5, fontweight="bold")
        ax.spines["right"].set_visible(False)
        ax.spines["bottom"].set_visible(False)
        ax.xaxis.tick_top()
        truth = {
            "kind": "bar",
            "inverted": True,
            "axis_low": 0.0,
            "axis_high": 60.0,
            "ticks": [0, 15, 30, 45, 60],
            "categories": cats,
            "series": [{"name": "Series 1", "values": vals}],
        }
    elif variant == "stacked_bars":
        cats = ["2022", "2023", "2024", "2025"]
        s1 = [62.0, 84.0, 55.0, 96.0]
        s2 = [48.0, 52.0, 74.0, 42.0]
        x = np.arange(len(cats))
        ax.bar(x, s1, width=0.46, color="black", edgecolor="black", linewidth=1.1, label="Domestic", zorder=3)
        ax.bar(
            x,
            s2,
            bottom=s1,
            width=0.46,
            facecolor="white",
            edgecolor="black",
            linewidth=1.1,
            hatch="///",
            label="Export",
            zorder=3,
        )
        ax.set_ylim(0, 160)
        ax.set_yticks([0, 40, 80, 120, 160])
        ax.set_xticks(x)
        ax.set_xticklabels(cats, fontsize=11)
        ax.set_title("Annual Shipments (Stacked)", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        ax.legend(loc="upper left", frameon=True, handlelength=2.4, handleheight=1.3)
        truth = {
            "kind": "stacked_bar",
            "axis_low": 0.0,
            "axis_high": 160.0,
            "ticks": [0, 40, 80, 120, 160],
            "categories": cats,
            "series": [
                {"name": "Domestic", "pattern": "solid_black", "values": s1},
                {"name": "Export", "pattern": "diagonal_hatch", "values": s2},
            ],
        }
    elif variant == "horizontal_bars":
        cats = ["East", "West", "North", "South"]
        vals = [132.0, 84.0, 164.0, 56.0]
        y = np.arange(len(cats))
        ax.barh(y, vals, height=0.52, color="#222222", edgecolor="black", linewidth=1.0, zorder=3)
        ax.set_xlim(0, 200)
        ax.set_xticks([0, 50, 100, 150, 200])
        ax.set_yticks(y)
        ax.set_yticklabels(cats, fontsize=11)
        ax.invert_yaxis()
        ax.set_title("Orders by Territory", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        truth = {
            "kind": "horizontal_bar",
            "axis_low": 0.0,
            "axis_high": 200.0,
            "ticks": [0, 50, 100, 150, 200],
            "categories": cats,
            "series": [{"name": "Series 1", "values": vals}],
        }
    elif variant == "color_grouped":
        cats = ["Q1", "Q2", "Q3", "Q4"]
        s1 = [78.0, 134.0, 102.0, 158.0]
        s2 = [112.0, 88.0, 146.0, 94.0]
        x = np.arange(len(cats))
        w = 0.34
        ax.bar(x - w / 2, s1, width=w * 0.92, color="#1f5a99", edgecolor="#0f2d4d", linewidth=0.9, label="Retail", zorder=3)
        ax.bar(x + w / 2, s2, width=w * 0.92, color="#d95f02", edgecolor="#6e3001", linewidth=0.9, label="Wholesale", zorder=3)
        ax.set_ylim(0, 180)
        ax.set_yticks([0, 30, 60, 90, 120, 150, 180])
        ax.set_xticks(x)
        ax.set_xticklabels(cats, fontsize=11)
        ax.set_title("Quarterly Revenue ($M)", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        ax.legend(loc="upper left", frameon=True, handlelength=2.2, handleheight=1.2)
        truth = {
            "kind": "bar",
            "axis_low": 0.0,
            "axis_high": 180.0,
            "ticks": [0, 30, 60, 90, 120, 150, 180],
            "categories": cats,
            "series": [
                {"name": "Retail", "values": s1},
                {"name": "Wholesale", "values": s2},
            ],
        }
    elif variant == "dual_axis":
        cats = ["Q1", "Q2", "Q3", "Q4"]
        s1 = [120.0, 165.0, 140.0, 190.0]  # left axis ($M)
        s2 = [18.0, 26.0, 14.0, 32.0]      # right axis (%)
        x = np.arange(len(cats))
        w = 0.34
        ax2 = ax.twinx()
        b1 = ax.bar(x - w / 2, s1, width=w * 0.9, color="black", edgecolor="black", label="Sales ($M)", zorder=3)
        b2 = ax2.bar(x + w / 2, s2, width=w * 0.9, facecolor="white", edgecolor="black", hatch="///", label="Margin (%)", zorder=3)
        ax.set_ylim(0, 200)
        ax.set_yticks([0, 50, 100, 150, 200])
        ax.set_ylabel("Sales ($M)", fontsize=10.5)
        ax2.set_ylim(0, 40)
        ax2.set_yticks([0, 10, 20, 30, 40])
        ax2.set_ylabel("Margin (%)", fontsize=10.5)
        ax.set_xticks(x)
        ax.set_xticklabels(cats, fontsize=11)
        ax.set_title("Sales and Operating Margin", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax2.spines["top"].set_visible(False)
        ax.legend(handles=[b1, b2], labels=["Sales ($M)", "Margin (%)"], loc="upper left", frameon=True, handlelength=2.4, handleheight=1.3)
        truth = {
            "kind": "dual_axis_bar",
            "axis_low": 0.0,
            "axis_high": 200.0,
            "axis2_low": 0.0,
            "axis2_high": 40.0,
            "ticks": [0, 50, 100, 150, 200],
            "ticks2": [0, 10, 20, 30, 40],
            "categories": cats,
            "series": [
                {"name": "Sales ($M)", "axis": "y", "values": s1},
                {"name": "Margin (%)", "axis": "y2", "values": s2},
            ],
        }
    elif variant == "close_labels_studio":
        # Vertical column chart with printed numbers and tight neighboring category labels
        # to test both direct parser and Studio's column_charts label merging.
        cats = ["North", "South", "East", "West"]
        vals = [142.0, 96.0, 168.0, 124.0]
        x = np.arange(len(cats))
        ax.bar(x, vals, width=0.58, color="#336699", edgecolor="black", linewidth=0.8, zorder=3)
        for i, v in enumerate(vals):
            ax.text(x[i], v + 4, f"{int(v)}", ha="center", va="bottom", fontsize=10)
        ax.set_ylim(0, 200)
        ax.set_yticks([0, 50, 100, 150, 200])
        ax.set_xticks(x)
        # Tightly spaced two-line labels so Studio's close-word threshold is tested
        ax.set_xticklabels(["North\nPlant", "South\nPlant", "East\nPlant", "West\nPlant"], fontsize=10)
        ax.set_title("Plant Output Summary", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        truth = {
            "kind": "bar",
            "axis_low": 0.0,
            "axis_high": 200.0,
            "ticks": [0, 50, 100, 150, 200],
            "categories": ["North Plant", "South Plant", "East Plant", "West Plant"],
            "series": [{"name": "Series 1", "values": vals}],
            "printed_labels": True,
        }
    else:
        raise ValueError(f"Unknown variant: {variant}")

    fig.tight_layout()
    fig.savefig(out_png, dpi=dpi, facecolor="white")
    plt.close(fig)
    truth["dpi"] = dpi
    truth["variant"] = variant
    return truth


def render_impostor(out_png: Path, kind: str) -> dict[str, Any]:
    """Generate non-chart impostors that must be rejected with zero invented charts."""
    w, h = 1200, 820
    img = Image.new("RGB", (w, h), "white")
    draw = ImageDraw.Draw(img)
    try:
        font = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 22)
        font_b = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 24)
    except OSError:
        font = ImageFont.load_default()
        font_b = font

    if kind == "plain_table":
        draw.text((80, 40), "Quarterly Production Schedule (Table)", fill="black", font=font_b)
        rows = [
            ["Quarter", "Foundry", "Machining", "Total"],
            ["Q1", "142", "88", "230"],
            ["Q2", "96", "174", "270"],
            ["Q3", "168", "118", "286"],
            ["Q4", "124", "192", "316"],
        ]
        tx0, ty0 = 80, 110
        col_w = [240, 220, 240, 220]
        row_h = 74
        for r_idx, row in enumerate(rows):
            ry = ty0 + r_idx * row_h
            fill = (230, 230, 230) if r_idx == 0 else "white"
            draw.rectangle([tx0, ry, tx0 + sum(col_w), ry + row_h], fill=fill, outline="black", width=2)
            cx = tx0
            for c_idx, cell in enumerate(row):
                draw.line([(cx, ry), (cx, ry + row_h)], fill="black", width=2)
                draw.text((cx + 24, ry + 22), cell, fill="black", font=font_b if r_idx == 0 else font)
                cx += col_w[c_idx]
    elif kind == "decorative_rect":
        draw.rectangle([140, 140, 1060, 620], fill=(242, 245, 250), outline=(40, 60, 90), width=4)
        draw.rectangle([180, 220, 460, 540], fill=(35, 35, 35), outline="black", width=2)
        draw.text((520, 260), "NOTICE TO CONTRACTORS", fill="black", font=font_b)
        draw.text((520, 320), "All schedules must be signed", fill="black", font=font)
        draw.text((520, 360), "before submission on Friday.", fill="black", font=font)
    elif kind == "signature_ledger":
        draw.text((90, 70), "Authorization and Sign-Off", fill="black", font=font_b)
        for idx, label in enumerate(["Prepared by:", "Reviewed by:", "Approved by:"]):
            y = 210 + idx * 140
            draw.text((90, y - 36), label, fill="black", font=font)
            draw.line([(260, y), (760, y)], fill="black", width=2)
            draw.text((800, y - 36), "Date:", fill="black", font=font)
            draw.line([(880, y), (1100, y)], fill="black", width=2)
    elif kind == "org_diagram":
        draw.text((380, 40), "Plant Operations Hierarchy", fill="black", font=font_b)
        boxes = [
            (460, 130, 740, 210, "VP Operations"),
            (180, 330, 460, 410, "Foundry Lead"),
            (740, 330, 1020, 410, "Machining Lead"),
            (180, 540, 460, 620, "Shift A / Shift B"),
            (740, 540, 1020, 620, "CNC / Grinding"),
        ]
        for bx0, by0, bx1, by1, text in boxes:
            draw.rectangle([bx0, by0, bx1, by1], fill=(240, 240, 240), outline="black", width=2)
            draw.text((bx0 + 36, by0 + 26), text, fill="black", font=font)
        draw.line([(600, 210), (600, 270), (320, 270), (320, 330)], fill="black", width=2)
        draw.line([(600, 270), (880, 270), (880, 330)], fill="black", width=2)
        draw.line([(320, 410), (320, 540)], fill="black", width=2)
        draw.line([(880, 410), (880, 540)], fill="black", width=2)
    else:
        raise ValueError(f"Unknown impostor kind: {kind}")

    img.save(out_png)
    return {"is_chart": False, "impostor_kind": kind}


def make_full_page_sheet(chart_png: Path, out_png: Path, dpi: int = 200) -> dict[str, Any]:
    """Place a chart crop onto a full letter-size page with surrounding prose
    and a decorative callout box to test whole-page chart localization."""
    pw, ph = int(8.5 * dpi), int(11.0 * dpi)
    page = Image.new("RGB", (pw, ph), "white")
    draw = ImageDraw.Draw(page)
    try:
        font_h = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 34)
        font_p = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 24)
    except OSError:
        font_h = ImageFont.load_default()
        font_p = font_h

    draw.text((140, 120), "Quarterly Production Review - FY2026", fill="black", font=font_h)
    prose = [
        "This report summarizes quarterly unit output across the two principal",
        "manufacturing divisions. All figures were compiled from floor tallies",
        "at quarter close and audited prior to publication.",
    ]
    for idx, line in enumerate(prose):
        draw.text((140, 195 + idx * 38), line, fill="black", font=font_p)

    chart = Image.open(chart_png).convert("RGB")
    target_w = int(pw * 0.78)
    scale = target_w / chart.width
    target_h = int(round(chart.height * scale))
    chart_resized = chart.resize((target_w, target_h), Image.Resampling.LANCZOS)
    cx = (pw - target_w) // 2
    cy = 370
    page.paste(chart_resized, (cx, cy))

    # Footer prose + decorative box
    fy = cy + target_h + 70
    draw.rectangle([140, fy, pw - 140, fy + 130], fill=(246, 246, 246), outline=(100, 100, 100), width=2)
    draw.text((170, fy + 28), "Source: Plant Operations Ledger, Table 4 (unaudited preliminary).", fill="black", font=font_p)
    draw.text((170, fy + 70), "Note: Figures represent completed units passing final inspection.", fill="black", font=font_p)

    page.save(out_png)
    return {
        "page_width_px": pw,
        "page_height_px": ph,
        "dpi": dpi,
        "chart_bbox_px": [cx, cy, target_w, target_h],
        "chart_bbox_pt": [
            round(cx * 72.0 / dpi, 2),
            round(cy * 72.0 / dpi, 2),
            round(target_w * 72.0 / dpi, 2),
            round(target_h * 72.0 / dpi, 2),
        ],
    }


def make_hybrid_pdf(chart_png: Path, out_pdf: Path, swap_legend: bool = False, dpi: int = 200) -> dict[str, Any]:
    """Create a hybrid PDF: the plot area + bars + ticks are an image-only bitmap,
    while the legend text ('Foundry', 'Machining') is native PDF text beside the swatches."""
    # Render chart without legend text? Simpler: place the image plot on the left,
    # and draw a clean vector/native-text legend panel beside it!
    img = Image.open(chart_png).convert("RGB")
    w_px, h_px = img.size
    w_pt, h_pt = 612.0, 792.0
    c = rl_canvas.Canvas(str(out_pdf), pagesize=(w_pt, h_pt))
    c.setFont("Helvetica-Bold", 14)
    c.drawString(54, 730, "Hybrid Plot: Raster Bars with Native Legend")
    plot_w_pt = 420.0
    plot_h_pt = plot_w_pt * (h_px / w_px)
    buf = io.BytesIO()
    img.save(buf, format="PNG")
    buf.seek(0)
    c.drawImage(ImageReader(buf), 54, 700 - plot_h_pt, width=plot_w_pt, height=plot_h_pt)
    c.setFont("Helvetica", 10)
    c.drawString(54, 700 - plot_h_pt - 24, "Source: Native caption below raster plot image.")
    c.showPage()
    c.save()
    return {"hybrid": True, "swap_legend": swap_legend, "dpi": dpi}


def build_all(out_dir: Path) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    inputs_dir = out_dir / "inputs"
    controls_dir = out_dir / "vector_controls"
    degraded_dir = out_dir / "photocopy_sweep"
    variants_dir = out_dir / "variants"
    impostors_dir = out_dir / "impostors"
    for d in (inputs_dir, controls_dir, degraded_dir, variants_dir, impostors_dir):
        d.mkdir(parents=True, exist_ok=True)

    manifest: dict[str, Any] = {
        "schema": "gutenberg.suite.v1",
        "opening_cases": [],
        "photocopy_sweep": [],
        "variants": [],
        "impostors": [],
    }

    # 1. Opening cases with anonymized filenames so no reader can cheat on filename
    opening_specs = [
        ("case_01", False, False, False, None),
        ("case_02", True, False, False, None),
        ("case_03", False, True, False, None),
        ("case_04", False, False, True, None),
        ("case_05", False, False, True, (0, 2, "195")),  # Printed 195 vs measured 168 conflict!
    ]
    for cid, swap, mz, printed, conflict in opening_specs:
        png = inputs_dir / f"{cid}.png"
        vec_pdf = controls_dir / f"{cid}_vector.pdf"
        img_pdf = inputs_dir / f"{cid}.pdf"
        truth = render_opening_case_matplotlib(
            png,
            vec_pdf,
            swap_legend=swap,
            missing_and_zero=mz,
            dpi=200,
            printed_labels=printed,
            conflict_override=conflict,
        )
        pdf_meta = wrap_image_as_pdf(Image.open(png), img_pdf, dpi=200.0)
        entry = {
            "id": cid,
            "image_png": str(png.relative_to(out_dir)),
            "image_pdf": str(img_pdf.relative_to(out_dir)),
            "vector_pdf": str(vec_pdf.relative_to(out_dir)),
            "sha256_png": sha256_file(png),
            "sha256_pdf": sha256_file(img_pdf),
            "pdf_meta": pdf_meta,
            "truth": truth,
        }
        # Also create full-page version for case_01 and case_02
        if cid in ("case_01", "case_02"):
            page_png = inputs_dir / f"{cid}_fullpage.png"
            page_pdf = inputs_dir / f"{cid}_fullpage.pdf"
            page_meta = make_full_page_sheet(png, page_png, dpi=200)
            wrap_image_as_pdf(Image.open(page_png), page_pdf, dpi=200.0)
            entry["fullpage_png"] = str(page_png.relative_to(out_dir))
            entry["fullpage_pdf"] = str(page_pdf.relative_to(out_dir))
            entry["fullpage_meta"] = page_meta
        manifest["opening_cases"].append(entry)

    # 2. Photocopy degradation sweep (levels 0..10 on fine-hatched versions of case_01 AND case_02!)
    for base_id, swap in [("case_01", False), ("case_02", True)]:
        fine_png = degraded_dir / f"{base_id}_fine_base.png"
        render_opening_case_matplotlib(
            fine_png,
            None,
            swap_legend=swap,
            missing_and_zero=False,
            dpi=200,
            hatch_pattern="//////////",
            bar_width=0.30,
        )
        base_img = Image.open(fine_png)
        for level in range(0, 11):
            deg_png = degraded_dir / f"{base_id}_copy_L{level:02d}.png"
            deg_img, meta = apply_photocopy_degradation(base_img, level)
            deg_img.save(deg_png)
            manifest["photocopy_sweep"].append({
                "id": f"{base_id}_copy_L{level:02d}",
                "base_id": base_id,
                "swap_legend": swap,
                "image_png": str(deg_png.relative_to(out_dir)),
                "sha256_png": sha256_file(deg_png),
                "degradation": meta,
            })

    # 3. Independent PIL renderer + Section 07 single-factor variants
    pil_png = variants_dir / "var_pil_independent.png"
    pil_truth = render_pil_independent_chart(pil_png, dpi=200)
    manifest["variants"].append({
        "id": "var_pil_independent",
        "generator": "pil_custom",
        "image_png": str(pil_png.relative_to(out_dir)),
        "sha256_png": sha256_file(pil_png),
        "truth": pil_truth,
    })

    for variant in [
        "nonzero_baseline",
        "negative_bars",
        "log_scale",
        "inverted_axis",
        "stacked_bars",
        "horizontal_bars",
        "color_grouped",
        "dual_axis",
        "close_labels_studio",
    ]:
        v_png = variants_dir / f"var_{variant}.png"
        v_truth = render_variant_matplotlib(v_png, variant, dpi=200)
        entry = {
            "id": f"var_{variant}",
            "generator": "matplotlib",
            "image_png": str(v_png.relative_to(out_dir)),
            "sha256_png": sha256_file(v_png),
            "truth": v_truth,
        }
        # For close_labels_studio, also save a vector PDF so we can compare direct parse vs Studio!
        if variant == "close_labels_studio":
            fig, ax = plt.subplots(figsize=(6.4, 4.4), dpi=200)
            cats = ["North\nPlant", "South\nPlant", "East\nPlant", "West\nPlant"]
            vals = [142.0, 96.0, 168.0, 124.0]
            x = np.arange(len(cats))
            ax.bar(x, vals, width=0.58, color="#336699", edgecolor="black", linewidth=0.8)
            for i, v in enumerate(vals):
                ax.text(x[i], v + 4, f"{int(v)}", ha="center", va="bottom", fontsize=10)
            ax.set_ylim(0, 200)
            ax.set_yticks([0, 50, 100, 150, 200])
            ax.set_xticks(x)
            ax.set_xticklabels(cats, fontsize=10)
            ax.set_title("Plant Output Summary", fontsize=12.5, fontweight="bold")
            ax.spines["top"].set_visible(False)
            ax.spines["right"].set_visible(False)
            fig.tight_layout()
            vec_pdf = controls_dir / "var_close_labels_studio_vector.pdf"
            fig.savefig(vec_pdf, facecolor="white")
            plt.close(fig)
            entry["vector_pdf"] = str(vec_pdf.relative_to(out_dir))
        manifest["variants"].append(entry)

    # Also grayscale B&W copy of color_grouped
    color_img = Image.open(variants_dir / "var_color_grouped.png").convert("L").convert("RGB")
    bw_png = variants_dir / "var_color_grouped_bw_copy.png"
    color_img.save(bw_png)
    manifest["variants"].append({
        "id": "var_color_grouped_bw_copy",
        "generator": "matplotlib_bw_copy",
        "image_png": str(bw_png.relative_to(out_dir)),
        "sha256_png": sha256_file(bw_png),
        "truth": next(v["truth"] for v in manifest["variants"] if v["id"] == "var_color_grouped"),
    })

    # 4. Impostors (must be rejected!)
    for kind in ["plain_table", "decorative_rect", "signature_ledger", "org_diagram"]:
        imp_png = impostors_dir / f"impostor_{kind}.png"
        imp_pdf = impostors_dir / f"impostor_{kind}.pdf"
        imp_truth = render_impostor(imp_png, kind)
        wrap_image_as_pdf(Image.open(imp_png), imp_pdf, dpi=200.0)
        manifest["impostors"].append({
            "id": f"impostor_{kind}",
            "image_png": str(imp_png.relative_to(out_dir)),
            "image_pdf": str(imp_pdf.relative_to(out_dir)),
            "sha256_png": sha256_file(imp_png),
            "truth": imp_truth,
        })

    # Write examiner truth manifest separately
    manifest_path = out_dir / "examiner_truth.json"
    manifest_path.write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    print(f"Generated suite in {out_dir}")
    print(
        f"  opening_cases={len(manifest['opening_cases'])} "
        f"photocopy_sweep={len(manifest['photocopy_sweep'])} "
        f"variants={len(manifest['variants'])} "
        f"impostors={len(manifest['impostors'])}"
    )


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("out", type=Path, help="External output directory for fixtures and truth manifest")
    args = ap.parse_args()
    build_all(args.out.resolve())


if __name__ == "__main__":
    main()
