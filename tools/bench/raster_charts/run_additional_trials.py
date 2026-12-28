#!/usr/bin/env python3
"""Run additional reproducible controls and blind generalization trials:
1. Native-words vs OCR paired comparison on opening cases 1..5 (separates
   raster geometry/ink accuracy from Tesseract OCR errors).
2. Studio column_charts panel-fill & close-label fusion control.
3. Fresh blind generalization trial (5 unseen charts across ReportLab,
   Liberation Serif 150 DPI, FreeSans 300 DPI, 3-series color, and scanned PDF).
4. Peak RSS (/usr/bin/time -v) and ordinary non-chart page overhead.

All generated files and outputs stay in an external directory outside Git.
"""

from __future__ import annotations

import argparse
import io
import json
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np
from PIL import Image, ImageDraw, ImageFont
from reportlab.graphics import renderPDF
from reportlab.graphics.charts.barcharts import VerticalBarChart
from reportlab.graphics.charts.legends import Legend
from reportlab.graphics.shapes import Drawing, Rect, String
from reportlab.lib import colors
from reportlab.lib.utils import ImageReader
from reportlab.pdfgen import canvas as rl_canvas

sys.path.insert(0, str(Path(__file__).resolve().parent))
import score_charts


import os


def measure_rss_and_wall(cmd: list[str]) -> tuple[dict[str, Any], float, int]:
    """Run command and return (parsed_json, wall_ms, max_rss_kb) via wait4."""
    t0 = time.perf_counter()
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    stdout_chunks: list[str] = []
    assert proc.stdout is not None and proc.stderr is not None
    out_text = proc.stdout.read()
    err_text = proc.stderr.read()
    _, status, rusage = os.wait4(proc.pid, 0)
    wall_ms = round((time.perf_counter() - t0) * 1000.0, 2)
    if not os.WIFEXITED(status) or os.WEXITSTATUS(status) != 0:
        raise RuntimeError(f"Command failed ({status}): {err_text}")
    rss_kb = int(rusage.ru_maxrss)
    data = json.loads(out_text)
    return data, wall_ms, rss_kb


