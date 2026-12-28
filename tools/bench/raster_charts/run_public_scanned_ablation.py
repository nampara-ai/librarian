#!/usr/bin/env python3
"""Paired texture-vs-luma ablation on synthetic reconstructions of public-style charts.

NOTE ON PROVENANCE:
These fixtures are synthetic charts rendered locally from simplified or adjusted
numbers inspired by public datasets (not unmodified third-party charts or tables).
In particular, `pub_fred_yields_solid_vs_dashed` separated a 2022 tie (3.0 vs 3.0)
into 3.5 vs 2.8; this script preserves that original fixture for continuity AND
adds `pub_fred_yields_tie_control` with the 3.0 / 3.0 tie restored as a paired
control. For unmodified independently published tables with real crossings and
near-ties, see `run_published_texture_ablation.py`.

Directly measures whether inset hatching texture, gradient orientation, and
dash-occupancy features improve series assignment over CIE Lab color + mean
luminance/ink density alone (`--no-texture`) on identical degraded scan images.
"""

from __future__ import annotations

import argparse
import io
import json
import subprocess
import sys
from pathlib import Path
from typing import Any

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from PIL import Image, ImageFilter
from reportlab.graphics import renderPDF
from reportlab.graphics.charts.barcharts import VerticalBarChart
from reportlab.graphics.charts.legends import Legend
from reportlab.graphics.shapes import Drawing, Rect, String
from reportlab.lib import colors

sys.path.insert(0, str(Path(__file__).resolve().parent))
from trial_output import case_id, new_output


def simulate_scan(
    img: Image.Image,
    seed: int,
    skew_deg: float = 0.6,
    blur_radius: float = 0.45,
    noise_sigma: float = 7.0,
    grayscale: bool = True,
) -> Image.Image:
    """Apply realistic office scanner degradation (skew, uneven lighting, grain, blur)."""
    rng = np.random.default_rng(seed)
    out = img.convert("L").convert("RGB") if grayscale else img.convert("RGB")
    if abs(skew_deg) > 1e-3:
        out = out.rotate(skew_deg, resample=Image.Resampling.BICUBIC, fillcolor=(248, 248, 248))
    if blur_radius > 0.0:
        out = out.filter(ImageFilter.GaussianBlur(radius=blur_radius))
    arr = np.asarray(out, dtype=np.float32)
    h, w, _ = arr.shape
    # Subtle illumination gradient across scanned sheet
    grad_x = np.linspace(-5.0, 5.0, w, dtype=np.float32)[None, :, None]
    grad_y = np.linspace(-3.0, 4.0, h, dtype=np.float32)[:, None, None]
    noise = rng.normal(0.0, noise_sigma, size=(h, w, 1)).astype(np.float32)
    arr = np.clip(arr + grad_x + grad_y + noise, 0.0, 255.0).astype(np.uint8)
    return Image.fromarray(arr, mode="RGB")


def fig_to_pil(fig: Any, dpi: int = 200) -> Image.Image:
    buf = io.BytesIO()
    fig.savefig(buf, format="png", dpi=dpi, facecolor="white")
    plt.close(fig)
    buf.seek(0)
    return Image.open(buf).convert("RGB")


