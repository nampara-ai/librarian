#!/usr/bin/env python3
"""Paired texture ON vs OFF ablation on unmodified official published statistical tables.

Every numeric table in this suite is transcribed verbatim (unmodified, with real
crossings and near-ties preserved) from official U.S. government publications:
- FRED / Federal Reserve H.15 annual constant maturity yields (`RIFLGFCY02NA`, `RIFLGFCY10NA`)
- U.S. EIA Electric Power Annual Table 3.1.A (`epa_03_01_a.html`, Form EIA-923)
- U.S. BLS Current Population Survey, Monthly Labor Review 2024 Chart 3 (`unemployment-rate-chart-3.stm`)

Provenance note:
The numeric tables are unmodified official publications; the raster images are
rendered locally (Matplotlib and ReportLab -> pdftoppm) in monochrome/print styles
and degraded with office-scan noise because this benchmark runs offline with no
third-party PDF downloads. Both `with_texture` and `no_texture` (`--no-texture`)
run on the exact same frozen PNGs and are scored under `score_charts_v2.py`.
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
    skew_deg: float = 0.55,
    blur_radius: float = 0.40,
    noise_sigma: float = 6.0,
    grayscale: bool = True,
) -> Image.Image:
    rng = np.random.default_rng(seed)
    out = img.convert("L").convert("RGB") if grayscale else img.convert("RGB")
    if abs(skew_deg) > 1e-3:
        out = out.rotate(skew_deg, resample=Image.Resampling.BICUBIC, fillcolor=(248, 248, 248))
    if blur_radius > 0.0:
        out = out.filter(ImageFilter.GaussianBlur(radius=blur_radius))
    arr = np.asarray(out, dtype=np.float32)
    h, w, _ = arr.shape
    grad_x = np.linspace(-4.5, 4.5, w, dtype=np.float32)[None, :, None]
    grad_y = np.linspace(-3.0, 3.5, h, dtype=np.float32)[:, None, None]
    noise = rng.normal(0.0, noise_sigma, size=(h, w, 1)).astype(np.float32)
    arr = np.clip(arr + grad_x + grad_y + noise, 0.0, 255.0).astype(np.uint8)
    return Image.fromarray(arr, mode="RGB")


def fig_to_pil(fig: Any, dpi: int = 200) -> Image.Image:
    buf = io.BytesIO()
    fig.savefig(buf, format="png", dpi=dpi, facecolor="white")
    plt.close(fig)
    buf.seek(0)
    return Image.open(buf).convert("RGB")


def build_published_cases(out_dir: Path) -> list[dict[str, Any]]:
    fdir = out_dir / "published_fixtures"
    fdir.mkdir(parents=True, exist_ok=True)
    cases: list[dict[str, Any]] = []
    w = 0.34

    # 1. FRED H.15 Annual Treasury Yields (RIFLGFCY02NA vs RIFLGFCY10NA, 2021-2025, %)
    #    UNMODIFIED: includes a 4-bp near-tie in 2022 (2.99 vs 2.95), a 16-bp near-tie in 2024 (4.37 vs 4.21),
    #    and TWO yield-curve crossings (2021->2022 inversion and 2024->2025 dis-inversion)!
    cats = ["2021", "2022", "2023", "2024", "2025"]
    x = np.arange(len(cats))
    y_2y = [0.27, 2.99, 4.58, 4.37, 3.81]
    y_10y = [1.45, 2.95, 3.96, 4.21, 4.29]
    fig, ax = plt.subplots(figsize=(7.8, 5.0), dpi=200)
    ax.plot(x, y_2y, color="#111111", linewidth=2.5, linestyle="-", label="2-Year")
    ax.plot(x, y_10y, color="#111111", linewidth=2.5, dashes=(5, 4), label="10-Year")
    ax.set_title("U.S. Treasury Constant Maturity Yields (FRED H.15, %)", fontsize=12, fontweight="bold")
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
    p1 = fdir / "auth_fred_treasury_yields_line.png"
    simulate_scan(fig_to_pil(fig, 200), seed=701, skew_deg=0.45, blur_radius=0.35, noise_sigma=5.0).save(p1)
    cases.append({
        "id": "auth_fred_treasury_yields_line",
        "image_png": str(p1),
        "dpi": 200,
        "expect_abstain": False,
        "source": "FRED / Federal Reserve Board H.15, RIFLGFCY02NA & RIFLGFCY10NA, annual 2021-2025 (% per annum), retrieved 2026-12-28",
        "notes": "Unmodified official figures; two crossings and a 0.04 pp near-tie in 2022.",
        "truth": {
            "is_chart": True,
            "categories": cats,
            "axis_low": 0.0,
            "axis_high": 6.0,
            "series": [
                {"name": "2-Year", "values": y_2y},
                {"name": "10-Year", "values": y_10y},
            ],
        },
    })

    # 2. EIA Electric Power Annual Table 3.1.A — Coal vs Nuclear Net Generation (2019-2025, TWh)
    #    UNMODIFIED (exact Table 3.1.A thousand MWh / 1000): TWO crossings (2019->2020, 2020->2021, 2022->2023)
    #    and a tight 16.5 TWh gap in 2020 (773.4 vs 789.9)!
    cats2 = ["2019", "2020", "2021", "2022", "2023", "2024", "2025"]
    x2 = np.arange(len(cats2))
    v_coal = [965.0, 773.4, 898.0, 831.5, 675.1, 652.2, 734.9]
    v_nuc = [809.4, 789.9, 779.6, 771.5, 774.9, 781.9, 785.3]
    fig, ax = plt.subplots(figsize=(8.2, 5.0), dpi=200)
    ax.plot(x2, v_coal, color="#111111", linewidth=2.5, linestyle="-", label="Coal")
    ax.plot(x2, v_nuc, color="#111111", linewidth=2.5, dashes=(5, 4), label="Nuclear")
    ax.set_title("U.S. Net Electricity Generation: Coal vs Nuclear (EIA Table 3.1.A, TWh)", fontsize=11.5, fontweight="bold")
    ax.set_xticks(x2)
    ax.set_xticklabels(cats2, fontsize=10)
    ax.set_xlim(-0.35, 6.35)
    ax.set_ylim(500, 1100)
    ax.set_yticks([500, 600, 700, 800, 900, 1000, 1100])
    ax.grid(axis="y", color="#cccccc", linewidth=0.7)
    ax.legend(frameon=False, loc="upper right", handlelength=3.4)
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    fig.tight_layout()
    p2 = fdir / "auth_eia_coal_vs_nuclear_line.png"
    simulate_scan(fig_to_pil(fig, 200), seed=702, skew_deg=-0.45, blur_radius=0.35, noise_sigma=5.0).save(p2)
    cases.append({
        "id": "auth_eia_coal_vs_nuclear_line",
        "image_png": str(p2),
        "dpi": 200,
        "expect_abstain": False,
        "source": "U.S. EIA Electric Power Annual Table 3.1.A (epa_03_01_a.html, Form EIA-923), 2019-2025, TWh (thousand MWh / 1000), retrieved 2026-12-28",
        "notes": "Unmodified official figures; three crossings and a 16.5 TWh near-tie in 2020.",
        "truth": {
            "is_chart": True,
            "categories": cats2,
            "axis_low": 500.0,
            "axis_high": 1100.0,
            "series": [
                {"name": "Coal", "values": v_coal},
                {"name": "Nuclear", "values": v_nuc},
            ],
        },
    })

    # 3. EIA Table 3.1.A — Utility-Scale Hydro vs Solar (2021-2025, TWh) — opposing diagonal hatching (/// vs \\\)
    cats3 = ["2021", "2022", "2023", "2024", "2025"]
    x3 = np.arange(len(cats3))
    v_hydro = [251.6, 254.8, 245.0, 242.9, 241.3]
    v_solar = [115.3, 143.8, 165.5, 219.8, 300.3]
    fig, ax = plt.subplots(figsize=(7.8, 5.0), dpi=200)
    ax.bar(x3 - w / 2, v_hydro, w, label="Hydro", facecolor="white", edgecolor="black", hatch="////", linewidth=1.3)
    ax.bar(x3 + w / 2, v_solar, w, label="Solar", facecolor="white", edgecolor="black", hatch="\\\\\\\\", linewidth=1.3)
    ax.set_title("U.S. Utility-Scale Hydro vs Solar Generation (EIA Table 3.1.A, TWh)", fontsize=11.5, fontweight="bold")
    ax.set_xticks(x3)
    ax.set_xticklabels(cats3, fontsize=10)
    ax.set_ylim(0, 350)
    ax.set_yticks([0, 50, 100, 150, 200, 250, 300, 350])
    ax.grid(axis="y", color="#cccccc", linewidth=0.7)
    ax.set_axisbelow(True)
    ax.legend(frameon=True, facecolor="white", edgecolor="black", loc="upper left")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    fig.tight_layout()
    p3 = fdir / "auth_eia_hydro_vs_solar_opposing_hatch.png"
    simulate_scan(fig_to_pil(fig, 200), seed=703, skew_deg=0.60, blur_radius=0.40, noise_sigma=6.0).save(p3)
    cases.append({
        "id": "auth_eia_hydro_vs_solar_opposing_hatch",
        "image_png": str(p3),
        "dpi": 200,
        "expect_abstain": False,
        "source": "U.S. EIA Electric Power Annual Table 3.1.A (epa_03_01_a.html), Conventional Hydroelectric vs Utility-Scale Solar, 2021-2025 (TWh), retrieved 2026-12-28",
        "notes": "Unmodified official figures; equal-density opposing /// vs \\\\ hatching.",
        "truth": {
            "is_chart": True,
            "categories": cats3,
            "axis_low": 0.0,
            "axis_high": 350.0,
            "series": [
                {"name": "Hydro", "values": v_hydro},
                {"name": "Solar", "values": v_solar},
            ],
        },
    })

    # 4. BLS CPS Chart 3 (unemployment-rate-chart-3.stm) — Q4 2020-Q4 2023 (%) — horizontal vs vertical hatching
    cats4 = ["2020", "2021", "2022", "2023"]
    x4 = np.arange(len(cats4))
    v_nohs = [9.7, 6.0, 5.2, 6.1]
    v_bach = [4.1, 2.2, 2.0, 2.1]
    fig, ax = plt.subplots(figsize=(7.6, 5.0), dpi=200)
    ax.bar(x4 - w / 2, v_nohs, w, label="No Diploma", facecolor="white", edgecolor="black", hatch="---", linewidth=1.2)
    ax.bar(x4 + w / 2, v_bach, w, label="Bachelor+", facecolor="white", edgecolor="black", hatch="|||", linewidth=1.2)
    ax.set_title("U.S. Q4 Unemployment Rate by Education (BLS CPS Chart 3, %)", fontsize=11.5, fontweight="bold")
    ax.set_xticks(x4)
    ax.set_xticklabels(cats4, fontsize=10)
    ax.set_ylim(0, 12)
    ax.set_yticks([0, 2, 4, 6, 8, 10, 12])
    ax.grid(axis="y", color="#cccccc", linewidth=0.7)
    ax.set_axisbelow(True)
    ax.legend(frameon=True, facecolor="white", edgecolor="black", loc="upper right")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    fig.tight_layout()
    p4 = fdir / "auth_bls_edu_unemp_hv_hatch.png"
    simulate_scan(fig_to_pil(fig, 200), seed=704, skew_deg=-0.50, blur_radius=0.40, noise_sigma=6.0).save(p4)
    cases.append({
        "id": "auth_bls_edu_unemp_hv_hatch",
        "image_png": str(p4),
        "dpi": 200,
        "expect_abstain": False,
        "source": "U.S. BLS Current Population Survey, MLR 2024 Chart 3 (unemployment-rate-chart-3.stm), Q4 2020-2023 (%), retrieved 2026-12-28",
        "notes": "Unmodified official figures; equal-density orthogonal --- vs ||| hatching.",
        "truth": {
            "is_chart": True,
            "categories": cats4,
            "axis_low": 0.0,
            "axis_high": 12.0,
            "series": [
                {"name": "No Diploma", "values": v_nohs},
                {"name": "Bachelor+", "values": v_bach},
            ],
        },
    })

    # 5. BLS CPS Chart 3 — Some College vs Total (Q4 2020-Q4 2023, %) — solid dark vs /// hatch, near-ties + crossover
    v_sc = [6.5, 3.8, 3.1, 3.0]
    v_tot = [6.0, 3.6, 2.9, 3.1]
    fig, ax = plt.subplots(figsize=(7.6, 5.0), dpi=200)
    ax.bar(x4 - w / 2, v_sc, w, label="Some College", facecolor="#1a1a1a", edgecolor="black", linewidth=1.2)
    ax.bar(x4 + w / 2, v_tot, w, label="Total", facecolor="white", edgecolor="black", hatch="///", linewidth=1.2)
    ax.set_title("U.S. Q4 Unemployment: Some College vs Total (BLS CPS Chart 3, %)", fontsize=11.5, fontweight="bold")
    ax.set_xticks(x4)
    ax.set_xticklabels(cats4, fontsize=10)
    ax.set_ylim(0, 8)
    ax.set_yticks([0, 2, 4, 6, 8])
    ax.grid(axis="y", color="#cccccc", linewidth=0.7)
    ax.set_axisbelow(True)
    ax.legend(frameon=True, facecolor="white", edgecolor="black", loc="upper right")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    fig.tight_layout()
    p5 = fdir / "auth_bls_somecol_vs_total_solid_hatch.png"
    simulate_scan(fig_to_pil(fig, 200), seed=705, skew_deg=0.50, blur_radius=0.45, noise_sigma=6.5).save(p5)
    cases.append({
        "id": "auth_bls_somecol_vs_total_solid_hatch",
        "image_png": str(p5),
        "dpi": 200,
        "expect_abstain": False,
        "source": "U.S. BLS Current Population Survey, MLR 2024 Chart 3 (unemployment-rate-chart-3.stm), Q4 2020-2023 (%), retrieved 2026-12-28",
        "notes": "Unmodified official figures; near-ties (3.8/3.6, 3.1/2.9, 3.0/3.1) and Q4 2023 crossover.",
        "truth": {
            "is_chart": True,
            "categories": cats4,
            "axis_low": 0.0,
            "axis_high": 8.0,
            "series": [
                {"name": "Some College", "values": v_sc},
                {"name": "Total", "values": v_tot},
            ],
        },
    })

    # 6. EIA Table 3.1.A — Natural Gas vs Coal (2021-2025, TWh) — ReportLab PDF solid dark vs light gray control
    d = Drawing(540, 350)
    d.add(Rect(0, 0, 540, 350, fillColor=colors.white, strokeColor=None))
    d.add(String(270, 326, "U.S. Net Generation: Gas vs Coal (EIA Table 3.1.A, TWh)", fontName="Helvetica-Bold", fontSize=11.5, textAnchor="middle"))
    bc = VerticalBarChart()
    bc.x = 65
    bc.y = 55
    bc.height = 235
    bc.width = 420
    cats6 = ["2021", "2022", "2023", "2024", "2025"]
    v_gas6 = [1579.2, 1687.1, 1806.1, 1869.9, 1811.0]
    v_coal6 = [898.0, 831.5, 675.1, 652.2, 734.9]
    bc.data = [v_gas6, v_coal6]
    bc.bars[0].fillColor = colors.HexColor("#1f1f1f")
    bc.bars[0].strokeColor = colors.black
    bc.bars[1].fillColor = colors.HexColor("#bdbdbd")
    bc.bars[1].strokeColor = colors.black
    bc.valueAxis.valueMin = 0
    bc.valueAxis.valueMax = 2400
    bc.valueAxis.valueStep = 400
    bc.valueAxis.labels.fontName = "Helvetica"
    bc.valueAxis.labels.fontSize = 9
    bc.valueAxis.labels.dx = -4
    bc.categoryAxis.categoryNames = cats6
    bc.categoryAxis.labels.fontName = "Helvetica"
    bc.categoryAxis.labels.fontSize = 9
    bc.groupSpacing = 20
    bc.barSpacing = 4
    d.add(bc)
    leg = Legend()
    leg.x = 345
    leg.y = 304
    leg.fontName = "Helvetica"
    leg.fontSize = 9
    leg.deltax = 65
    leg.deltay = 16
    leg.dx = 14
    leg.dy = 10
    leg.columnMaximum = 2
    leg.colorNamePairs = [(colors.HexColor("#1f1f1f"), "Natural Gas"), (colors.HexColor("#bdbdbd"), "Coal")]
    d.add(leg)
    rl_pdf = fdir / "auth_eia_gas_vs_coal_reportlab.pdf"
    renderPDF.drawToFile(d, str(rl_pdf))
    p6_prefix = fdir / "auth_eia_gas_raw"
    subprocess.run(["pdftoppm", "-png", "-r", "200", "-singlefile", str(rl_pdf), str(p6_prefix)], check=True)
    p6 = fdir / "auth_eia_gas_vs_coal_reportlab_gray.png"
    simulate_scan(Image.open(f"{p6_prefix}.png").convert("RGB"), seed=706, skew_deg=0.45, blur_radius=0.35, noise_sigma=5.0).save(p6)
    cases.append({
        "id": "auth_eia_gas_vs_coal_reportlab_gray",
        "image_png": str(p6),
        "dpi": 200,
        "expect_abstain": False,
        "source": "U.S. EIA Electric Power Annual Table 3.1.A (epa_03_01_a.html), Natural Gas vs Coal, 2021-2025 (TWh), retrieved 2026-12-28",
        "notes": "Unmodified official figures; ReportLab density-separable gray control (both texture ON & OFF should pass).",
        "truth": {
            "is_chart": True,
            "categories": cats6,
            "axis_low": 0.0,
            "axis_high": 2400.0,
            "series": [
                {"name": "Natural Gas", "values": v_gas6},
                {"name": "Coal", "values": v_coal6},
            ],
        },
    })

    # 7. BLS CPS Chart 3 — HS Grad vs Bachelor+ (Q4 2020-2023, %) — isoluminant B&W photocopy negative control
    v_hs = [7.9, 5.0, 3.8, 4.1]
    fig, ax = plt.subplots(figsize=(7.6, 5.0), dpi=200)
    ax.bar(x4 - w / 2, v_hs, w, label="HS Grad", facecolor="#1f4e79", edgecolor="black", linewidth=1.1)
    ax.bar(x4 + w / 2, v_bach, w, label="Bachelor+", facecolor="#4f4e1a", edgecolor="black", linewidth=1.1)
    ax.set_title("U.S. Q4 Unemployment: HS vs Bachelor+ (B&W Copy, BLS Chart 3, %)", fontsize=11, fontweight="bold")
    ax.set_xticks(x4)
    ax.set_xticklabels(cats4, fontsize=10)
    ax.set_ylim(0, 10)
    ax.set_yticks([0, 2, 4, 6, 8, 10])
    ax.grid(axis="y", color="#cccccc", linewidth=0.7)
    ax.set_axisbelow(True)
    ax.legend(frameon=True, facecolor="white", edgecolor="black", loc="upper right")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    fig.tight_layout()
    p7 = fdir / "auth_bls_hs_vs_bachelor_isoluminant_bw.png"
    simulate_scan(fig_to_pil(fig, 200), seed=707, skew_deg=0.55, blur_radius=0.50, noise_sigma=8.0, grayscale=True).save(p7)
    cases.append({
        "id": "auth_bls_hs_vs_bachelor_isoluminant_bw",
        "image_png": str(p7),
        "dpi": 200,
        "expect_abstain": True,
        "source": "U.S. BLS Current Population Survey, MLR 2024 Chart 3 (unemployment-rate-chart-3.stm), Q4 2020-2023 (%), retrieved 2026-12-28",
        "notes": "Unmodified official figures; isoluminant B&W copy — MUST abstain in BOTH texture ON and OFF.",
        "truth": {
            "is_chart": True,
            "categories": cats4,
            "axis_low": 0.0,
            "axis_high": 10.0,
            "series": [
                {"name": "HS Grad", "values": v_hs},
                {"name": "Bachelor+", "values": v_bach},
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
        sf = mdir / f"{reader}_score_v2.json"
        pf.write_text(json.dumps(preds, indent=2), encoding="utf-8")
        subprocess.run(
            [
                sys.executable,
                str(Path(__file__).resolve().parent / "score_charts_v2.py"),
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
    ap.add_argument("--out", required=True, type=Path, help="New directory for results. Must not exist.")
    args = ap.parse_args()

    out = new_output(args.out, ap)
    cases = build_published_cases(out)

    full = run_mode(args.bin, cases, out, "with_texture", no_texture=False)
    notex = run_mode(args.bin, cases, out, "no_texture", no_texture=True)

    summary = {
        "schema": "gutenberg.published_texture_ablation.v2",
        "with_texture": {r: full[r]["summary"]["variants"] for r in ("direct", "contour")},
        "no_texture": {r: notex[r]["summary"]["variants"] for r in ("direct", "contour")},
        "sources": {c["id"]: {"source": c["source"], "notes": c["notes"], "expect_abstain": c["expect_abstain"]} for c in cases},
    }
    (out / "ablation_summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")

    print("=== AUTHENTIC UNMODIFIED PUBLISHED-TABLE TEXTURE ABLATION (v2 SCORER) ===")
    for mode_label, bucket in [("WITH TEXTURE (default)", full), ("NO TEXTURE (--no-texture)", notex)]:
        print(f"\n--- {mode_label} ---")
        for reader in ("direct", "contour"):
            sv = bucket[reader]["summary"]["variants"]
            print(
                f"  [{reader:7s}] wholly={sv['charts_wholly_correct']}/{sv['charts_total']} "
                f"abstained={sv['charts_abstained_series']} "
                f"pts={sv['points_correct_associated']}/{sv['points_total']} "
                f"swaps={sv['demonstrable_swaps']} unreadable={sv['unreadable_series_name_points']} "
                f"val_err={sv['value_errors']} unassigned={sv['unassigned_marks']}"
            )
            for c in cases:
                cid = c["id"]
                d = bucket[reader]["details"][cid]
                print(
                    f"    {reader:7s} {cid:40s} wholly={str(d['wholly_correct']):5s} "
                    f"pts={d['correct_associated']:2d}/{d['total_points']:2d} "
                    f"swaps={d['demonstrable_swaps']} val_err={d['value_errors']} "
                    f"abs={d['abstained_series']} unm={d['unmatched_targets']}"
                )


if __name__ == "__main__":
    main()