def run_native_words_paired(
    suite: Path,
    bin_path: Path,
    librarian_bin: Path,
    pdfium_so: Path,
    out_dir: Path,
) -> dict[str, Any]:
    """Extract exact native PDF words from case_01..05_vector.pdf via librarian parse --words,
    map them into 200-DPI pixel coordinates, and feed them to raster_chart_read --words."""
    nw_dir = out_dir / "native_words_paired"
    nw_dir.mkdir(parents=True, exist_ok=True)
    manifest = json.loads((suite / "examiner_truth.json").read_text(encoding="utf-8"))

    direct_preds: dict[str, Any] = {}
    contour_preds: dict[str, Any] = {}
    for c in manifest["opening_cases"]:
        cid = c["id"]
        vec_pdf = suite / c["vector_pdf"]
        img_png = suite / c["image_png"]
        dpi = float(c["truth"].get("dpi", 200.0))

        parse_dir = nw_dir / f"{cid}_parse"
        if parse_dir.exists():
            shutil.rmtree(parse_dir)
        parse_dir.mkdir(exist_ok=True)
        subprocess.run(
            [
                str(librarian_bin),
                "parse",
                str(vec_pdf),
                "-o",
                str(parse_dir),
                "--create-output",
                "--pdfium",
                str(pdfium_so),
                "--words",
            ],
            capture_output=True,
            text=True,
            check=True,
        )
        layout_file = next(parse_dir.glob("*.layout.json"))
        layout = json.loads(layout_file.read_text(encoding="utf-8"))
        page = layout["pages"][0]
        im = Image.open(img_png)
        sx = im.width / float(page["width"])
        sy = im.height / float(page["height"])

        words_payload = []
        for idx, w in enumerate(page.get("words", [])):
            b = w["bbox"]
            bw = b["w"] * sx
            bh = b["h"] * sy
            # Detect rotated vertical y-axis title words (taller than wide for multi-char text)
            txt = w["text"].strip()
            rotated = len(txt) >= 3 and bh > bw * 1.4
            words_payload.append({
                "text": txt,
                "bbox": {
                    "x": b["x"] * sx,
                    "y": b["y"] * sy,
                    "w": bw,
                    "h": bh,
                },
                "word_id": idx,
                "rotated": rotated,
                "confidence": float(w.get("confidence", 1.0)),
            })
        words_json = nw_dir / f"{cid}_words.json"
        words_json.write_text(json.dumps(words_payload, indent=2), encoding="utf-8")

        proc = subprocess.run(
            [
                str(bin_path),
                str(img_png),
                "--dpi",
                str(dpi),
                "--reader",
                "both",
                "--words",
                str(words_json),
            ],
            capture_output=True,
            text=True,
            check=True,
        )
        res = json.loads(proc.stdout)
        direct_preds[cid] = res["direct"]
        contour_preds[cid] = res["contour"]

    # Score strictly with frozen scorer on opening_cases only
    sub_truth = {
        "schema": "gutenberg.suite.v1",
        "opening_cases": manifest["opening_cases"],
        "variants": [],
        "impostors": [],
        "photocopy_sweep": [],
    }
    sub_truth_path = nw_dir / "opening_truth.json"
    sub_truth_path.write_text(json.dumps(sub_truth, indent=2), encoding="utf-8")

    results: dict[str, Any] = {}
    for label, preds in [("direct", direct_preds), ("contour", contour_preds)]:
        pfile = nw_dir / f"{label}_preds.json"
        sfile = nw_dir / f"{label}_score.json"
        pfile.write_text(json.dumps(preds, indent=2), encoding="utf-8")
        subprocess.run(
            [
                sys.executable,
                str(Path(__file__).resolve().parent / "score_charts.py"),
                "--truth",
                str(sub_truth_path),
                "--predictions",
                str(pfile),
                "--out",
                str(sfile),
            ],
            check=True,
            capture_output=True,
        )
        results[label] = json.loads(sfile.read_text(encoding="utf-8"))
    return results