def build_public_scanned_cases(out_dir: Path, pdfium_so: Path | None) -> list[dict[str, Any]]:
    fdir = out_dir / "ablation_fixtures"
    fdir.mkdir(parents=True, exist_ok=True)
    cases: list[dict[str, Any]] = []

    # 1. U.S. BLS unemployment rate (%) by education tier — opposing /// vs \\\ monochrome hatching
    fig, ax = plt.subplots(figsize=(7.6, 5.0), dpi=200)
    cats = ["No HS", "HS Grad", "Some Col", "Bachelors"]
    x = np.arange(len(cats))
    w = 0.34
    v1 = [5.4, 3.7, 3.3, 2.2]
    v2 = [5.5, 4.0, 3.5, 2.0]
    # Use a wider numeric span via annual median weekly earnings / 10 or unemployment * 10? Keep genuine BLS % * 1 -> scale 0..8
    # Actually let's use real BLS unemployment (%) for 2020 (COVID spike) vs 2023 (recovery): big clear bars on 0..14%!
    v1 = [11.7, 9.0, 8.3, 5.5]
    v2 = [5.6, 3.9, 3.3, 2.2]
    ax.bar(x - w / 2, v1, w, label="2020", facecolor="white", edgecolor="black", hatch="////", linewidth=1.3)
    ax.bar(x + w / 2, v2, w, label="2023", facecolor="white", edgecolor="black", hatch="\\\\\\\\", linewidth=1.3)
    ax.set_title("U.S. Unemployment Rate by Education (BLS, %)", fontsize=12, fontweight="bold")
    ax.set_xticks(x)
    ax.set_xticklabels(cats, fontsize=10)
    ax.set_ylim(0, 14)
    ax.set_yticks([0, 2, 4, 6, 8, 10, 12, 14])
    ax.grid(axis="y", color="#cccccc", linewidth=0.7)
    ax.set_axisbelow(True)
    ax.legend(frameon=True, facecolor="white", edgecolor="black", loc="upper right")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    fig.tight_layout()
    p1 = fdir / "pub_bls_unemployment_opposing_hatch.png"
    simulate_scan(fig_to_pil(fig, 200), seed=101, skew_deg=0.65, blur_radius=0.4, noise_sigma=6.0).save(p1)
    cases.append({
        "id": "pub_bls_unemployment_opposing_hatch",
        "image_png": str(p1),
        "dpi": 200,
        "expect_abstain": False,
        "truth": {
            "is_chart": True,
            "categories": cats,
            "axis_low": 0.0,
            "axis_high": 14.0,
            "series": [
                {"name": "2020", "values": v1},
                {"name": "2023", "values": v2},
            ],
        },
    })

    # 2. U.S. EIA utility-scale generation share (%) — solid black vs diagonal /// hatch (scanned B&W)
    fig, ax = plt.subplots(figsize=(7.6, 5.0), dpi=200)
    cats = ["2019", "2020", "2021", "2022", "2023"]
    x = np.arange(len(cats))
    v_gas = [38.4, 40.3, 38.3, 39.8, 43.1]
    v_ren = [17.5, 19.8, 20.1, 21.5, 21.4]
    ax.bar(x - w / 2, v_gas, w, label="Gas", facecolor="#151515", edgecolor="black", linewidth=1.2)
    ax.bar(x + w / 2, v_ren, w, label="Renewables", facecolor="white", edgecolor="black", hatch="///", linewidth=1.2)
    ax.set_title("U.S. Electricity Generation Share (EIA, %)", fontsize=12, fontweight="bold")
    ax.set_xticks(x)
    ax.set_xticklabels(cats, fontsize=10)
    ax.set_ylim(0, 50)
    ax.set_yticks([0, 10, 20, 30, 40, 50])
    ax.grid(axis="y", color="#cccccc", linewidth=0.7)
    ax.set_axisbelow(True)
    ax.legend(frameon=True, facecolor="white", edgecolor="black", loc="upper left")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    fig.tight_layout()
    p2 = fdir / "pub_eia_generation_solid_vs_hatch.png"
    simulate_scan(fig_to_pil(fig, 200), seed=202, skew_deg=-0.55, blur_radius=0.45, noise_sigma=7.0).save(p2)
    cases.append({
        "id": "pub_eia_generation_solid_vs_hatch",
        "image_png": str(p2),
        "dpi": 200,
        "expect_abstain": False,
        "truth": {
            "is_chart": True,
            "categories": cats,
            "axis_low": 0.0,
            "axis_high": 50.0,
            "series": [
                {"name": "Gas", "values": v_gas},
                {"name": "Renewables", "values": v_ren},
            ],
        },
    })

    # 3. Synthetic Treasury-style yields (%) — original separated curve (kept for continuity)
    #    NOTE: Originally altered 7/10 values from [0.4, 0.3, 3.0, 4.6, 4.4] / [0.9, 1.4, 3.0, 4.0, 4.2]
    #    to separate the 2022 3.0/3.0 tie. See Case 3b below for the restored 3.0/3.0 tie paired control.
    fig, ax = plt.subplots(figsize=(7.6, 5.0), dpi=200)
    cats = ["2020", "2021", "2022", "2023", "2024"]
    x = np.arange(len(cats))
    y_2y = [0.4, 0.3, 3.5, 4.8, 4.4]
    y_10y = [1.0, 1.5, 2.8, 3.9, 3.7]
    ax.plot(x, y_2y, color="#111111", linewidth=2.6, linestyle="-", label="Two-Year")
    ax.plot(x, y_10y, color="#111111", linewidth=2.6, dashes=(5, 4), label="Ten-Year")
    ax.set_title("Synthetic Treasury Yields — Separated Control (%)", fontsize=12, fontweight="bold")
    ax.set_xticks(x)
    ax.set_xticklabels(cats, fontsize=10)
    ax.set_xlim(-0.35, 4.35)
    ax.set_ylim(0, 6)
    ax.set_yticks([0, 1, 2, 3, 4, 5, 6])
    ax.grid(axis="y", color="#cccccc", linewidth=0.7)
    ax.legend(frameon=False, loc="upper left", handlelength=3.4)
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    fig.tight_layout()
    p3 = fdir / "pub_fred_yields_solid_vs_dashed.png"
    simulate_scan(fig_to_pil(fig, 200), seed=303, skew_deg=0.45, blur_radius=0.35, noise_sigma=5.0).save(p3)
    cases.append({
        "id": "pub_fred_yields_solid_vs_dashed",
        "image_png": str(p3),
        "dpi": 200,
        "expect_abstain": False,
        "provenance": "synthetic_adjusted_separated",
        "truth": {
            "is_chart": True,
            "categories": cats,
            "axis_low": 0.0,
            "axis_high": 6.0,
            "series": [
                {"name": "Two-Year", "values": y_2y},
                {"name": "Ten-Year", "values": y_10y},
            ],
        },
    })

    # 3b. Restored 3.0 / 3.0 tie paired control (exact crossing & tie at 2022, identical rendering/scan)
    fig, ax = plt.subplots(figsize=(7.6, 5.0), dpi=200)
    y_2y_tie = [0.4, 0.3, 3.0, 4.6, 4.4]
    y_10y_tie = [0.9, 1.4, 3.0, 4.0, 4.2]
    ax.plot(x, y_2y_tie, color="#111111", linewidth=2.6, linestyle="-", label="Two-Year")
    ax.plot(x, y_10y_tie, color="#111111", linewidth=2.6, dashes=(5, 4), label="Ten-Year")
    ax.set_title("Synthetic Treasury Yields — 2022 Tie Control (%)", fontsize=12, fontweight="bold")
    ax.set_xticks(x)
    ax.set_xticklabels(cats, fontsize=10)
    ax.set_xlim(-0.35, 4.35)
    ax.set_ylim(0, 6)
    ax.set_yticks([0, 1, 2, 3, 4, 5, 6])
    ax.grid(axis="y", color="#cccccc", linewidth=0.7)
    ax.legend(frameon=False, loc="upper left", handlelength=3.4)
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    fig.tight_layout()
    p3b = fdir / "pub_fred_yields_tie_control.png"
    simulate_scan(fig_to_pil(fig, 200), seed=303, skew_deg=0.45, blur_radius=0.35, noise_sigma=5.0).save(p3b)
    cases.append({
        "id": "pub_fred_yields_tie_control",
        "image_png": str(p3b),
        "dpi": 200,
        "expect_abstain": False,
        "provenance": "synthetic_restored_3_0_tie_control",
        "truth": {
            "is_chart": True,
            "categories": cats,
            "axis_low": 0.0,
            "axis_high": 6.0,
            "series": [
                {"name": "Two-Year", "values": y_2y_tie},
                {"name": "Ten-Year", "values": y_10y_tie},
            ],
        },
    })

    # 4. World Bank regional GDP growth (%) — equal-luma horizontal (---) vs vertical (|||) hatching!
    # Equal average gray level, so luminance-only collapses while orientation/texture cleanly separates!
    fig, ax = plt.subplots(figsize=(7.6, 5.0), dpi=200)
    cats = ["2018", "2019", "2021", "2022"]
    x = np.arange(len(cats))
    v_ea = [6.3, 5.8, 7.2, 3.5]
    v_sa = [6.4, 4.0, 8.6, 6.7]
    ax.bar(x - w / 2, v_ea, w, label="East Asia", facecolor="white", edgecolor="black", hatch="---", linewidth=1.2)
    ax.bar(x + w / 2, v_sa, w, label="South Asia", facecolor="white", edgecolor="black", hatch="|||", linewidth=1.2)
    ax.set_title("Regional Real GDP Growth (World Bank, %)", fontsize=12, fontweight="bold")
    ax.set_xticks(x)
    ax.set_xticklabels(cats, fontsize=10)
    ax.set_ylim(0, 10)
    ax.set_yticks([0, 2, 4, 6, 8, 10])
    ax.grid(axis="y", color="#cccccc", linewidth=0.7)
    ax.set_axisbelow(True)
    ax.legend(frameon=True, facecolor="white", edgecolor="black", loc="upper right")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    fig.tight_layout()
    p4 = fdir / "pub_worldbank_gdp_hv_hatch.png"
    simulate_scan(fig_to_pil(fig, 200), seed=404, skew_deg=-0.50, blur_radius=0.40, noise_sigma=6.0).save(p4)
    cases.append({
        "id": "pub_worldbank_gdp_hv_hatch",
        "image_png": str(p4),
        "dpi": 200,
        "expect_abstain": False,
        "truth": {
            "is_chart": True,
            "categories": cats,
            "axis_low": 0.0,
            "axis_high": 10.0,
            "series": [
                {"name": "East Asia", "values": v_ea},
                {"name": "South Asia", "values": v_sa},
            ],
        },
    })

    # 5. U.S. Census Bureau housing starts (thousands) — monochrome solid dark vs medium gray (ReportLab!)
    # Density-separable even without texture, so BOTH full and --no-texture should succeed cleanly!
    d = Drawing(540, 350)
    d.add(Rect(0, 0, 540, 350, fillColor=colors.white, strokeColor=None))
    d.add(String(270, 326, "U.S. Housing Starts by Region (Census, Thousands)", fontName="Helvetica-Bold", fontSize=12, textAnchor="middle"))
    bc = VerticalBarChart()
    bc.x = 65
    bc.y = 55
    bc.height = 235
    bc.width = 420
    cats_c = ["North", "Midwest", "South", "West"]
    v_sf = [64.0, 128.0, 540.0, 215.0]
    v_mf = [78.0, 62.0, 225.0, 108.0]
    bc.data = [v_sf, v_mf]
    bc.bars[0].fillColor = colors.HexColor("#1f1f1f")
    bc.bars[0].strokeColor = colors.black
    bc.bars[1].fillColor = colors.HexColor("#bdbdbd")
    bc.bars[1].strokeColor = colors.black
    bc.valueAxis.valueMin = 0
    bc.valueAxis.valueMax = 600
    bc.valueAxis.valueStep = 100
    bc.valueAxis.labels.fontName = "Helvetica"
    bc.valueAxis.labels.fontSize = 9
    bc.categoryAxis.categoryNames = cats_c
    bc.categoryAxis.labels.fontName = "Helvetica"
    bc.categoryAxis.labels.fontSize = 9
    bc.groupSpacing = 22
    bc.barSpacing = 4
    d.add(bc)
    leg = Legend()
    leg.x = 375
    leg.y = 285
    leg.fontName = "Helvetica"
    leg.fontSize = 9
    leg.deltax = 65
    leg.deltay = 16
    leg.dx = 14
    leg.dy = 10
    leg.columnMaximum = 2
    leg.colorNamePairs = [(colors.HexColor("#1f1f1f"), "Single"), (colors.HexColor("#bdbdbd"), "Multi")]
    d.add(leg)
    rl_pdf = fdir / "pub_census_housing_reportlab.pdf"
    renderPDF.drawToFile(d, str(rl_pdf))
    # Rasterize ReportLab PDF via pdftoppm at 200 DPI
    p5_prefix = fdir / "pub_census_raw"
    subprocess.run(["pdftoppm", "-png", "-r", "200", "-singlefile", str(rl_pdf), str(p5_prefix)], check=True)
    p5_raw = Image.open(f"{p5_prefix}.png").convert("RGB")
    p5 = fdir / "pub_census_housing_reportlab_scan.png"
    simulate_scan(p5_raw, seed=505, skew_deg=0.45, blur_radius=0.35, noise_sigma=5.0).save(p5)
    cases.append({
        "id": "pub_census_housing_reportlab_scan",
        "image_png": str(p5),
        "dpi": 200,
        "expect_abstain": False,
        "truth": {
            "is_chart": True,
            "categories": cats_c,
            "axis_low": 0.0,
            "axis_high": 600.0,
            "series": [
                {"name": "Single", "values": v_sf},
                {"name": "Multi", "values": v_mf},
            ],
        },
    })

    # 6. OECD annual CPI inflation (%) — isoluminant color chart copied in B&W (MUST abstain in BOTH modes!)
    fig, ax = plt.subplots(figsize=(7.6, 5.0), dpi=200)
    cats = ["2020", "2021", "2022", "2023"]
    x = np.arange(len(cats))
    v_food = [3.4, 4.1, 13.2, 8.9]
    v_nrg = [1.8, 15.4, 29.6, 2.4]
    # Isoluminant dark blue (#1f4e79, luma=72) and dark olive (#4f4e1a, luma=73) -> identical in B&W scan!
    ax.bar(x - w / 2, v_food, w, label="Food", facecolor="#1f4e79", edgecolor="black", linewidth=1.1)
    ax.bar(x + w / 2, v_nrg, w, label="Energy", facecolor="#4f4e1a", edgecolor="black", linewidth=1.1)
    ax.set_title("OECD Annual CPI Components (B&W Copy, %)", fontsize=12, fontweight="bold")
    ax.set_xticks(x)
    ax.set_xticklabels(cats, fontsize=10)
    ax.set_ylim(0, 35)
    ax.set_yticks([0, 5, 10, 15, 20, 25, 30, 35])
    ax.grid(axis="y", color="#cccccc", linewidth=0.7)
    ax.set_axisbelow(True)
    ax.legend(frameon=True, facecolor="white", edgecolor="black", loc="upper right")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    fig.tight_layout()
    p6 = fdir / "pub_oecd_cpi_isoluminant_bw_copy.png"
    simulate_scan(fig_to_pil(fig, 200), seed=606, skew_deg=0.55, blur_radius=0.5, noise_sigma=8.0, grayscale=True).save(p6)
    cases.append({
        "id": "pub_oecd_cpi_isoluminant_bw_copy",
        "image_png": str(p6),
        "dpi": 200,
        "expect_abstain": True,
        "truth": {
            "is_chart": True,
            "categories": cats,
            "axis_low": 0.0,
            "axis_high": 35.0,
            "series": [
                {"name": "Food", "values": v_food},
                {"name": "Energy", "values": v_nrg},
            ],
        },
    })

    return cases


