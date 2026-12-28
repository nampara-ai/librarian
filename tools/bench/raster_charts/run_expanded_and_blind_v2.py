#!/usr/bin/env python3
r"""Expanded capability stress tests and fresh untouched Blind v2 evaluation:
1. Controlled stress tests:
   - Opposing monochrome hatching patterns (/// vs \\\)
   - External right legend and external top legend
   - Frameless Economist/ggplot2 horizontal-gridline bar chart (no left spine)
   - Line charts: single-series, multi-series color, B&W copy abstention, monochrome solid vs dashed
   - Four harder non-chart impostors (financial statement, flowchart, ruled memo, equation box)
2. Fresh untouched Blind v2 trial (8 unseen charts across ReportLab horizontal bar,
   ReportLab line chart, PIL stacked hatch, frameless serif line, 300-DPI negative %,
   150-DPI log scale, skewed 180-DPI scan with external legend, and 4-series color).

All generated fixtures and outputs stay outside Git.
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
import matplotlib.patches as mpatches
import matplotlib.pyplot as plt
import numpy as np
from PIL import Image, ImageDraw, ImageFont
from reportlab.graphics import renderPDF
from reportlab.graphics.charts.barcharts import HorizontalBarChart
from reportlab.graphics.charts.linecharts import HorizontalLineChart
from reportlab.graphics.charts.legends import Legend
from reportlab.graphics.shapes import Drawing, Rect, String
from reportlab.lib import colors
from scipy import ndimage

sys.path.insert(0, str(Path(__file__).resolve().parent))
import score_charts
from trial_output import case_id, new_output


def run_reader(bin_path: Path, png: Path, dpi: float, ev_png: Path | None = None) -> dict[str, Any]:
    cmd = [str(bin_path), str(png), "--dpi", str(dpi), "--reader", "both"]
    if ev_png is not None:
        cmd.extend(["--evidence", str(ev_png)])
    proc = subprocess.run(cmd, capture_output=True, text=True, check=True)
    return json.loads(proc.stdout)


def build_stress_suite(out_dir: Path) -> dict[str, Any]:
    sdir = out_dir / "stress_fixtures"
    sdir.mkdir(parents=True, exist_ok=True)
    cases: list[dict[str, Any]] = []
    impostors: list[dict[str, Any]] = []

    # 1. Opposing monochrome hatching (/// vs \\\) + vector PDF control for Galileo comparison!
    fig, ax = plt.subplots(figsize=(7.2, 4.8), dpi=200)
    cats = ["Q1", "Q2", "Q3", "Q4"]
    v1 = [134.0, 82.0, 162.0, 108.0]
    v2 = [76.0, 154.0, 94.0, 178.0]
    x = np.arange(len(cats))
    w = 0.34
    ax.bar(x - w / 2, v1, width=w * 0.86, facecolor="white", edgecolor="black", linewidth=1.1, hatch="////", label="North", zorder=3)
    ax.bar(x + w / 2, v2, width=w * 0.86, facecolor="white", edgecolor="black", linewidth=1.1, hatch="\\\\\\\\", label="South", zorder=3)
    ax.set_ylim(0, 220)
    ax.set_yticks([0, 40, 80, 120, 160, 200])
    ax.set_xticks(x)
    ax.set_xticklabels(cats, fontsize=11)
    ax.set_title("Opposing Monochrome Hatching (/// vs \\\\\\)", fontsize=12.5, fontweight="bold")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    h1 = mpatches.Patch(facecolor="white", edgecolor="black", linewidth=1.1, hatch="////")
    h2 = mpatches.Patch(facecolor="white", edgecolor="black", linewidth=1.1, hatch="\\\\\\\\")
    ax.legend([h1, h2], ["North", "South"], loc="upper left", frameon=True, handlelength=2.5, handleheight=1.4)
    fig.tight_layout()
    p1 = sdir / "stress_dual_hatch_opposing.png"
    p1_vec = sdir / "stress_dual_hatch_opposing_vector.pdf"
    fig.savefig(p1, dpi=200, facecolor="white")
    fig.savefig(p1_vec, facecolor="white")
    plt.close(fig)
    cases.append({
        "id": "stress_dual_hatch_opposing",
        "dpi": 200,
        "image_png": str(p1),
        "vector_pdf": str(p1_vec),
        "truth": {
            "kind": "bar",
            "axis_low": 0.0,
            "axis_high": 220.0,
            "categories": cats,
            "series": [
                {"name": "North", "values": v1},
                {"name": "South", "values": v2},
            ],
        },
    })

    # 2. External right legend (ggplot2/Excel style outside right of plot)
    fig, ax = plt.subplots(figsize=(8.0, 4.6), dpi=200)
    cats2 = ["2022", "2023", "2024", "2025"]
    a2 = [54.0, 88.0, 72.0, 112.0]
    b2 = [92.0, 64.0, 108.0, 84.0]
    x2 = np.arange(len(cats2))
    ax.bar(x2 - 0.17, a2, width=0.30, color="#1f77b4", edgecolor="black", linewidth=0.9, label="Imports", zorder=3)
    ax.bar(x2 + 0.17, b2, width=0.30, color="#d95f02", edgecolor="black", linewidth=0.9, label="Exports", zorder=3)
    ax.set_ylim(0, 140)
    ax.set_yticks([0, 20, 40, 60, 80, 100, 120, 140])
    ax.set_xticks(x2)
    ax.set_xticklabels(cats2, fontsize=11)
    ax.set_title("Trade Balance (External Right Legend)", fontsize=12.5, fontweight="bold")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    ax.legend(loc="upper left", bbox_to_anchor=(1.03, 0.98), frameon=True, handlelength=2.2, handleheight=1.2)
    fig.tight_layout()
    p2 = sdir / "stress_external_right_legend.png"
    fig.savefig(p2, dpi=200, facecolor="white")
    plt.close(fig)
    cases.append({
        "id": "stress_external_right_legend",
        "dpi": 200,
        "image_png": str(p2),
        "truth": {
            "kind": "bar",
            "axis_low": 0.0,
            "axis_high": 140.0,
            "categories": cats2,
            "series": [
                {"name": "Imports", "values": a2},
                {"name": "Exports", "values": b2},
            ],
        },
    })

    # 3. External top horizontal legend (Economist/FT style above plot)
    fig, ax = plt.subplots(figsize=(7.4, 4.9), dpi=200)
    ax.bar(x2 - 0.17, a2, width=0.30, color="#2b5c8f", edgecolor="black", linewidth=0.9, label="Retail", zorder=3)
    ax.bar(x2 + 0.17, b2, width=0.30, color="#c0392b", edgecolor="black", linewidth=0.9, label="Wholesale", zorder=3)
    ax.set_ylim(0, 140)
    ax.set_yticks([0, 20, 40, 60, 80, 100, 120, 140])
    ax.set_xticks(x2)
    ax.set_xticklabels(cats2, fontsize=11)
    ax.set_title("Channel Revenue (External Top Legend)", fontsize=12.5, fontweight="bold", pad=34)
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    ax.legend(loc="lower center", bbox_to_anchor=(0.5, 1.01), ncol=2, frameon=False, handlelength=2.2, handleheight=1.2)
    fig.tight_layout()
    p3 = sdir / "stress_external_top_legend.png"
    fig.savefig(p3, dpi=200, facecolor="white")
    plt.close(fig)
    cases.append({
        "id": "stress_external_top_legend",
        "dpi": 200,
        "image_png": str(p3),
        "truth": {
            "kind": "bar",
            "axis_low": 0.0,
            "axis_high": 140.0,
            "categories": cats2,
            "series": [
                {"name": "Retail", "values": a2},
                {"name": "Wholesale", "values": b2},
            ],
        },
    })

    # 4. Frameless Economist/ggplot2 horizontal-gridline bar chart (NO left vertical spine!)
    fig, ax = plt.subplots(figsize=(7.2, 4.6), dpi=200)
    cats4 = ["Jan", "Feb", "Mar", "Apr", "May"]
    vals4 = [42.0, 68.0, 55.0, 91.0, 74.0]
    x4 = np.arange(len(cats4))
    ax.bar(x4, vals4, width=0.48, color="#1f618d", edgecolor="none", zorder=3)
    ax.set_ylim(0, 100)
    ax.set_yticks([0, 20, 40, 60, 80, 100])
    ax.set_xticks(x4)
    ax.set_xticklabels(cats4, fontsize=11)
    ax.set_title("Monthly Orders (Frameless Grid Style)", fontsize=12.5, fontweight="bold")
    for sp in ("top", "right", "left"):
        ax.spines[sp].set_visible(False)
    ax.spines["bottom"].set_linewidth(1.4)
    ax.spines["bottom"].set_color("black")
    ax.tick_params(axis="y", length=0)
    ax.yaxis.grid(True, linestyle="-", linewidth=1.0, color="#c8c8c8", zorder=0)
    fig.tight_layout()
    p4 = sdir / "stress_frameless_economist_bar.png"
    fig.savefig(p4, dpi=200, facecolor="white")
    plt.close(fig)
    cases.append({
        "id": "stress_frameless_economist_bar",
        "dpi": 200,
        "image_png": str(p4),
        "truth": {
            "kind": "bar",
            "axis_low": 0.0,
            "axis_high": 100.0,
            "categories": cats4,
            "series": [{"name": "Series 1", "values": vals4}],
        },
    })

    # 5. Single-series raster line chart
    fig, ax = plt.subplots(figsize=(7.2, 4.6), dpi=200)
    cats5 = ["2020", "2021", "2022", "2023", "2024", "2025"]
    vals5 = [28.0, 44.0, 39.0, 62.0, 58.0, 84.0]
    x5 = np.arange(len(cats5))
    ax.plot(x5, vals5, color="#1b4f72", linewidth=2.6, marker="o", markersize=6, zorder=3)
    ax.set_ylim(0, 100)
    ax.set_yticks([0, 20, 40, 60, 80, 100])
    ax.set_xticks(x5)
    ax.set_xticklabels(cats5, fontsize=11)
    ax.set_title("Annual Output Trend (Single Line)", fontsize=12.5, fontweight="bold")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    ax.yaxis.grid(True, linestyle="--", linewidth=0.6, color="#cccccc", zorder=0)
    fig.tight_layout()
    p5 = sdir / "stress_line_single.png"
    fig.savefig(p5, dpi=200, facecolor="white")
    plt.close(fig)
    cases.append({
        "id": "stress_line_single",
        "dpi": 200,
        "image_png": str(p5),
        "truth": {
            "kind": "line",
            "axis_low": 0.0,
            "axis_high": 100.0,
            "categories": cats5,
            "series": [{"name": "Series 1", "values": vals5}],
        },
    })

    # 6. Multi-series colored line chart + 7. B&W copy (must abstain!)
    fig, ax = plt.subplots(figsize=(7.4, 4.8), dpi=200)
    rev = [42.0, 58.0, 74.0, 66.0, 92.0]
    cost = [68.0, 46.0, 52.0, 82.0, 60.0]
    cats6 = ["2021", "2022", "2023", "2024", "2025"]
    x6 = np.arange(len(cats6))
    # Truly isoluminant blue (~106 luma) & burnt orange (~107 luma) so B&W copy collapses separability!
    ax.plot(x6, rev, color="#2b6cb0", linewidth=2.8, marker="o", markersize=6, label="Revenue", zorder=3)
    ax.plot(x6, cost, color="#c55a11", linewidth=2.8, marker="s", markersize=6, label="Cost", zorder=3)
    ax.set_ylim(0, 115)
    ax.set_yticks([0, 20, 40, 60, 80, 100])
    ax.set_xticks(x6)
    ax.set_xticklabels(cats6, fontsize=11)
    ax.set_title("Revenue vs Cost Trend (Color Lines)", fontsize=12.5, fontweight="bold")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    ax.yaxis.grid(True, linestyle="--", linewidth=0.6, color="#cccccc", zorder=0)
    ax.legend(loc="upper left", frameon=True, handlelength=2.8)
    fig.tight_layout()
    p6 = sdir / "stress_line_multi_color.png"
    fig.savefig(p6, dpi=200, facecolor="white")
    plt.close(fig)
    p7 = sdir / "stress_line_multi_bw_copy.png"
    Image.open(p6).convert("L").convert("RGB").save(p7)
    line_truth = {
        "kind": "line",
        "axis_low": 0.0,
        "axis_high": 115.0,
        "categories": cats6,
        "series": [
            {"name": "Revenue", "values": rev},
            {"name": "Cost", "values": cost},
        ],
    }
    cases.append({"id": "stress_line_multi_color", "dpi": 200, "image_png": str(p6), "truth": line_truth})
    cases.append({"id": "stress_line_multi_bw_copy", "dpi": 200, "image_png": str(p7), "truth": line_truth})

    # 8. Monochrome black-and-white line chart: solid vs dashed
    fig, ax = plt.subplots(figsize=(7.4, 4.8), dpi=200)
    act = [32.0, 54.0, 48.0, 76.0, 88.0]
    fct = [72.0, 64.0, 82.0, 52.0, 42.0]
    ax.plot(x6, act, color="black", linewidth=2.6, linestyle="-", label="Actual", zorder=3)
    ax.plot(x6, fct, color="black", linewidth=2.6, linestyle="--", dashes=(5, 4), label="Forecast", zorder=3)
    ax.set_ylim(0, 115)
    ax.set_yticks([0, 20, 40, 60, 80, 100])
    ax.set_xticks(x6)
    ax.set_xticklabels(cats6, fontsize=11)
    ax.set_title("Actual vs Forecast (Solid vs Dashed B&W)", fontsize=12.5, fontweight="bold")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    ax.yaxis.grid(True, linestyle=":", linewidth=0.5, color="#cccccc", zorder=0)
    ax.legend(loc="upper left", frameon=True, handlelength=3.2)
    fig.tight_layout()
    p8 = sdir / "stress_line_solid_vs_dashed.png"
    fig.savefig(p8, dpi=200, facecolor="white")
    plt.close(fig)
    cases.append({
        "id": "stress_line_solid_vs_dashed",
        "dpi": 200,
        "image_png": str(p8),
        "truth": {
            "kind": "line",
            "axis_low": 0.0,
            "axis_high": 115.0,
            "categories": cats6,
            "series": [
                {"name": "Actual", "values": act},
                {"name": "Forecast", "values": fct},
            ],
        },
    })

    # 4 Harder Non-Chart Impostors
    try:
        fb = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 26)
        fr = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 22)
    except OSError:
        fb = ImageFont.load_default()
        fr = fb

    # Impostor A: Borderless financial statement with horizontal subtotal rules
    im_a = Image.new("RGB", (1300, 860), "white")
    da = ImageDraw.Draw(im_a)
    da.text((80, 45), "Consolidated Statement of Income ($M)", fill="black", font=fb)
    da.line([(80, 105), (1200, 105)], fill="black", width=2)
    rows_fin = [
        ("Item", "2023", "2024", "2025"),
        ("Gross Sales", "1,420", "1,580", "1,710"),
        ("Cost of Goods", "890", "960", "1,020"),
        ("Gross Profit", "530", "620", "690"),
        ("Operating Expense", "310", "340", "360"),
        ("Net Income", "220", "280", "330"),
    ]
    for i, r in enumerate(rows_fin):
        y = 135 + i * 95
        if i in (1, 3, 5):
            da.line([(80, y - 14), (1200, y - 14)], fill=(150, 150, 150), width=1)
        da.text((90, y), r[0], fill="black", font=fb if i in (0, 3, 5) else fr)
        da.text((620, y), r[1], fill="black", font=fr)
        da.text((820, y), r[2], fill="black", font=fr)
        da.text((1020, y), r[3], fill="black", font=fr)
    da.line([(80, 710), (1200, 710)], fill="black", width=3)
    pa = sdir / "impostor_financial_statement.png"
    im_a.save(pa)
    impostors.append({"id": "impostor_financial_statement", "image_png": str(pa), "truth": {"is_chart": False}})

    # Impostor B: Multi-section ruled memorandum (4 evenly spaced horizontal divider rules!)
    im_b = Image.new("RGB", (1300, 900), "white")
    db = ImageDraw.Draw(im_b)
    db.text((90, 40), "Safety Inspection Schedule", fill="black", font=fb)
    for sec in range(4):
        y = 140 + sec * 180
        db.line([(90, y), (1180, y)], fill=(130, 130, 130), width=2)
        db.text((100, y + 25), f"Section {sec + 1}: Routine equipment verification and pressure log", fill="black", font=fr)
        db.text((100, y + 68), "Inspector signature required on floor copy prior to shift turnover.", fill="black", font=fr)
    pb = sdir / "impostor_prose_with_rules.png"
    im_b.save(pb)
    impostors.append({"id": "impostor_prose_with_rules", "image_png": str(pb), "truth": {"is_chart": False}})

    # Impostor C: Process flowchart with arrows
    im_c = Image.new("RGB", (1300, 840), "white")
    dc = ImageDraw.Draw(im_c)
    dc.text((420, 40), "Batch Approval Workflow", fill="black", font=fb)
    steps = [(100, 260, 350, 370, "1. Intake"), (500, 260, 760, 370, "2. Assay"), (910, 260, 1180, 370, "3. Release"), (500, 520, 760, 630, "4. Rework")]
    for bx0, by0, bx1, by1, txt in steps:
        dc.rectangle([bx0, by0, bx1, by1], fill=(242, 246, 252), outline="black", width=2)
        dc.text((bx0 + 35, by0 + 40), txt, fill="black", font=fr)
    dc.line([(350, 315), (500, 315)], fill="black", width=3)
    dc.line([(760, 315), (910, 315)], fill="black", width=3)
    dc.line([(630, 370), (630, 520)], fill="black", width=3)
    pc = sdir / "impostor_flowchart.png"
    im_c.save(pc)
    impostors.append({"id": "impostor_flowchart", "image_png": str(pc), "truth": {"is_chart": False}})

    # Impostor D: Framed equation / engineering note box
    im_d = Image.new("RGB", (1300, 820), "white")
    dd = ImageDraw.Draw(im_d)
    dd.rectangle([120, 120, 1160, 680], fill=(250, 250, 250), outline="black", width=3)
    dd.text((180, 180), "Calibration Reference Formula", fill="black", font=fb)
    dd.line([(180, 235), (1080, 235)], fill="black", width=2)
    dd.text((180, 290), "y = m * x + b   (tolerance +/- 0.5 units)", fill="black", font=fr)
    dd.text((180, 370), "Range: 0 to 200 at 200 DPI nominal sampling", fill="black", font=fr)
    dd.text((180, 450), "Ref: Section 4.2, Internal Quality Manual", fill="black", font=fr)
    pd = sdir / "impostor_equation_box.png"
    im_d.save(pd)
    impostors.append({"id": "impostor_equation_box", "image_png": str(pd), "truth": {"is_chart": False}})

    return {"cases": cases, "impostors": impostors}


def build_blind_v2_suite(out_dir: Path) -> list[dict[str, Any]]:
    """Build 7 brand-new unseen Blind v2 charts spanning distinct engines, layouts, fonts, DPIs, and skew."""
    bdir = out_dir / "blind_v2_fixtures"
    bdir.mkdir(parents=True, exist_ok=True)
    cases: list[dict[str, Any]] = []

    # Blind2-1: ReportLab HorizontalBarChart -> PDF -> pdftoppm 200 DPI
    p1_pdf = bdir / "blind2_01_reportlab_horiz.pdf"
    d = Drawing(560, 340)
    d.add(Rect(0, 0, 560, 340, fillColor=colors.white, strokeColor=None))
    d.add(String(150, 312, "Warehouse Capacity (ReportLab)", fontName="Helvetica-Bold", fontSize=14))
    hbc = HorizontalBarChart()
    hbc.x = 115
    hbc.y = 55
    hbc.height = 225
    hbc.width = 400
    hbc.data = [[145.0, 218.0, 96.0, 174.0]]
    hbc.valueAxis.valueMin = 0
    hbc.valueAxis.valueMax = 250
    hbc.valueAxis.valueStep = 50
    hbc.valueAxis.labels.fontName = "Helvetica"
    hbc.valueAxis.labels.fontSize = 10
    hbc.categoryAxis.labels.fontName = "Helvetica"
    hbc.categoryAxis.labels.fontSize = 10
    hbc.categoryAxis.categoryNames = ["Depot A", "Depot B", "Depot C", "Depot D"]
    hbc.bars[0].fillColor = colors.HexColor("#2c3e50")
    d.add(hbc)
    renderPDF.drawToFile(d, str(p1_pdf))
    subprocess.run(["pdftoppm", "-png", "-r", "200", "-singlefile", str(p1_pdf), str(bdir / "blind2_01_reportlab_horiz")], check=True)
    cases.append({
        "id": "blind2_01_reportlab_horiz",
        "dpi": 200,
        "image_png": str(bdir / "blind2_01_reportlab_horiz.png"),
        "truth": {
            "kind": "horizontal_bar",
            "axis_low": 0.0,
            "axis_high": 250.0,
            # ReportLab HorizontalBarChart draws index 0 at bottom -> top-to-bottom is reversed!
            "categories": ["Depot D", "Depot C", "Depot B", "Depot A"],
            "series": [{"name": "Series 1", "values": [174.0, 96.0, 218.0, 145.0]}],
        },
    })

    # Blind2-2: ReportLab HorizontalLineChart -> PDF -> pdftoppm 200 DPI
    p2_pdf = bdir / "blind2_02_reportlab_line.pdf"
    d2 = Drawing(560, 350)
    d2.add(Rect(0, 0, 560, 350, fillColor=colors.white, strokeColor=None))
    d2.add(String(150, 322, "Quarterly Defect Rate (ReportLab)", fontName="Helvetica-Bold", fontSize=14))
    lc = HorizontalLineChart()
    lc.x = 75
    lc.y = 55
    lc.height = 230
    lc.width = 435
    lc.data = [
        [32.0, 48.0, 38.0, 64.0, 52.0],
        [70.0, 56.0, 62.0, 44.0, 78.0],
    ]
    lc.categoryAxis.categoryNames = ["2021", "2022", "2023", "2024", "2025"]
    lc.categoryAxis.labels.fontName = "Helvetica"
    lc.categoryAxis.labels.fontSize = 10
    lc.valueAxis.valueMin = 0
    lc.valueAxis.valueMax = 100
    lc.valueAxis.valueStep = 20
    lc.valueAxis.labels.fontName = "Helvetica"
    lc.valueAxis.labels.fontSize = 10
    lc.lines[0].strokeColor = colors.HexColor("#1f618d")
    lc.lines[0].strokeWidth = 2.2
    lc.lines[1].strokeColor = colors.HexColor("#c0392b")
    lc.lines[1].strokeWidth = 2.2
    d2.add(lc)
    leg2 = Legend()
    leg2.x = 95
    leg2.y = 274
    leg2.dx = 22
    leg2.dy = 3
    leg2.fontName = "Helvetica"
    leg2.fontSize = 10
    leg2.columnMaximum = 2
    leg2.colorNamePairs = [
        (colors.HexColor("#1f618d"), "Line A"),
        (colors.HexColor("#c0392b"), "Line B"),
    ]
    d2.add(leg2)
    renderPDF.drawToFile(d2, str(p2_pdf))
    subprocess.run(["pdftoppm", "-png", "-r", "200", "-singlefile", str(p2_pdf), str(bdir / "blind2_02_reportlab_line")], check=True)
    cases.append({
        "id": "blind2_02_reportlab_line",
        "dpi": 200,
        "image_png": str(bdir / "blind2_02_reportlab_line.png"),
        "truth": {
            "kind": "line",
            "axis_low": 0.0,
            "axis_high": 100.0,
            "categories": ["2021", "2022", "2023", "2024", "2025"],
            "series": [
                {"name": "Line A", "values": [32.0, 48.0, 38.0, 64.0, 52.0]},
                {"name": "Line B", "values": [70.0, 56.0, 62.0, 44.0, 78.0]},
            ],
        },
    })

    # Blind2-3: Independent PIL stacked bar chart (solid black + /// hatch, Liberation Sans)
    im3 = Image.new("RGB", (1340, 880), "white")
    dr3 = ImageDraw.Draw(im3)
    ft3 = ImageFont.truetype("/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf", 29)
    fa3 = ImageFont.truetype("/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf", 22)
    x0, y0, x1, y1 = 185, 130, 1240, 730
    dr3.text((350, 42), "Energy Mix by Quarter (PIL Stacked)", fill="black", font=ft3)
    dr3.line([(x0, y0), (x0, y1), (x1, y1)], fill="black", width=3)
    for tv in [0, 50, 100, 150, 200]:
        ty = int(round(y1 - (tv / 200.0) * (y1 - y0)))
        dr3.line([(x0 - 10, ty), (x0, ty)], fill="black", width=2)
        bb = dr3.textbbox((0, 0), str(tv), font=fa3)
        dr3.text((x0 - 22 - (bb[2] - bb[0]), ty - (bb[3] - bb[1]) // 2 - 2), str(tv), fill="black", font=fa3)
    c3 = ["Q1", "Q2", "Q3", "Q4"]
    b3_bot = [65.0, 90.0, 55.0, 82.0]
    b3_top = [45.0, 58.0, 72.0, 64.0]
    slot_w = (x1 - x0) / 4.0
    for i, cat in enumerate(c3):
        cx = x0 + (i + 0.5) * slot_w
        bx0, bx1 = int(cx - 48), int(cx + 48)
        mid_y = int(round(y1 - (b3_bot[i] / 200.0) * (y1 - y0)))
        top_y = int(round(y1 - ((b3_bot[i] + b3_top[i]) / 200.0) * (y1 - y0)))
        dr3.rectangle([bx0, mid_y, bx1, y1], fill=(15, 15, 15), outline="black", width=2)
        dr3.rectangle([bx0, top_y, bx1, mid_y], fill="white", outline="black", width=2)
        for d_off in range(-(mid_y - top_y), (bx1 - bx0) + (mid_y - top_y), 10):
            p0x = max(bx0, bx0 + d_off)
            p0y = mid_y - max(0, -d_off)
            p1x = min(bx1, bx0 + d_off + (mid_y - top_y))
            p1y = mid_y - (p1x - (bx0 + d_off))
            if p0x < p1x:
                dr3.line([(p0x, max(top_y, p0y)), (p1x, max(top_y, p1y))], fill="black", width=2)
        dr3.rectangle([bx0, top_y, bx1, mid_y], outline="black", width=2)
        bb = dr3.textbbox((0, 0), cat, font=fa3)
        dr3.text((int(cx - (bb[2] - bb[0]) / 2), y1 + 18), cat, fill="black", font=fa3)
    # Legend top-left
    lx, ly = 215, 145
    dr3.rectangle([lx, ly, lx + 235, ly + 102], fill="white", outline=(80, 80, 80), width=2)
    dr3.rectangle([lx + 14, ly + 14, lx + 68, ly + 42], fill=(15, 15, 15), outline="black", width=2)
    dr3.text((lx + 82, ly + 16), "Thermal", fill="black", font=fa3)
    sx0, sy0, sx1, sy1 = lx + 14, ly + 56, lx + 68, ly + 84
    dr3.rectangle([sx0, sy0, sx1, sy1], fill="white", outline="black", width=2)
    for d_off in range(-(sy1 - sy0), (sx1 - sx0) + (sy1 - sy0), 10):
        p0x = max(sx0, sx0 + d_off)
        p0y = sy1 - max(0, -d_off)
        p1x = min(sx1, sx0 + d_off + (sy1 - sy0))
        p1y = sy1 - (p1x - (sx0 + d_off))
        if p0x < p1x:
            dr3.line([(p0x, max(sy0, p0y)), (p1x, max(sy0, p1y))], fill="black", width=2)
    dr3.rectangle([sx0, sy0, sx1, sy1], outline="black", width=2)
    dr3.text((lx + 82, ly + 58), "Hydro", fill="black", font=fa3)
    p3 = bdir / "blind2_03_pil_stacked_hatch.png"
    im3.save(p3)
    cases.append({
        "id": "blind2_03_pil_stacked_hatch",
        "dpi": 200,
        "image_png": str(p3),
        "truth": {
            "kind": "stacked_bar",
            "axis_low": 0.0,
            "axis_high": 200.0,
            "categories": c3,
            "series": [
                {"name": "Thermal", "values": b3_bot},
                {"name": "Hydro", "values": b3_top},
            ],
        },
    })

    # Blind2-4: Frameless Economist-style Liberation Serif 2-series color line chart with top legend
    with plt.rc_context({"font.family": "Liberation Serif"}):
        fig, ax = plt.subplots(figsize=(7.4, 4.8), dpi=200)
        c4 = ["2019", "2020", "2021", "2022", "2023", "2024"]
        eu = [18.0, 26.0, 34.0, 48.0, 42.0, 56.0]
        us = [44.0, 38.0, 52.0, 61.0, 74.0, 68.0]
        x4 = np.arange(len(c4))
        ax.plot(x4, eu, color="#006699", linewidth=2.6, label="Europe", zorder=3)
        ax.plot(x4, us, color="#cc3333", linewidth=2.6, label="Americas", zorder=3)
        ax.set_ylim(0, 80)
        ax.set_yticks([0, 20, 40, 60, 80])
        ax.set_xticks(x4)
        ax.set_xticklabels(c4, fontsize=10.5)
        ax.set_title("Regional Growth Index (Frameless Serif)", fontsize=12.5, fontweight="bold", pad=32)
        for sp in ("top", "right", "left"):
            ax.spines[sp].set_visible(False)
        ax.spines["bottom"].set_linewidth(1.3)
        ax.tick_params(axis="y", length=0)
        ax.yaxis.grid(True, linestyle="-", linewidth=0.9, color="#cccccc", zorder=0)
        ax.legend(loc="lower center", bbox_to_anchor=(0.5, 1.01), ncol=2, frameon=False, handlelength=2.8)
        fig.tight_layout()
        p4 = bdir / "blind2_04_frameless_line.png"
        fig.savefig(p4, dpi=200, facecolor="white")
        plt.close(fig)
    cases.append({
        "id": "blind2_04_frameless_line",
        "dpi": 200,
        "image_png": str(p4),
        "truth": {
            "kind": "line",
            "axis_low": 0.0,
            "axis_high": 80.0,
            "categories": c4,
            "series": [
                {"name": "Europe", "values": eu},
                {"name": "Americas", "values": us},
            ],
        },
    })

    # Blind2-5: 300 DPI FreeSans negative percentage bar chart (-15% .. +25%)
    with plt.rc_context({"font.family": "FreeSans"}):
        fig, ax = plt.subplots(figsize=(6.8, 4.4), dpi=300)
        c5 = ["Q1", "Q2", "Q3", "Q4"]
        v5 = [14.5, -8.2, 21.0, -11.4]
        x5 = np.arange(len(c5))
        ax.bar(x5, v5, width=0.46, color="#2e7d32", edgecolor="black", linewidth=0.9, zorder=3)
        ax.axhline(0, color="black", linewidth=1.2, zorder=4)
        ax.set_ylim(-15, 25)
        ax.set_yticks([-15, -10, -5, 0, 5, 10, 15, 20, 25])
        ax.set_yticklabels(["-15%", "-10%", "-5%", "0%", "5%", "10%", "15%", "20%", "25%"], fontsize=10)
        ax.set_xticks(x5)
        ax.set_xticklabels(c5, fontsize=11)
        ax.set_title("Quarterly YoY Margin Change (300 DPI)", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        fig.tight_layout()
        p5 = bdir / "blind2_05_300dpi_percent_neg.png"
        fig.savefig(p5, dpi=300, facecolor="white")
        plt.close(fig)
    cases.append({
        "id": "blind2_05_300dpi_percent_neg",
        "dpi": 300,
        "image_png": str(p5),
        "truth": {
            "kind": "bar",
            "axis_low": -15.0,
            "axis_high": 25.0,
            "categories": c5,
            "series": [{"name": "Series 1", "values": v5}],
        },
    })

    # Blind2-6: 150 DPI Liberation Sans log-scale bar chart (1..10000)
    with plt.rc_context({"font.family": "Liberation Sans"}):
        fig, ax = plt.subplots(figsize=(6.8, 4.5), dpi=150)
        c6 = ["Node 1", "Node 2", "Node 3", "Node 4"]
        v6 = [24.0, 380.0, 4200.0, 115.0]
        x6 = np.arange(len(c6))
        ax.bar(x6, v6, width=0.48, color="#5d6d7e", edgecolor="black", linewidth=0.9, zorder=3)
        ax.set_yscale("log")
        ax.set_ylim(1, 10000)
        ax.set_yticks([1, 10, 100, 1000, 10000])
        ax.set_yticklabels(["1", "10", "100", "1000", "10000"], fontsize=10)
        ax.set_xticks(x6)
        ax.set_xticklabels(c6, fontsize=10.5)
        ax.set_title("Packet Volume (150 DPI Log)", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        fig.tight_layout()
        p6 = bdir / "blind2_06_150dpi_log_bar.png"
        fig.savefig(p6, dpi=150, facecolor="white")
        plt.close(fig)
    cases.append({
        "id": "blind2_06_150dpi_log_bar",
        "dpi": 150,
        "image_png": str(p6),
        "truth": {
            "kind": "bar",
            "log": True,
            "axis_low": 1.0,
            "axis_high": 10000.0,
            "categories": c6,
            "series": [{"name": "Series 1", "values": v6}],
        },
    })

    # Blind2-7: Skewed (1.1 deg), noisy 180-DPI scanned grouped bar chart with external right legend
    with plt.rc_context({"font.family": "Liberation Sans"}):
        fig, ax = plt.subplots(figsize=(7.8, 4.6), dpi=180)
        c7 = ["2022", "2023", "2024", "2025"]
        s7a = [68.0, 112.0, 94.0, 142.0]
        s7b = [104.0, 74.0, 132.0, 86.0]
        x7 = np.arange(len(c7))
        ax.bar(x7 - 0.17, s7a, width=0.30, color="black", edgecolor="black", linewidth=1.0, label="Core", zorder=3)
        ax.bar(x7 + 0.17, s7b, width=0.30, facecolor="white", edgecolor="black", linewidth=1.0, hatch="///", label="Aux", zorder=3)
        ax.set_ylim(0, 160)
        ax.set_yticks([0, 40, 80, 120, 160])
        ax.set_xticks(x7)
        ax.set_xticklabels(c7, fontsize=11)
        ax.set_title("Plant Load (Skewed 180-DPI Scan)", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        ax.legend(loc="upper left", bbox_to_anchor=(1.03, 0.96), frameon=True, handlelength=2.4, handleheight=1.3)
        fig.tight_layout()
        raw7 = bdir / "blind2_07_raw.png"
        fig.savefig(raw7, dpi=180, facecolor="white")
        plt.close(fig)
        # Apply realistic scan noise + 1.1 deg skew
        rng = np.random.default_rng(777)
        arr = np.array(Image.open(raw7).convert("L"), dtype=np.float32) / 255.0
        arr = ndimage.gaussian_filter(arr, sigma=0.45)
        arr = np.clip(arr + rng.normal(0.0, 0.015, size=arr.shape), 0.0, 1.0)
        im7 = Image.fromarray((arr * 255).round().astype(np.uint8), mode="L").rotate(1.1, resample=Image.Resampling.BICUBIC, fillcolor=255).convert("RGB")
        p7 = bdir / "blind2_07_skewed_scan_ext_legend.png"
        im7.save(p7)
    cases.append({
        "id": "blind2_07_skewed_scan_ext_legend",
        "dpi": 180,
        "image_png": str(p7),
        "truth": {
            "kind": "bar",
            "axis_low": 0.0,
            "axis_high": 160.0,
            "categories": c7,
            "series": [
                {"name": "Core", "values": s7a},
                {"name": "Aux", "values": s7b},
            ],
        },
    })

    return cases


def evaluate_bucket(bin_path: Path, items: list[dict[str, Any]], impostors: list[dict[str, Any]], out_dir: Path, name: str) -> dict[str, Any]:
    ev_dir = out_dir / f"{name}_evidence"
    ev_dir.mkdir(parents=True, exist_ok=True)
    direct_preds: dict[str, Any] = {}
    contour_preds: dict[str, Any] = {}
    for c in items:
        cid = case_id(c["id"])
        res = run_reader(bin_path, Path(c["image_png"]), float(c["dpi"]), ev_dir / f"{cid}_ev.png")
        direct_preds[cid] = res["direct"]
        contour_preds[cid] = res["contour"]
    for imp in impostors:
        cid = case_id(imp["id"])
        res = run_reader(bin_path, Path(imp["image_png"]), 200.0, None)
        direct_preds[cid] = res["direct"]
        contour_preds[cid] = res["contour"]

    truth_manifest = {
        "schema": "gutenberg.suite.v1",
        "opening_cases": [],
        "variants": items,
        "impostors": impostors,
        "photocopy_sweep": [],
    }
    tpath = out_dir / f"{name}_truth.json"
    tpath.write_text(json.dumps(truth_manifest, indent=2), encoding="utf-8")

    out: dict[str, Any] = {}
    for label, preds in [("direct", direct_preds), ("contour", contour_preds)]:
        pf = out_dir / f"{name}_{label}_preds.json"
        sf = out_dir / f"{name}_{label}_score.json"
        pf.write_text(json.dumps(preds, indent=2), encoding="utf-8")
        subprocess.run(
            [sys.executable, str(Path(__file__).resolve().parent / "score_charts.py"), "--truth", str(tpath), "--predictions", str(pf), "--out", str(sf)],
            check=True,
            capture_output=True,
        )
        out[label] = json.loads(sf.read_text(encoding="utf-8"))
    return out


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--bin", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path, help="New directory for trial results. Must not exist.")
    ap.add_argument("--only", choices=["stress", "blind_v2", "both"], default="both")
    args = ap.parse_args()
    out = new_output(args.out, ap)

    runs: list[tuple[str, dict[str, Any]]] = []
    if args.only in ("stress", "both"):
        stress = build_stress_suite(out)
        runs.append(("STRESS CAPABILITIES", evaluate_bucket(args.bin, stress["cases"], stress["impostors"], out, "stress")))
    if args.only in ("blind_v2", "both"):
        blind2 = build_blind_v2_suite(out)
        runs.append(("BLIND V2 (7 UNSEEN)", evaluate_bucket(args.bin, blind2, [], out, "blind_v2")))

    for title, sc in runs:
        print(f"\n=== {title} ===")
        for reader in ("direct", "contour"):
            print(f"  [{reader}] variants={json.dumps(sc[reader]['summary']['variants'])}")
            if sc[reader]["summary"]["impostors"]["impostors_total"] > 0:
                print(f"  [{reader}] impostors={json.dumps(sc[reader]['summary']['impostors'])}")
            for cid, d in sc[reader]["details"].items():
                if not d.get("is_chart", True):
                    print(f"    {reader:7s} {cid:34s} IMPOSTOR rej={d['rejected_correctly']}")
                else:
                    print(f"    {reader:7s} {cid:34s} det={str(d['detected']):5s} acc={d['correct_associated']:2d}/{d['accepted_points']:2d}({d['total_points']:2d}) ws={d['wrong_series_confident']} abs={d['abstained_series']}")


if __name__ == "__main__":
    main()