def run_studio_panel_control(
    bin_path: Path,
    librarian_bin: Path,
    pdfium_so: Path,
    out_dir: Path,
) -> dict[str, Any]:
    """Generate a vector column chart WITH a filled background panel so
    librarian-core's studio::column_charts triggers, alongside closely spaced
    category labels and printed bar values, comparing Direct vs Studio vs Raster."""
    st_dir = out_dir / "studio_panel_control"
    st_dir.mkdir(parents=True, exist_ok=True)
    vec_pdf = st_dir / "studio_panel_column.pdf"
    png_path = st_dir / "studio_panel_column.png"

    fig, ax = plt.subplots(figsize=(6.8, 4.6), dpi=200)
    fig.patch.set_facecolor("white")
    ax.set_facecolor("#f4f6f9")  # Filled plot panel so Studio column_charts sees a panel box
    cats = ["North\nPlant", "South\nPlant", "East\nPlant", "West\nPlant"]
    vals = [142.0, 96.0, 168.0, 124.0]
    x = np.arange(len(cats))
    ax.bar(x, vals, width=0.52, color="#2d5a88", edgecolor="black", linewidth=0.9, zorder=3)
    for i, v in enumerate(vals):
        ax.text(x[i], v + 4, f"{int(v)}", ha="center", va="bottom", fontsize=10, zorder=4)
    ax.set_ylim(0, 200)
    ax.set_yticks([0, 50, 100, 150, 200])
    ax.set_xticks(x)
    ax.set_xticklabels(cats, fontsize=10)
    ax.set_title("Plant Output (Panel Fill Control)", fontsize=12.5, fontweight="bold")
    ax.spines["top"].set_visible(False)
    ax.spines["right"].set_visible(False)
    fig.tight_layout()
    fig.savefig(vec_pdf, facecolor="white")
    fig.savefig(png_path, dpi=200, facecolor="white")
    plt.close(fig)

    parse_dir = st_dir / "parse_out"
    if parse_dir.exists():
        shutil.rmtree(parse_dir)
    parse_dir.mkdir(exist_ok=True)
    subprocess.run(
        [
            str(librarian_bin), "parse", str(vec_pdf),
            "-o", str(parse_dir), "--create-output", "--pdfium", str(pdfium_so),
        ],
        capture_output=True, text=True, check=True,
    )
    direct_md = next(parse_dir.glob("*.md")).read_text(encoding="utf-8")

    proj_dir = st_dir / "studio.librarian"
    if proj_dir.exists():
        shutil.rmtree(proj_dir)
    subprocess.run(
        [
            str(librarian_bin), "--json", "rip", str(vec_pdf),
            "--output", str(proj_dir), "--ocr", "off", "--pdfium", str(pdfium_so),
        ],
        capture_output=True, text=True, check=True,
    )
    studio_md = (proj_dir / "raw.md").read_text(encoding="utf-8") if (proj_dir / "raw.md").exists() else ""
    insp = subprocess.run(
        [str(librarian_bin), "studio", "inspect", str(proj_dir), "--page", "1"],
        capture_output=True, text=True,
    )
    studio_blocks = json.loads(insp.stdout).get("blocks", []) if insp.returncode == 0 else []

    ev_png = st_dir / "studio_panel_evidence.png"
    raster_res = json.loads(
        subprocess.run(
            [str(bin_path), str(png_path), "--dpi", "200", "--reader", "both", "--evidence", str(ev_png)],
            capture_output=True, text=True, check=True,
        ).stdout
    )
    return {
        "direct_parse_md": direct_md,
        "studio_rip_md": studio_md,
        "studio_block_kinds": [(b.get("kind"), b.get("role"), b.get("text", "")[:80]) for b in studio_blocks],
        "raster_direct_chart": (raster_res["direct"]["charts"] or [None])[0],
        "raster_contour_chart": (raster_res["contour"]["charts"] or [None])[0],
    }