def run_mode(bin_path: Path, cases: list[dict[str, Any]], out_dir: Path, mode_name: str, no_texture: bool) -> dict[str, Any]:
    mdir = out_dir / mode_name
    mdir.mkdir(parents=True, exist_ok=True)
    direct_preds: dict[str, Any] = {}
    contour_preds: dict[str, Any] = {}
    recons: dict[str, Any] = {}

    for c in cases:
        cid = case_id(c["id"])
        cmd = [
            str(bin_path),
            str(c["image_png"]),
            "--dpi",
            str(c["dpi"]),
            "--reader",
            "both",
            "--evidence",
            str(mdir / f"{cid}_evidence.png"),
        ]
        if no_texture:
            cmd.append("--no-texture")
        res = json.loads(subprocess.run(cmd, capture_output=True, text=True, check=True).stdout)
        direct_preds[cid] = res["direct"]
        contour_preds[cid] = res["contour"]
        recons[cid] = res["reconciliation"]

    truth_manifest = {
        "schema": "gutenberg.suite.v1",
        "opening_cases": [],
        "variants": cases,
        "impostors": [],
        "photocopy_sweep": [],
    }
    tpath = mdir / "truth.json"
    tpath.write_text(json.dumps(truth_manifest, indent=2), encoding="utf-8")
    (mdir / "reconciliations.json").write_text(json.dumps(recons, indent=2), encoding="utf-8")

    out: dict[str, Any] = {"reconciliations": recons}
    for reader, preds in [("direct", direct_preds), ("contour", contour_preds)]:
        pf = mdir / f"{reader}_preds.json"
        sf = mdir / f"{reader}_score.json"
        pf.write_text(json.dumps(preds, indent=2), encoding="utf-8")
        subprocess.run(
            [
                sys.executable,
                str(Path(__file__).resolve().parent / "score_charts.py"),
                "--truth",
                str(tpath),
                "--predictions",
                str(pf),
                "--out",
                str(sf),
            ],
            check=True,
            capture_output=True,
        )
        out[reader] = json.loads(sf.read_text(encoding="utf-8"))
    return out


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--bin", required=True, type=Path, help="Path to raster_chart_read binary")
    ap.add_argument("--out", required=True, type=Path, help="New directory for ablation results. Must not exist.")
    args = ap.parse_args()

    out = new_output(args.out, ap)
    cases = build_public_scanned_cases(out, None)

    full = run_mode(args.bin, cases, out, "with_texture", no_texture=False)
    notex = run_mode(args.bin, cases, out, "no_texture", no_texture=True)

    summary = {
        "with_texture": {r: full[r]["summary"]["variants"] for r in ("direct", "contour")},
        "no_texture": {r: notex[r]["summary"]["variants"] for r in ("direct", "contour")},
    }
    (out / "ablation_summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")

    print("=== SYNTHETIC RECONSTRUCTION TEXTURE ABLATION (WITH RESTORED 3.0/3.0 TIE CONTROL) ===")
    for mode_label, bucket in [("WITH TEXTURE (default)", full), ("NO TEXTURE (--no-texture)", notex)]:
        print(f"\n--- {mode_label} ---")
        for reader in ("direct", "contour"):
            sv = bucket[reader]["summary"]["variants"]
            print(
                f"  [{reader:7s}] wholly={sv['charts_wholly_correct']}/{sv['charts_total']} "
                f"abstained={sv['charts_abstained_series']} "
                f"full_acc={sv['full_population_acc']} acc_only={sv['accepted_only_acc']} "
                f"meas_acc={sv['measured_only_acc']} ws={sv['wrong_series_confident']} "
                f"unmatched={sv['unmatched_targets']} extra={sv['extra_predictions']}"
            )
            for c in cases:
                cid = c["id"]
                d = bucket[reader]["details"][cid]
                print(
                    f"    {reader:7s} {cid:38s} det={str(d['detected']):5s} "
                    f"acc={d['correct_associated']:2d}/{d['accepted_points']:2d}({d['total_points']:2d}) "
                    f"meas={d['measured_correct_associated']:2d}/{d['measured_points_evaluated']:2d} "
                    f"ws={d['wrong_series_confident']} abs={d['abstained_series']} "
                    f"unm={d['unmatched_targets']} ext={d['extra_predictions']}"
                )


if __name__ == "__main__":
    main()