def generate_and_run_blind_trial(bin_path: Path, out_dir: Path) -> dict[str, Any]:
    """Generate 5 completely unseen blind charts across 3 distinct engines/fonts/DPIs
    and run raster_chart_read ONCE without any tuning."""
    bdir = out_dir / "blind_trial"
    bdir.mkdir(parents=True, exist_ok=True)
    cases: list[dict[str, Any]] = []

    # Blind 1: ReportLab VerticalBarChart -> vector PDF -> pdftoppm 200 DPI PNG
    rl_pdf = bdir / "blind_01_reportlab.pdf"
    d = Drawing(540, 340)
    d.add(Rect(0, 0, 540, 340, fillColor=colors.white, strokeColor=None))
    d.add(String(150, 312, "Regional Freight Tonnage (ReportLab)", fontName="Helvetica-Bold", fontSize=14))
    bc = VerticalBarChart()
    bc.x = 75
    bc.y = 55
    bc.height = 225
    bc.width = 420
    bc.data = [
        [74.0, 128.0, 92.0, 156.0],
        [110.0, 62.0, 144.0, 86.0],
    ]
    bc.strokeColor = colors.black
    bc.valueAxis.valueMin = 0
    bc.valueAxis.valueMax = 180
    bc.valueAxis.valueStep = 30
    bc.valueAxis.labels.fontName = "Helvetica"
    bc.valueAxis.labels.fontSize = 10
    bc.categoryAxis.labels.fontName = "Helvetica"
    bc.categoryAxis.labels.fontSize = 10
    bc.categoryAxis.categoryNames = ["2022", "2023", "2024", "2025"]
    bc.bars[0].fillColor = colors.HexColor("#1b4f72")
    bc.bars[1].fillColor = colors.HexColor("#d35400")
    bc.groupSpacing = 18
    bc.barSpacing = 4
    d.add(bc)
    leg = Legend()
    leg.x = 92
    leg.y = 268
    leg.dx = 18
    leg.dy = 10
    leg.fontName = "Helvetica"
    leg.fontSize = 10
    leg.columnMaximum = 2
    leg.colorNamePairs = [
        (colors.HexColor("#1b4f72"), "Rail"),
        (colors.HexColor("#d35400"), "Barge"),
    ]
    d.add(leg)
    renderPDF.drawToFile(d, str(rl_pdf))
    subprocess.run(
        ["pdftoppm", "-png", "-r", "200", "-singlefile", str(rl_pdf), str(bdir / "blind_01_reportlab")],
        check=True,
    )
    cases.append({
        "id": "blind_01_reportlab",
        "engine": "reportlab+pdftoppm",
        "dpi": 200,
        "image_png": str((bdir / "blind_01_reportlab.png").relative_to(bdir)),
        "truth": {
            "kind": "bar",
            "axis_low": 0.0,
            "axis_high": 180.0,
            "categories": ["2022", "2023", "2024", "2025"],
            "series": [
                {"name": "Rail", "values": [74.0, 128.0, 92.0, 156.0]},
                {"name": "Barge", "values": [110.0, 62.0, 144.0, 86.0]},
            ],
        },
    })

    # Blind 2: Liberation Serif, 150 DPI, dollar-formatted ticks, positive & negative bars
    with plt.rc_context({"font.family": "Liberation Serif"}):
        fig, ax = plt.subplots(figsize=(6.8, 4.4), dpi=150)
        cats = ["FY21", "FY22", "FY23", "FY24", "FY25"]
        vals = [34.0, -22.0, 58.0, -41.0, 67.0]
        x = np.arange(len(cats))
        ax.bar(x, vals, width=0.48, color="#2c3e50", edgecolor="black", linewidth=0.9, zorder=3)
        ax.axhline(0, color="black", linewidth=1.2, zorder=4)
        ax.set_ylim(-60, 80)
        ax.set_yticks([-60, -40, -20, 0, 20, 40, 60, 80])
        ax.set_yticklabels(["-$60", "-$40", "-$20", "$0", "$20", "$40", "$60", "$80"], fontsize=10)
        ax.set_xticks(x)
        ax.set_xticklabels(cats, fontsize=10.5)
        ax.set_title("Operating Cash Flow Variance ($M)", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        fig.tight_layout()
        p2 = bdir / "blind_02_serif_150dpi.png"
        fig.savefig(p2, dpi=150, facecolor="white")
        plt.close(fig)
    cases.append({
        "id": "blind_02_serif_150dpi",
        "engine": "matplotlib_liberation_serif_150dpi",
        "dpi": 150,
        "image_png": p2.name,
        "truth": {
            "kind": "bar",
            "axis_low": -60.0,
            "axis_high": 80.0,
            "categories": cats,
            "series": [{"name": "Series 1", "values": vals}],
        },
    })

    # Blind 3: FreeSans 300 DPI horizontal bar chart with multi-word labels
    with plt.rc_context({"font.family": "FreeSans"}):
        fig, ax = plt.subplots(figsize=(6.6, 4.2), dpi=300)
        cats3 = ["Heavy Forge", "Sheet Mill", "Tool Room", "Assembly"]
        vals3 = [215.0, 148.0, 82.0, 264.0]
        y = np.arange(len(cats3))
        ax.barh(y, vals3, height=0.52, color="#3b6e5c", edgecolor="black", linewidth=0.9, zorder=3)
        ax.set_xlim(0, 300)
        ax.set_xticks([0, 60, 120, 180, 240, 300])
        ax.set_yticks(y)
        ax.set_yticklabels(cats3, fontsize=10.5)
        ax.set_title("Shift Hours by Shop (300 DPI)", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        fig.tight_layout()
        p3 = bdir / "blind_03_freesans_300dpi_horiz.png"
        fig.savefig(p3, dpi=300, facecolor="white")
        plt.close(fig)
    cases.append({
        "id": "blind_03_freesans_300dpi_horiz",
        "engine": "matplotlib_freesans_300dpi",
        "dpi": 300,
        "image_png": p3.name,
        "truth": {
            "kind": "horizontal_bar",
            "axis_low": 0.0,
            "axis_high": 300.0,
            "categories": cats3,
            "series": [{"name": "Series 1", "values": vals3}],
        },
    })

    # Blind 4: 3-series grouped color chart (North, Central, South)
    with plt.rc_context({"font.family": "Liberation Sans"}):
        fig, ax = plt.subplots(figsize=(7.6, 4.8), dpi=200)
        cats4 = ["Mar", "Apr", "May", "Jun"]
        s_n = [42.0, 68.0, 54.0, 81.0]
        s_c = [75.0, 48.0, 88.0, 61.0]
        s_s = [29.0, 83.0, 41.0, 72.0]
        x = np.arange(len(cats4))
        w = 0.24
        ax.bar(x - w, s_n, width=w * 0.88, color="#1f77b4", edgecolor="black", linewidth=0.8, label="North", zorder=3)
        ax.bar(x,     s_c, width=w * 0.88, color="#e67e22", edgecolor="black", linewidth=0.8, label="Central", zorder=3)
        ax.bar(x + w, s_s, width=w * 0.88, color="#27ae60", edgecolor="black", linewidth=0.8, label="South", zorder=3)
        ax.set_ylim(0, 115)
        ax.set_yticks([0, 25, 50, 75, 100])
        ax.set_xticks(x)
        ax.set_xticklabels(cats4, fontsize=11)
        ax.set_title("Three-Region Monthly Orders", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        ax.legend(loc="upper left", ncol=3, frameon=True, handlelength=2.2, handleheight=1.2)
        fig.tight_layout()
        p4 = bdir / "blind_04_three_series_color.png"
        fig.savefig(p4, dpi=200, facecolor="white")
        plt.close(fig)
    cases.append({
        "id": "blind_04_three_series_color",
        "engine": "matplotlib_liberation_sans_3series",
        "dpi": 200,
        "image_png": p4.name,
        "truth": {
            "kind": "bar",
            "axis_low": 0.0,
            "axis_high": 115.0,
            "categories": cats4,
            "series": [
                {"name": "North", "values": s_n},
                {"name": "Central", "values": s_c},
                {"name": "South", "values": s_s},
            ],
        },
    })

    # Blind 5: 5-year bar chart with printed numbers, wrapped in image-only PDF and rasterized via pdftoppm
    with plt.rc_context({"font.family": "FreeSerif"}):
        fig, ax = plt.subplots(figsize=(7.0, 4.6), dpi=200)
        cats5 = ["2021", "2022", "2023", "2024", "2025"]
        vals5 = [312.0, 384.0, 295.0, 428.0, 462.0]
        x = np.arange(len(cats5))
        ax.bar(x, vals5, width=0.50, color="#4a5568", edgecolor="black", linewidth=0.9, zorder=3)
        for i, v in enumerate(vals5):
            ax.text(x[i], v + 10, f"{int(v)}", ha="center", va="bottom", fontsize=10)
        ax.set_ylim(0, 520)
        ax.set_yticks([0, 100, 200, 300, 400, 500])
        ax.set_xticks(x)
        ax.set_xticklabels(cats5, fontsize=11)
        ax.set_title("Annual Permits Issued (2021-2025)", fontsize=12.5, fontweight="bold")
        ax.spines["top"].set_visible(False)
        ax.spines["right"].set_visible(False)
        fig.tight_layout()
        tmp_png = bdir / "blind_05_raw.png"
        fig.savefig(tmp_png, dpi=200, facecolor="white")
        plt.close(fig)
        # Wrap as image-only PDF, then rasterize via pdftoppm
        im5 = Image.open(tmp_png).convert("RGB")
        pdf5 = bdir / "blind_05_census_scan.pdf"
        c5 = rl_canvas.Canvas(str(pdf5), pagesize=(im5.width * 72.0 / 200.0, im5.height * 72.0 / 200.0))
        buf = io.BytesIO()
        im5.save(buf, format="PNG")
        buf.seek(0)
        c5.drawImage(ImageReader(buf), 0, 0, width=im5.width * 72.0 / 200.0, height=im5.height * 72.0 / 200.0)
        c5.showPage()
        c5.save()
        subprocess.run(
            ["pdftoppm", "-png", "-r", "200", "-singlefile", str(pdf5), str(bdir / "blind_05_census_scan")],
            check=True,
        )
    cases.append({
        "id": "blind_05_census_scan",
        "engine": "bitstream_charter_image_pdf_pdftoppm",
        "dpi": 200,
        "image_png": "blind_05_census_scan.png",
        "truth": {
            "kind": "bar",
            "axis_low": 0.0,
            "axis_high": 520.0,
            "categories": cats5,
            "series": [{"name": "Series 1", "values": vals5}],
        },
    })

    # Run blind evaluation ONCE
    truth_manifest = {
        "schema": "gutenberg.suite.v1",
        "opening_cases": [],
        "variants": cases,
        "impostors": [],
        "photocopy_sweep": [],
    }
    truth_path = bdir / "blind_truth.json"
    truth_path.write_text(json.dumps(truth_manifest, indent=2), encoding="utf-8")

    direct_preds: dict[str, Any] = {}
    contour_preds: dict[str, Any] = {}
    for c in cases:
        cid = c["id"]
        ev_png = bdir / f"{cid}_evidence.png"
        res = json.loads(
            subprocess.run(
                [
                    str(bin_path),
                    str(bdir / c["image_png"]),
                    "--dpi",
                    str(c["dpi"]),
                    "--reader",
                    "both",
                    "--evidence",
                    str(ev_png),
                ],
                capture_output=True,
                text=True,
                check=True,
            ).stdout
        )
        direct_preds[cid] = res["direct"]
        contour_preds[cid] = res["contour"]

    out_scores: dict[str, Any] = {}
    for label, preds in [("direct", direct_preds), ("contour", contour_preds)]:
        pf = bdir / f"{label}_preds.json"
        sf = bdir / f"{label}_score.json"
        pf.write_text(json.dumps(preds, indent=2), encoding="utf-8")
        subprocess.run(
            [
                sys.executable,
                str(Path(__file__).resolve().parent / "score_charts.py"),
                "--truth",
                str(truth_path),
                "--predictions",
                str(pf),
                "--out",
                str(sf),
            ],
            check=True,
            capture_output=True,
        )
        out_scores[label] = json.loads(sf.read_text(encoding="utf-8"))
    return out_scores


def run_cost_and_overhead(suite: Path, bin_path: Path, out_dir: Path) -> dict[str, Any]:
    """Measure peak RSS and wall-clock time on single chart, full-page chart,
    impostors, and a plain prose full-letter page."""
    cdir = out_dir / "cost_overhead"
    cdir.mkdir(parents=True, exist_ok=True)

    # Create a plain prose letter page (1700x2200, 200 DPI, zero charts)
    prose_png = cdir / "plain_prose_page.png"
    pw, ph = 1700, 2200
    page = Image.new("RGB", (pw, ph), "white")
    draw = ImageDraw.Draw(page)
    try:
        fh = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", 34)
        fp = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", 24)
    except OSError:
        fh = ImageFont.load_default()
        fp = fh
    draw.text((140, 120), "Quarterly Operations Memorandum", fill="black", font=fh)
    y = 200
    for para in range(6):
        for line in range(5):
            draw.text(
                (140, y),
                f"Section {para + 1}.{line + 1}: Routine operating notes, floor inspection totals, and compliance logs.",
                fill="black",
                font=fp,
            )
            y += 38
        y += 45
    page.save(prose_png)

    probes = [
        ("single_chart_crop", [str(bin_path), str(suite / "inputs/case_01.png"), "--dpi", "200", "--reader", "both"]),
        ("whole_page_with_chart", [str(bin_path), str(suite / "inputs/case_01_fullpage.png"), "--dpi", "200", "--whole-page", "--reader", "both"]),
        ("whole_page_plain_prose", [str(bin_path), str(prose_png), "--dpi", "200", "--whole-page", "--reader", "both"]),
        ("impostor_plain_table", [str(bin_path), str(suite / "impostors/impostor_plain_table.png"), "--dpi", "200", "--reader", "both"]),
        ("impostor_signature_ledger", [str(bin_path), str(suite / "impostors/impostor_signature_ledger.png"), "--dpi", "200", "--reader", "both"]),
    ]
    report: dict[str, Any] = {}
    for name, cmd in probes:
        data, wall_ms, rss_kb = measure_rss_and_wall(cmd)
        if data.get("mode") == "whole_page":
            items = data.get("results") or []
            n_charts = sum(len(r.get("direct", {}).get("charts", [])) for r in items)
            status = f"located_crops={data.get('located_crops', len(items))}, charts={n_charts}"
        else:
            status = f"direct={data['direct']['status']}, contour={data['contour']['status']}"
        report[name] = {
            "wall_ms": wall_ms,
            "max_rss_kb": rss_kb,
            "max_rss_mb": round(rss_kb / 1024.0, 2) if rss_kb > 0 else None,
            "status": status,
        }
    return report


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--suite", required=True, type=Path)
    ap.add_argument("--bin", required=True, type=Path)
    ap.add_argument("--librarian", required=True, type=Path)
    ap.add_argument("--pdfium", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path)
    args = ap.parse_args()

    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)

    summary = {
        "native_words_paired": run_native_words_paired(args.suite, args.bin, args.librarian, args.pdfium, out),
        "studio_panel_control": run_studio_panel_control(args.bin, args.librarian, args.pdfium, out),
        "blind_trial": generate_and_run_blind_trial(args.bin, out),
        "cost_and_overhead": run_cost_and_overhead(args.suite, args.bin, out),
    }
    (out / "additional_trials_summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")

    print("=== 1. NATIVE WORDS PAIRED (OPENING CASES) ===")
    for k in ("direct", "contour"):
        print(k, json.dumps(summary["native_words_paired"][k]["summary"]["opening_cases"], indent=2))
    print("\n=== 2. STUDIO PANEL CONTROL ===")
    st = summary["studio_panel_control"]
    print("Direct parse MD:", repr(st["direct_parse_md"]))
    print("Studio rip MD:", repr(st["studio_rip_md"]))
    print("Studio blocks:", st["studio_block_kinds"])
    print("\n=== 3. BLIND TRIAL (5 UNSEEN CHARTS) ===")
    for k in ("direct", "contour"):
        print(k, json.dumps(summary["blind_trial"][k]["summary"]["variants"], indent=2))
        for cid, det in summary["blind_trial"][k]["details"].items():
            print(f"  {k:7s} {cid:32s} det={det['detected']} acc={det['correct_associated']}/{det['accepted_points']}({det['total_points']}) ws={det['wrong_series_confident']} abs={det['abstained_series']}")
    print("\n=== 4. COST & OVERHEAD (PEAK RSS + WALL TIME) ===")
    print(json.dumps(summary["cost_and_overhead"], indent=2))


if __name__ == "__main__":
    main()
