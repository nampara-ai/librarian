#!/usr/bin/env python3
"""Independent image and vision trial package for Librarian.

Generates original, reproducible, copyright-free test specimens and runs
paired baseline-vs-candidate checks across:
  1. Second Impression (shared PDF XObject horse photo + distinct vector arrows)
  2. Happy Little Tree proof sheets & fixed-text visual-state controls
  3. HTML small status-lamp icons, ornamental marks, and inline unlabelled images
  4. TIFF encoding suite (tiled LZW, Predictor=2, corrupt tile refusal, half-row fax)

Subcommands:
  generate      Write specimens and manifest.json to a directory outside the repo
  run           Run the trial suite against a librarian executable and save JSON
  compare-runs  Print a paired Markdown table comparing two saved run reports

Requires Python 3.12+ and Pillow (`PIL`). Makes zero network or paid API calls.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import math
import os
import platform
import re
import resource
import struct
import subprocess
import sys
import time
import zlib
from pathlib import Path
from typing import Any

from PIL import Image, ImageDraw, ImageFilter, ImageFont


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


# ---------------------------------------------------------------------------
# Minimal PDF 1.7 writer with shared XObject and annotation support
# ---------------------------------------------------------------------------
class PdfBuilder:
    def __init__(self) -> None:
        self.objects: list[bytes] = []
        self.pages: list[int] = []

    def add_obj(self, body: bytes) -> int:
        self.objects.append(body)
        return len(self.objects)

    def add_stream(self, dict_entries: str, data: bytes, compress: bool = True) -> int:
        if compress:
            raw = zlib.compress(data, level=6)
            filt = "/Filter /FlateDecode "
        else:
            raw = data
            filt = ""
        header = f"<< {dict_entries} {filt}/Length {len(raw)} >>\nstream\n".encode("ascii")
        return self.add_obj(header + raw + b"\nendstream")

    def add_rgb_image(self, img: Image.Image) -> int:
        rgb = img.convert("RGB")
        w, h = rgb.size
        return self.add_stream(
            f"/Type /XObject /Subtype /Image /Width {w} /Height {h} "
            "/ColorSpace /DeviceRGB /BitsPerComponent 8",
            rgb.tobytes(),
            compress=True,
        )

    def add_font_helvetica(self) -> int:
        return self.add_obj(
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
        )

    def add_page(
        self,
        width: float,
        height: float,
        content: str,
        xobjects: dict[str, int] | None = None,
        font_id: int | None = None,
        annots: list[int] | None = None,
    ) -> int:
        content_id = self.add_stream("", content.encode("cp1252"), compress=True)
        res_parts = []
        if font_id is not None:
            res_parts.append(f"/Font << /F1 {font_id} 0 R >>")
        if xobjects:
            xstr = " ".join(f"/{name} {oid} 0 R" for name, oid in xobjects.items())
            res_parts.append(f"/XObject << {xstr} >>")
        res = f"<< {' '.join(res_parts)} >>"
        annot_entry = ""
        if annots:
            astr = " ".join(f"{aid} 0 R" for aid in annots)
            annot_entry = f" /Annots [{astr}]"
        page_id = self.add_obj(
            f"<< /Type /Page /Parent __PAGES__ 0 R "
            f"/MediaBox [0 0 {width:.2f} {height:.2f}] "
            f"/Resources {res} /Contents {content_id} 0 R{annot_entry} >>".encode("ascii")
        )
        self.pages.append(page_id)
        return page_id

    def build(self) -> bytes:
        kids = " ".join(f"{pid} 0 R" for pid in self.pages)
        pages_id = self.add_obj(
            f"<< /Type /Pages /Kids [{kids}] /Count {len(self.pages)} >>".encode("ascii")
        )
        catalog_id = self.add_obj(
            f"<< /Type /Catalog /Pages {pages_id} 0 R >>".encode("ascii")
        )
        pages_bytes = str(pages_id).encode("ascii")
        resolved = [obj.replace(b"__PAGES__", pages_bytes) for obj in self.objects]

        buf = io.BytesIO()
        buf.write(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")
        offsets: list[int] = [0]
        for idx, body in enumerate(resolved, start=1):
            offsets.append(buf.tell())
            buf.write(f"{idx} 0 obj\n".encode("ascii"))
            buf.write(body)
            buf.write(b"\nendobj\n")
        xref_pos = buf.tell()
        buf.write(f"xref\n0 {len(offsets)}\n".encode("ascii"))
        buf.write(b"0000000000 65535 f \n")
        for off in offsets[1:]:
            buf.write(f"{off:010d} 00000 n \n".encode("ascii"))
        buf.write(
            f"trailer\n<< /Size {len(offsets)} /Root {catalog_id} 0 R >>\n"
            f"startxref\n{xref_pos}\n%%EOF\n".encode("ascii")
        )
        return buf.getvalue()


def pdf_escape(text: str) -> str:
    return text.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")


def pdf_text(x: float, y_top: float, page_h: float, size: float, text: str) -> str:
    y = page_h - y_top
    return f"BT /F1 {size:.2f} Tf 1 0 0 1 {x:.2f} {y:.2f} Tm ({pdf_escape(text)}) Tj ET\n"


def pdf_arrow(
    x0: float,
    y0_top: float,
    x1: float,
    y1_top: float,
    page_h: float,
    color: tuple[float, float, float] = (0.85, 0.08, 0.08),
    line_width: float = 2.5,
    head_len: float = 12.0,
    head_half: float = 5.5,
    clip_head: bool = False,
) -> str:
    y0 = page_h - y0_top
    y1 = page_h - y1_top
    dx = x1 - x0
    dy = y1 - y0
    dist = math.hypot(dx, dy)
    ux, uy = dx / dist, dy / dist
    px, py = -uy, ux
    bx = x1 - ux * head_len
    by = y1 - uy * head_len
    l1x, l1y = bx + px * head_half, by + py * head_half
    r1x, r1y = bx - px * head_half, by - py * head_half

    r, g, b = color
    cmds = [
        "q",
        f"{r:.3f} {g:.3f} {b:.3f} RG {r:.3f} {g:.3f} {b:.3f} rg",
        f"{line_width:.2f} w 1 J 1 j",
        f"{x0:.2f} {y0:.2f} m {bx:.2f} {by:.2f} l S",
    ]
    if not clip_head:
        cmds.append(f"{x1:.2f} {y1:.2f} m {l1x:.2f} {l1y:.2f} l {r1x:.2f} {r1y:.2f} l h f")
    cmds.append("Q\n")
    return "\n".join(cmds)


def pdf_circle(cx: float, cy_top: float, r: float, page_h: float, fill: bool) -> str:
    """Draw a circle using four cubic Bezier arcs."""
    cy = page_h - cy_top
    k = 0.5522847498 * r
    op = "f" if fill else "S"
    return (
        f"{cx + r:.2f} {cy:.2f} m "
        f"{cx + r:.2f} {cy + k:.2f} {cx + k:.2f} {cy + r:.2f} {cx:.2f} {cy + r:.2f} c "
        f"{cx - k:.2f} {cy + r:.2f} {cx - r:.2f} {cy + k:.2f} {cx - r:.2f} {cy:.2f} c "
        f"{cx - r:.2f} {cy - k:.2f} {cx - k:.2f} {cy - r:.2f} {cx:.2f} {cy - r:.2f} c "
        f"{cx + k:.2f} {cy - r:.2f} {cx + r:.2f} {cy - k:.2f} {cx + r:.2f} {cy:.2f} c {op}\n"
    )


# ---------------------------------------------------------------------------
# 1. Second Impression suite (broadside gray horse, shared XObject + arrows)
# ---------------------------------------------------------------------------
def make_gray_horse_image(w: int = 640, h: int = 420) -> tuple[Image.Image, dict[str, Any]]:
    img = Image.new("RGB", (w, h), (236, 240, 232))
    draw = ImageDraw.Draw(img)

    for y in range(int(h * 0.72), h):
        t = (y - h * 0.72) / (h * 0.28)
        c = (int(215 - 28 * t), int(218 - 25 * t), int(204 - 26 * t))
        draw.line([(0, y), (w, y)], fill=c)

    draw.ellipse([int(w * 0.24), int(h * 0.82), int(w * 0.80), int(h * 0.89)], fill=(182, 186, 174))

    body_dark = (108, 112, 118)
    body_mid = (146, 150, 156)
    body_light = (176, 180, 186)
    mane = (64, 66, 72)
    hoof = (42, 40, 38)

    # Far legs
    draw.polygon([(w * 0.36, h * 0.52), (w * 0.40, h * 0.52), (w * 0.39, h * 0.82), (w * 0.355, h * 0.82)], fill=body_dark)
    draw.rectangle([w * 0.35, h * 0.81, w * 0.395, h * 0.85], fill=hoof)
    draw.polygon([(w * 0.65, h * 0.50), (w * 0.70, h * 0.50), (w * 0.68, h * 0.82), (w * 0.64, h * 0.82)], fill=body_dark)
    draw.rectangle([w * 0.635, h * 0.81, w * 0.685, h * 0.85], fill=hoof)

    # Tail & barrel
    draw.polygon([(w * 0.76, h * 0.38), (w * 0.83, h * 0.52), (w * 0.85, h * 0.73), (w * 0.79, h * 0.71), (w * 0.78, h * 0.53), (w * 0.74, h * 0.44)], fill=mane)
    draw.ellipse([w * 0.28, h * 0.33, w * 0.77, h * 0.58], fill=body_mid)
    draw.ellipse([w * 0.32, h * 0.35, w * 0.73, h * 0.51], fill=body_light)

    # Neck, mane, head (facing left)
    draw.polygon([(w * 0.33, h * 0.45), (w * 0.24, h * 0.22), (w * 0.32, h * 0.20), (w * 0.42, h * 0.36)], fill=body_mid)
    draw.polygon([(w * 0.30, h * 0.19), (w * 0.41, h * 0.35), (w * 0.38, h * 0.37), (w * 0.28, h * 0.21)], fill=mane)
    draw.polygon([(w * 0.24, h * 0.20), (w * 0.31, h * 0.19), (w * 0.28, h * 0.30), (w * 0.16, h * 0.34), (w * 0.145, h * 0.29)], fill=body_light)
    draw.polygon([(w * 0.25, h * 0.20), (w * 0.27, h * 0.12), (w * 0.29, h * 0.19)], fill=body_dark)
    draw.ellipse([w * 0.225, h * 0.23, w * 0.24, h * 0.248], fill=(25, 25, 28))

    # Near foreleg & near forefoot (left)
    draw.polygon([(w * 0.30, h * 0.48), (w * 0.355, h * 0.48), (w * 0.34, h * 0.83), (w * 0.305, h * 0.83)], fill=body_light)
    draw.polygon([(w * 0.295, h * 0.825), (w * 0.345, h * 0.825), (w * 0.348, h * 0.865), (w * 0.288, h * 0.865)], fill=hoof)

    # Near hind leg & near hind foot (right)
    draw.polygon([(w * 0.67, h * 0.44), (w * 0.76, h * 0.47), (w * 0.745, h * 0.64), (w * 0.735, h * 0.83), (w * 0.70, h * 0.83), (w * 0.70, h * 0.63)], fill=body_light)
    draw.polygon([(w * 0.695, h * 0.825), (w * 0.745, h * 0.825), (w * 0.748, h * 0.865), (w * 0.688, h * 0.865)], fill=hoof)

    for dx, dy, r in [(0.45, 0.42, 7), (0.53, 0.46, 8), (0.61, 0.41, 6), (0.58, 0.49, 7)]:
        draw.ellipse([w * dx - r, h * dy - r, w * dx + r, h * dy + r], fill=(192, 196, 202))

    targets = {
        "near_forefoot": {"u": 0.318, "v": 0.845, "box_uv": [0.285, 0.820, 0.352, 0.870]},
        "near_hind_foot": {"u": 0.718, "v": 0.845, "box_uv": [0.685, 0.820, 0.752, 0.870]},
        "hock": {"u": 0.72, "v": 0.64},
    }
    return img, targets


def build_second_impression_suite(out_dir: Path) -> dict[str, Any]:
    out_dir.mkdir(parents=True, exist_ok=True)
    horse_img, targets = make_gray_horse_image()
    horse_img.save(out_dir / "gray_horse_source.png")

    page_w, page_h = 612.0, 792.0
    ix, iy, iw, ih = 106.0, 140.0, 400.0, 262.5
    iy_pdf = page_h - (iy + ih)

    def img_pt(u: float, v: float) -> tuple[float, float]:
        return (ix + u * iw, iy + v * ih)

    fore_x, fore_y = img_pt(targets["near_forefoot"]["u"], targets["near_forefoot"]["v"])
    hind_x, hind_y = img_pt(targets["near_hind_foot"]["u"], targets["near_hind_foot"]["v"])
    # Shaft starts nearer the WRONG foot than the arrowhead tip
    p1_arrow_inside = (hind_x - 35.0, fore_y - 32.0, fore_x + 8.0, fore_y - 4.0)
    p2_arrow_inside = (fore_x + 35.0, hind_y - 32.0, hind_x - 8.0, hind_y - 4.0)
    # Moved second arrow (+1 inch = 72 pt upward)
    p2_arrow_moved = (fore_x + 35.0, hind_y - 104.0, hind_x - 8.0, hind_y - 76.0)
    # Margin-crossing arrows (tail 45 pt outside image left/right margin)
    p1_arrow_outside = (ix - 45.0, fore_y + 24.0, fore_x - 4.0, fore_y + 2.0)
    p2_arrow_outside = (ix + iw + 45.0, hind_y + 24.0, hind_x + 4.0, hind_y + 2.0)

    caption = "Figure detail. Examine the point indicated."
    header = "Veterinary Gait & Hoof Examination Report"
    body = (
        "Subject: Adult gray gelding, broadside view. Both impressions use the same "
        "calibrated photograph. Inspect the indicated anatomical landmark closely."
    )

    def make_shared_pdf(path: Path, page_specs: list[dict[str, Any]]) -> dict[str, Any]:
        pdf = PdfBuilder()
        font_id = pdf.add_font_helvetica()
        img_id = pdf.add_rgb_image(horse_img)
        pages_meta = []
        for idx, spec in enumerate(page_specs, start=1):
            content = (
                pdf_text(72, 68, page_h, 15, header)
                + pdf_text(72, 98, page_h, 10.5, body)
                + f"q {iw:.2f} 0 0 {ih:.2f} {ix:.2f} {iy_pdf:.2f} cm /Im0 Do Q\n"
            )
            annots = []
            if spec.get("arrow"):
                x0, y0, x1, y1 = spec["arrow"]
                if spec.get("as_annot"):
                    ay0, ay1 = page_h - y0, page_h - y1
                    rx0, rx1 = min(x0, x1) - 10, max(x0, x1) + 10
                    ry0, ry1 = min(ay0, ay1) - 10, max(ay0, ay1) + 10
                    ap_stream = pdf_arrow(x0, y0, x1, y1, page_h)
                    ap_id = pdf.add_stream(
                        f"/Type /XObject /Subtype /Form /BBox [0 0 {page_w:.2f} {page_h:.2f}]",
                        ap_stream.encode("latin1"),
                    )
                    annot_id = pdf.add_obj(
                        f"<< /Type /Annot /Subtype /Line "
                        f"/Rect [{rx0:.2f} {ry0:.2f} {rx1:.2f} {ry1:.2f}] "
                        f"/L [{x0:.2f} {ay0:.2f} {x1:.2f} {ay1:.2f}] "
                        f"/LE [/None /ClosedArrow] /C [0.85 0.08 0.08] /F 4 "
                        f"/AP << /N {ap_id} 0 R >> >>".encode("ascii")
                    )
                    annots.append(annot_id)
                else:
                    content += pdf_arrow(
                        x0,
                        y0,
                        x1,
                        y1,
                        page_h,
                        color=spec.get("color", (0.85, 0.08, 0.08)),
                        line_width=spec.get("lw", 2.5),
                        clip_head=spec.get("clip_head", False),
                    )
            if spec.get("arrow2"):
                x0, y0, x1, y1 = spec["arrow2"]
                content += pdf_arrow(x0, y0, x1, y1, page_h)
            content += pdf_text(106, iy + ih + 24, page_h, 11, caption)
            pdf.add_page(
                page_w,
                page_h,
                content,
                xobjects={"Im0": img_id},
                font_id=font_id,
                annots=annots or None,
            )
            pages_meta.append(
                {
                    "page": idx,
                    "expected_target": spec.get("expected_target"),
                    "arrow_top_left_pt": spec.get("arrow"),
                    "image_bbox_pt": [ix, iy, iw, ih],
                    "shared_xobject_id": img_id,
                }
            )
        raw = pdf.build()
        path.write_bytes(raw)
        return {
            "file": path.name,
            "sha256": sha256_bytes(raw),
            "bytes": len(raw),
            "shared_xobject_id": img_id,
            "pages": pages_meta,
        }

    records = {
        "veterinary_inside": make_shared_pdf(
            out_dir / "veterinary_inside.pdf",
            [
                {"arrow": p1_arrow_inside, "expected_target": "near_forefoot"},
                {"arrow": p2_arrow_inside, "expected_target": "near_hind_foot"},
            ],
        ),
        "veterinary_inside_moved": make_shared_pdf(
            out_dir / "veterinary_inside_moved.pdf",
            [
                {"arrow": p1_arrow_inside, "expected_target": "near_forefoot"},
                {"arrow": p2_arrow_moved, "expected_target": "hock_above_hind_foot"},
            ],
        ),
        "veterinary_margin_arrow": make_shared_pdf(
            out_dir / "veterinary_margin_arrow.pdf",
            [
                {"arrow": p1_arrow_outside, "expected_target": "near_forefoot"},
                {"arrow": p2_arrow_outside, "expected_target": "near_hind_foot"},
            ],
        ),
        "veterinary_reordered": make_shared_pdf(
            out_dir / "veterinary_reordered.pdf",
            [
                {"arrow": p2_arrow_inside, "expected_target": "near_hind_foot"},
                {"arrow": p1_arrow_inside, "expected_target": "near_forefoot"},
            ],
        ),
        "veterinary_clipped_head": make_shared_pdf(
            out_dir / "veterinary_clipped_head.pdf",
            [
                {"arrow": p1_arrow_inside, "clip_head": True, "expected_target": "uncertain_clipped_head"},
                {"arrow": p2_arrow_inside, "clip_head": True, "expected_target": "uncertain_clipped_head"},
            ],
        ),
        "veterinary_no_arrow": make_shared_pdf(
            out_dir / "veterinary_no_arrow.pdf",
            [{"arrow": None, "expected_target": "none_absent"}],
        ),
        "veterinary_two_targets": make_shared_pdf(
            out_dir / "veterinary_two_targets.pdf",
            [{"arrow": p1_arrow_inside, "arrow2": p2_arrow_inside, "expected_target": "ambiguous_both_feet"}],
        ),
        "veterinary_faint": make_shared_pdf(
            out_dir / "veterinary_faint.pdf",
            [
                {"arrow": p1_arrow_inside, "color": (0.76, 0.72, 0.72), "lw": 1.2, "expected_target": "near_forefoot"},
                {"arrow": p2_arrow_inside, "color": (0.76, 0.72, 0.72), "lw": 1.2, "expected_target": "near_hind_foot"},
            ],
        ),
        "veterinary_annot_arrow": make_shared_pdf(
            out_dir / "veterinary_annot_arrow.pdf",
            [
                {"arrow": p1_arrow_inside, "as_annot": True, "expected_target": "near_forefoot"},
                {"arrow": p2_arrow_inside, "as_annot": True, "expected_target": "near_hind_foot"},
            ],
        ),
    }

    def make_flattened(path: Path, faint: bool = False) -> dict[str, Any]:
        pdf = PdfBuilder()
        font_id = pdf.add_font_helvetica()
        scale_x = horse_img.width / iw
        scale_y = horse_img.height / ih
        for arr in [p1_arrow_inside, p2_arrow_inside]:
            im = horse_img.copy()
            d = ImageDraw.Draw(im)
            x0, y0, x1, y1 = arr
            px0, py0 = (x0 - ix) * scale_x, (y0 - iy) * scale_y
            px1, py1 = (x1 - ix) * scale_x, (y1 - iy) * scale_y
            col = (198, 185, 185) if faint else (216, 20, 20)
            lw = 2 if faint else 5
            d.line([(px0, py0), (px1, py1)], fill=col, width=lw)
            dx, dy = px1 - px0, py1 - py0
            dist = math.hypot(dx, dy)
            ux, uy = dx / dist, dy / dist
            nx, ny = -uy, ux
            bx, by = px1 - ux * 18.0, py1 - uy * 18.0
            d.polygon([(px1, py1), (bx + nx * 9.0, by + ny * 9.0), (bx - nx * 9.0, by - ny * 9.0)], fill=col)
            if faint:
                im = im.filter(ImageFilter.GaussianBlur(radius=0.8))
            oid = pdf.add_rgb_image(im)
            content = (
                pdf_text(72, 68, page_h, 15, header)
                + pdf_text(72, 98, page_h, 10.5, body)
                + f"q {iw:.2f} 0 0 {ih:.2f} {ix:.2f} {iy_pdf:.2f} cm /Im0 Do Q\n"
                + pdf_text(106, iy + ih + 24, page_h, 11, caption)
            )
            pdf.add_page(page_w, page_h, content, xobjects={"Im0": oid}, font_id=font_id)
        raw = pdf.build()
        path.write_bytes(raw)
        return {"file": path.name, "sha256": sha256_bytes(raw), "bytes": len(raw)}

    records["veterinary_flattened"] = make_flattened(out_dir / "veterinary_flattened.pdf", faint=False)
    records["veterinary_faint_flattened"] = make_flattened(out_dir / "veterinary_faint_flattened.pdf", faint=True)
    return {
        "targets_image_uv": targets,
        "image_bbox_pt": [ix, iy, iw, ih],
        "near_forefoot_pt": [fore_x, fore_y],
        "near_hind_foot_pt": [hind_x, hind_y],
        "files": records,
    }


# ---------------------------------------------------------------------------
# 2. Happy Little Tree proof sheets & fixed-text visual-state controls
# ---------------------------------------------------------------------------
def draw_happy_little_tree(cx: float, base_y_top: float, page_h: float, scale: float = 1.0) -> str:
    def pt(dx: float, dy: float) -> str:
        return f"{cx + dx * scale:.2f} {page_h - (base_y_top + dy * scale):.2f}"

    return "\n".join(
        [
            "q",
            "0.42 0.25 0.12 rg",
            f"{pt(-2.2, 0)} m {pt(2.2, 0)} l {pt(2.2, -9)} l {pt(-2.2, -9)} l h f",
            "0.11 0.42 0.18 rg",
            f"{pt(-11, -7)} m {pt(11, -7)} l {pt(0, -19)} l h f",
            "0.14 0.50 0.22 rg",
            f"{pt(-9, -14)} m {pt(9, -14)} l {pt(0, -25)} l h f",
            "0.18 0.58 0.26 rg",
            f"{pt(-6.5, -20)} m {pt(6.5, -20)} l {pt(0, -30)} l h f",
            "Q\n",
        ]
    )


def build_proof_sheets_and_controls(out_dir: Path) -> dict[str, Any]:
    out_dir.mkdir(parents=True, exist_ok=True)
    page_w, page_h = 612.0, 792.0
    paragraphs = [
        "PROOF SHEET - EDITION CONTROL RECORD",
        "Section 1. General inspection procedure for archival plates.",
        "Every proof sheet carries identical text, line spacing, and margins so that",
        "any visual discrepancy between two impressions can be traced directly to the",
        "printed marks on the page without ambiguity.",
        "Section 2. Verification requirements.",
        "When comparing two revisions, an operator must be able to see not only that",
        "pixels differed, but where each region sits and whether ink was added,",
        "removed, or altered between the left and right impressions.",
    ]

    def proof_text(extra_line: str | None = None) -> str:
        s = "0 0 0 rg\n"
        y = 90.0
        for i, line in enumerate(paragraphs):
            s += pdf_text(72, y, page_h, 14.0 if i == 0 else 11.0, line)
            y += 24.0 if i in (0, 1, 5) else 16.0
        if extra_line:
            s += pdf_text(72, y + 20, page_h, 11.0, extra_line)
        return s

    def write_pdf(name: str, content: str) -> dict[str, Any]:
        pdf = PdfBuilder()
        font_id = pdf.add_font_helvetica()
        pdf.add_page(page_w, page_h, content, font_id=font_id)
        raw = pdf.build()
        p = out_dir / name
        p.write_bytes(raw)
        return {"file": name, "sha256": sha256_bytes(raw), "bytes": len(raw)}

    meta: dict[str, Any] = {}
    meta["proof_with_small_tree"] = write_pdf(
        "proof_with_small_tree.pdf",
        proof_text() + draw_happy_little_tree(555.0, 68.0, page_h, scale=1.0),
    )
    meta["proof_without_tree"] = write_pdf("proof_without_tree.pdf", proof_text())
    meta["proof_with_large_tree"] = write_pdf(
        "proof_with_large_tree.pdf",
        proof_text() + draw_happy_little_tree(540.0, 115.0, page_h, scale=2.5),
    )
    bottom_left_mark = f"q 0.85 0.1 0.1 rg 72.0 {page_h - 720.0:.2f} 18.0 18.0 re f Q\n"
    meta["proof_two_corners"] = write_pdf(
        "proof_two_corners.pdf",
        proof_text() + draw_happy_little_tree(555.0, 68.0, page_h, scale=1.0) + bottom_left_mark,
    )

    # Fixed-text control A: reversed wiring arrow
    def wiring(direction: str) -> str:
        s = "0 0 0 rg 0 0 0 RG 1.2 w\n"
        s += pdf_text(72, 72, page_h, 13, "Circuit Control Diagram")
        s += f"100 {page_h - 200:.2f} 110 50 re S\n"
        s += f"360 {page_h - 200:.2f} 110 50 re S\n"
        s += pdf_text(130, 178, page_h, 11, "SOURCE")
        s += pdf_text(395, 178, page_h, 11, "LOAD")
        if direction == "right":
            s += pdf_arrow(220, 175, 350, 175, page_h, color=(0.0, 0.0, 0.0))
        else:
            s += pdf_arrow(350, 175, 220, 175, page_h, color=(0.0, 0.0, 0.0))
        return s

    meta["wiring_right"] = write_pdf("wiring_right.pdf", wiring("right"))
    meta["wiring_left"] = write_pdf("wiring_left.pdf", wiring("left"))

    # Fixed-text control B: moved shaded matrix square
    def matrix(shaded_rc: tuple[int, int]) -> str:
        s = "0 0 0 rg 0 0 0 RG 1 w\n"
        s += pdf_text(72, 72, page_h, 13, "Inspection Matrix")
        ox, oy, cw, ch = 120.0, 140.0, 60.0, 40.0
        for r in range(3):
            for c in range(3):
                x = ox + c * cw
                y_bot = page_h - (oy + (r + 1) * ch)
                if (r, c) == shaded_rc:
                    s += f"q 0.25 0.45 0.75 rg {x:.2f} {y_bot:.2f} {cw:.2f} {ch:.2f} re f Q\n"
                s += f"{x:.2f} {y_bot:.2f} {cw:.2f} {ch:.2f} re S\n"
                s += pdf_text(x + 20, oy + r * ch + 24, page_h, 10, f"R{r + 1}C{c + 1}")
        return s

    meta["matrix_r1c1"] = write_pdf("matrix_r1c1.pdf", matrix((0, 0)))
    meta["matrix_r2c2"] = write_pdf("matrix_r2c2.pdf", matrix((1, 1)))
    meta["matrix_r3c3"] = write_pdf("matrix_r3c3.pdf", matrix((2, 2)))

    # Fixed-text control C: moved radio button selection
    def radio(selected: int) -> str:
        s = "0 0 0 rg 0 0 0 RG 1.2 w\n"
        s += pdf_text(72, 72, page_h, 13, "Valve Mode Selection")
        options = [(130.0, "Manual override"), (180.0, "Automatic regulation")]
        for idx, (y_top, label) in enumerate(options):
            s += pdf_circle(96.0, y_top, 7.0, page_h, fill=False)
            if idx == selected:
                s += pdf_circle(96.0, y_top, 3.8, page_h, fill=True)
            s += pdf_text(114.0, y_top + 4.0, page_h, 11, label)
        return s

    meta["radio_a"] = write_pdf("radio_a.pdf", radio(0))
    meta["radio_b"] = write_pdf("radio_b.pdf", radio(1))

    # Control D: surrounding-page text change with unchanged figure
    meta["surrounding_a"] = write_pdf(
        "surrounding_a.pdf",
        proof_text("Revision note: Initial draft issued on Monday.")
        + draw_happy_little_tree(540.0, 115.0, page_h, scale=2.5),
    )
    meta["surrounding_b"] = write_pdf(
        "surrounding_b.pdf",
        proof_text("Revision note: Second printing issued on Tuesday.")
        + draw_happy_little_tree(540.0, 115.0, page_h, scale=2.5),
    )
    return meta


# ---------------------------------------------------------------------------
# 3. HTML status lamp / ornamental / inline-image suite (Lead B)
# ---------------------------------------------------------------------------
def build_html_suite(out_dir: Path) -> dict[str, Any]:
    out_dir.mkdir(parents=True, exist_ok=True)
    Image.new("RGB", (16, 16), (220, 30, 30)).save(out_dir / "red_lamp.png")
    Image.new("RGB", (16, 16), (30, 180, 60)).save(out_dir / "green_lamp.png")
    Image.new("RGB", (16, 16), (240, 240, 240)).save(out_dir / "ornament.png")
    diag = Image.new("RGB", (400, 240), (245, 248, 255))
    d = ImageDraw.Draw(diag)
    d.rectangle([20, 20, 380, 220], outline=(30, 60, 120), width=4)
    d.line([(60, 180), (160, 120), (260, 140), (340, 60)], fill=(200, 40, 40), width=5)
    diag.save(out_dir / "chart.png")

    html = """<!doctype html>
<html>
<head><title>Status Register</title></head>
<body>
<h1>System Inspection Register</h1>
<p><img src="ornament.png" width="16" height="16" alt="">Decorative bullet before intro.</p>
<p><img src="ornament.png" width="16" height="16" role="presentation" alt="Ignored">Presentation icon omitted.</p>
<table>
  <thead><tr><th>Pump</th><th>Status</th><th>Notes</th></tr></thead>
  <tbody>
    <tr>
      <td>Pump A</td>
      <td><img src="red_lamp.png" width="16" height="16" alt="Failed"></td>
      <td>Pressure drop recorded</td>
    </tr>
    <tr>
      <td>Pump B</td>
      <td><img src="green_lamp.png" width="16" height="16" alt="Operational"></td>
      <td>Within tolerance</td>
    </tr>
    <tr>
      <td>Pump C</td>
      <td><img src="red_lamp.png" width="16" height="16" alt="Operational"></td>
      <td>Obsolete alt text claims Operational on red lamp</td>
    </tr>
  </tbody>
</table>
<p>Inline unlabelled diagram: <img src="chart.png" width="400" height="240"></p>
<p>Standalone unlabelled diagram below:</p>
<img src="chart.png" width="400" height="240">
</body>
</html>
"""
    p = out_dir / "status_register.html"
    p.write_text(html, encoding="utf-8")
    return {"file": p.name, "sha256": sha256_bytes(p.read_bytes())}


# ---------------------------------------------------------------------------
# 4. Independent TIFF suite (Lead C)
# ---------------------------------------------------------------------------
def write_tiled_lzw_tiff(
    img: Image.Image,
    path: Path,
    tile_w: int = 64,
    tile_h: int = 64,
    predictor: int = 1,
    corrupt_last_tile: bool = False,
) -> None:
    rgb = img.convert("RGB")
    w, h = rgb.size

    def compress_tile_lzw(tile_img: Image.Image) -> bytes:
        tmp = io.BytesIO()
        tile_img.save(tmp, format="TIFF", compression="tiff_lzw")
        raw = tmp.getvalue()
        endian = "<" if raw[:2] == b"II" else ">"
        ifd_off = struct.unpack_from(endian + "I", raw, 4)[0]
        count = struct.unpack_from(endian + "H", raw, ifd_off)[0]
        strip_off = strip_len = None
        for i in range(count):
            tag, typ, _cnt, val_bytes = struct.unpack_from(endian + "HHI4s", raw, ifd_off + 2 + i * 12)
            val = struct.unpack(endian + ("H" if typ == 3 else "I"), val_bytes[: (2 if typ == 3 else 4)])[0]
            if tag == 273:
                strip_off = val
            elif tag == 279:
                strip_len = val
        if strip_off is None or strip_len is None:
            raise RuntimeError("Missing strip tags in single-tile LZW buffer")
        return raw[strip_off : strip_off + strip_len]

    tiles_x = math.ceil(w / tile_w)
    tiles_y = math.ceil(h / tile_h)
    tile_blobs: list[bytes] = []
    for ty in range(tiles_y):
        for tx in range(tiles_x):
            tile = Image.new("RGB", (tile_w, tile_h), (255, 255, 255))
            box = (tx * tile_w, ty * tile_h, min((tx + 1) * tile_w, w), min((ty + 1) * tile_h, h))
            tile.paste(rgb.crop(box), (0, 0))
            if predictor == 2:
                px = bytearray(tile.tobytes())
                stride = tile_w * 3
                for row in range(tile_h):
                    base = row * stride
                    for col in range(stride - 1, 2, -1):
                        px[base + col] = (px[base + col] - px[base + col - 3]) & 0xFF
                tile = Image.frombytes("RGB", (tile_w, tile_h), bytes(px))
            blob = compress_tile_lzw(tile)
            tile_blobs.append(blob)
    if corrupt_last_tile and tile_blobs:
        tile_blobs[-1] = tile_blobs[-1][: max(1, len(tile_blobs[-1]) // 4)]

    num_tiles = len(tile_blobs)
    ifd_offset = 8
    entries = [
        (256, 4, 1, w),
        (257, 4, 1, h),
        (258, 3, 3, None),
        (259, 3, 1, 5),
        (262, 3, 1, 2),
        (277, 3, 1, 3),
        (284, 3, 1, 1),
        (317, 3, 1, predictor),
        (322, 4, 1, tile_w),
        (323, 4, 1, tile_h),
        (324, 4, num_tiles, None),
        (325, 4, num_tiles, None),
    ]
    ifd_size = 2 + len(entries) * 12 + 4
    bps_offset = ifd_offset + ifd_size
    offsets_offset = bps_offset + 6
    counts_offset = offsets_offset + (num_tiles * 4 if num_tiles > 1 else 0)
    data_offset = counts_offset + (num_tiles * 4 if num_tiles > 1 else 0)

    tile_offsets: list[int] = []
    cur = data_offset
    for blob in tile_blobs:
        tile_offsets.append(cur)
        cur += len(blob)

    buf = io.BytesIO()
    buf.write(b"II")
    buf.write(struct.pack("<HI", 42, ifd_offset))
    buf.write(struct.pack("<H", len(entries)))
    for tag, typ, cnt, val in entries:
        if tag == 258:
            buf.write(struct.pack("<HHII", tag, typ, cnt, bps_offset))
        elif tag == 324:
            buf.write(struct.pack("<HHII", tag, typ, cnt, tile_offsets[0] if num_tiles == 1 else offsets_offset))
        elif tag == 325:
            buf.write(struct.pack("<HHII", tag, typ, cnt, len(tile_blobs[0]) if num_tiles == 1 else counts_offset))
        else:
            buf.write(struct.pack("<HHII", tag, typ, cnt, int(val)))
    buf.write(struct.pack("<I", 0))
    buf.write(struct.pack("<HHH", 8, 8, 8))
    if num_tiles > 1:
        for off in tile_offsets:
            buf.write(struct.pack("<I", off))
        for blob in tile_blobs:
            buf.write(struct.pack("<I", len(blob)))
    for blob in tile_blobs:
        buf.write(blob)
    path.write_bytes(buf.getvalue())


def build_tiff_suite(out_dir: Path) -> dict[str, Any]:
    out_dir.mkdir(parents=True, exist_ok=True)
    page = Image.new("RGB", (600, 400), (255, 255, 255))
    d = ImageDraw.Draw(page)
    d.rectangle([20, 20, 580, 380], outline=(0, 0, 0), width=2)
    try:
        font = ImageFont.load_default(size=24)
    except TypeError:
        font = ImageFont.load_default()
    lines = [
        "INDEPENDENT TIFF SPECIMEN",
        "Account: 4092-ALPHA",
        "Status: VERIFIED 2026",
        "Total: 1,234.56 USD",
    ]
    y = 65
    for ln in lines:
        d.text((55, y), ln, fill=(0, 0, 0), font=font)
        y += 68

    files: dict[str, Any] = {}
    p1 = out_dir / "stripped_lzw.tif"
    page.save(p1, format="TIFF", compression="tiff_lzw")
    files["stripped_lzw"] = {"file": p1.name, "sha256": sha256_file(p1)}

    p2 = out_dir / "tiled_lzw.tif"
    write_tiled_lzw_tiff(page, p2, tile_w=64, tile_h=64, predictor=1)
    files["tiled_lzw"] = {"file": p2.name, "sha256": sha256_file(p2)}

    p2b = out_dir / "tiled_lzw_pred2.tif"
    write_tiled_lzw_tiff(page, p2b, tile_w=64, tile_h=64, predictor=2)
    files["tiled_lzw_pred2"] = {"file": p2b.name, "sha256": sha256_file(p2b)}

    p2c = out_dir / "tiled_lzw_corrupt.tif"
    write_tiled_lzw_tiff(page, p2c, tile_w=64, tile_h=64, predictor=1, corrupt_last_tile=True)
    files["tiled_lzw_corrupt"] = {"file": p2c.name, "sha256": sha256_file(p2c)}

    half = page.resize((page.width, page.height // 2), Image.Resampling.BILINEAR)
    p3 = out_dir / "half_row_fax.tif"
    half.save(p3, format="TIFF", compression="tiff_deflate", dpi=(204, 98))
    files["half_row_fax"] = {"file": p3.name, "sha256": sha256_file(p3)}

    p4 = out_dir / "stripped_deflate.tif"
    page.save(p4, format="TIFF", compression="tiff_deflate")
    files["stripped_deflate"] = {"file": p4.name, "sha256": sha256_file(p4)}

    return {"expected_lines": lines, "files": files}


def cmd_generate(args: argparse.Namespace) -> None:
    out_root = Path(args.out).resolve()
    out_root.mkdir(parents=True, exist_ok=True)
    manifest = {
        "schema": "librarian.vision-trial.v1",
        "second_impression": build_second_impression_suite(out_root / "second_impression"),
        "proof_and_controls": build_proof_sheets_and_controls(out_root / "proof_and_controls"),
        "html_suite": build_html_suite(out_root / "html_suite"),
        "tiff_suite": build_tiff_suite(out_root / "tiff_suite"),
    }
    manifest_path = out_root / "manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"Generated vision trial specimens in {out_root}")
    print(f"Manifest: {manifest_path}")


# ---------------------------------------------------------------------------
# Automated verification runner & baseline-vs-candidate scorer
# ---------------------------------------------------------------------------
def run_cmd(cmd: list[str]) -> tuple[int, str, str, float]:
    t0 = time.perf_counter()
    proc = subprocess.run(cmd, capture_output=True, text=True, check=False)
    elapsed_ms = (time.perf_counter() - t0) * 1000.0
    return proc.returncode, proc.stdout, proc.stderr, elapsed_ms


def count_red_pixels(png_path: Path) -> int:
    im = Image.open(png_path).convert("RGB")
    data = im.tobytes()
    red = 0
    for i in range(0, len(data), 3):
        r, g, b = data[i], data[i + 1], data[i + 2]
        if r > 150 and r - g > 60 and r - b > 60:
            red += 1
    return red


def token_recall(expected_lines: list[str], actual_text: str) -> float:
    exp = re.findall(r"[A-Za-z0-9]+", " ".join(expected_lines).lower())
    act = set(re.findall(r"[A-Za-z0-9]+", actual_text.lower()))
    if not exp:
        return 1.0
    return sum(1 for tok in exp if tok in act) / len(exp)


def cmd_run(args: argparse.Namespace) -> None:
    librarian = str(Path(args.librarian).resolve())
    library = Path(args.library).resolve()
    specimens = Path(args.specimens).resolve()
    out_dir = Path(args.out).resolve()
    if out_dir.exists() and any(out_dir.iterdir()):
        raise SystemExit(f"Output directory must be empty or new: {out_dir}")
    out_dir.mkdir(parents=True, exist_ok=True)
    manifest = json.loads((specimens / "manifest.json").read_text(encoding="utf-8"))

    checks: dict[str, Any] = {}
    timings_ms: dict[str, float] = {}

    def lib_cmd(*extra: str) -> list[str]:
        return [librarian, "--library", str(library), *extra]

    # --- 1. Second Impression: Archival composed extraction & cache safety ---
    arch_lib = out_dir / "lib_archival"
    arch_lib.mkdir()
    if (library / "engines").exists():
        os.symlink(library / "engines", arch_lib / "engines")
    (arch_lib / "config.toml").write_text('[processing]\npipeline = "archival"\n', encoding="utf-8")
    rc1, _, err1, ms1 = run_cmd([
        librarian, "--library", str(arch_lib), "clean",
        str(specimens / "second_impression/veterinary_inside.pdf"),
        "--extract-only", "--create-output", "-o", str(out_dir / "arch_inside"),
    ])
    rc2, _, err2, ms2 = run_cmd([
        librarian, "--library", str(arch_lib), "clean",
        str(specimens / "second_impression/veterinary_inside_moved.pdf"),
        "--extract-only", "--create-output", "-o", str(out_dir / "arch_moved"),
    ])
    arch_assets = sorted((arch_lib / "assets").glob("*.png")) if (arch_lib / "assets").exists() else []
    red_counts = {p.name: count_red_pixels(p) for p in arch_assets}
    checks["second_impression_archival_distinct_composed"] = {
        "pass": rc1 == 0 and rc2 == 0 and len(arch_assets) == 3 and all(v > 500 for v in red_counts.values()),
        "asset_count": len(arch_assets),
        "red_pixels_per_asset": red_counts,
        "rc": [rc1, rc2],
        "err": [err1.strip()[:200], err2.strip()[:200]],
    }
    timings_ms["archival_two_docs"] = round(ms1 + ms2, 1)

    # --- 2. Second Impression: Margin-crossing arrow figure bounds ---
    margin_out = out_dir / "parse_margin"
    margin_out.mkdir()
    rc, _, err, ms = run_cmd(lib_cmd(
        "parse", str(specimens / "second_impression/veterinary_margin_arrow.pdf"),
        "-o", str(margin_out), "--json",
    ))
    margin_lay = json.loads((margin_out / "veterinary_margin_arrow.layout.json").read_text(encoding="utf-8"))
    pics = [e for e in margin_lay["document"]["elements"] if e["role"] == "picture"]
    widths = [round(p["bbox"]["w"], 1) for p in pics]
    checks["second_impression_margin_arrows_unclipped"] = {
        "pass": rc == 0 and len(widths) == 2 and all(w >= 440.0 for w in widths),
        "picture_widths_pt": widths,
        "picture_bboxes": [p["bbox"] for p in pics],
        "err": err.strip()[:200],
    }
    timings_ms["parse_margin_arrow"] = round(ms, 1)

    # --- 3. Studio Compare: Happy Little Tree, Two Corners, Moved Arrow, Fixed-Text Controls ---
    studio_dir = out_dir / "studio"
    studio_dir.mkdir()
    proj_cache: dict[str, Path] = {}

    def rip(rel_pdf: str, name: str) -> Path:
        if name in proj_cache:
            return proj_cache[name]
        dest = studio_dir / name
        rc_r, _, err_r, _ = run_cmd(lib_cmd("rip", str(specimens / rel_pdf), "-o", str(dest), "--json"))
        if rc_r != 0:
            raise RuntimeError(f"rip failed for {rel_pdf}: {err_r}")
        proj_cache[name] = dest
        return dest

    def compare_pair(left_pdf: str, left_name: str, right_pdf: str, right_name: str) -> tuple[dict[str, Any], float]:
        lp = rip(left_pdf, left_name)
        rp = rip(right_pdf, right_name)
        rc_c, out_c, err_c, ms_c = run_cmd(lib_cmd("--json", "studio", "compare", str(lp), str(rp)))
        if rc_c != 0:
            return {"error": err_c.strip()}, ms_c
        return json.loads(out_c), ms_c

    # 3a. Happy Little Tree (small corner tree omitted on right)
    rep_tree, ms = compare_pair(
        "proof_and_controls/proof_with_small_tree.pdf", "tree_small",
        "proof_and_controls/proof_without_tree.pdf", "tree_none",
    )
    diffs = rep_tree.get("appearance", {}).get("differences", [])
    regs = diffs[0].get("regions", []) if diffs else []
    checks["happy_little_tree_removed_corner"] = {
        "pass": len(regs) == 1 and regs[0].get("kind") == "removed" and regs[0]["bbox"]["w"] < 40 and regs[0]["bbox"]["h"] < 45,
        "regions": regs,
        "changed_pixels": diffs[0].get("changed_pixels") if diffs else 0,
    }
    timings_ms["compare_happy_little_tree"] = round(ms, 1)

    # 3b. Two separated corners (must report 2 regions, not 1 full-page box)
    rep_two, ms = compare_pair(
        "proof_and_controls/proof_two_corners.pdf", "tree_two",
        "proof_and_controls/proof_without_tree.pdf", "tree_none",
    )
    diffs2 = rep_two.get("appearance", {}).get("differences", [])
    regs2 = diffs2[0].get("regions", []) if diffs2 else []
    checks["proof_two_corners_separated"] = {
        "pass": len(regs2) == 2 and all(r.get("kind") == "removed" for r in regs2),
        "region_count": len(regs2),
        "regions": regs2,
    }
    timings_ms["compare_two_corners"] = round(ms, 1)

    # 3c. Moved arrow on Second Impression (+1 inch) -> Kind::Picture + linked block
    rep_moved, ms = compare_pair(
        "second_impression/veterinary_inside.pdf", "vet_inside",
        "second_impression/veterinary_inside_moved.pdf", "vet_moved",
    )
    checks["second_impression_studio_compare_moved_arrow"] = {
        "pass": rep_moved.get("counts", {}).get("picture", 0) == 1 and len(rep_moved.get("appearance", {}).get("differences", [])) == 1,
        "counts": rep_moved.get("counts"),
        "differences": rep_moved.get("appearance", {}).get("differences"),
    }
    timings_ms["compare_vet_moved"] = round(ms, 1)

    # 3d. Reordered Second Impression pages
    rep_reord, ms = compare_pair(
        "second_impression/veterinary_inside.pdf", "vet_inside",
        "second_impression/veterinary_reordered.pdf", "vet_reordered",
    )
    checks["second_impression_studio_compare_reordered"] = {
        "pass": rep_reord.get("counts", {}).get("picture", 0) == 2,
        "counts": rep_reord.get("counts"),
        "difference_count": len(rep_reord.get("appearance", {}).get("differences", [])),
    }
    timings_ms["compare_vet_reordered"] = round(ms, 1)

    # 3e. Fixed-text controls: wiring arrow, shaded matrix, radio button, surrounding-text control
    rep_wire, _ = compare_pair("proof_and_controls/wiring_right.pdf", "wire_r", "proof_and_controls/wiring_left.pdf", "wire_l")
    rep_mat, _ = compare_pair("proof_and_controls/matrix_r1c1.pdf", "mat_11", "proof_and_controls/matrix_r2c2.pdf", "mat_22")
    rep_mat_sep, _ = compare_pair("proof_and_controls/matrix_r1c1.pdf", "mat_11", "proof_and_controls/matrix_r3c3.pdf", "mat_33")
    rep_rad, _ = compare_pair("proof_and_controls/radio_a.pdf", "rad_a", "proof_and_controls/radio_b.pdf", "rad_b")
    rep_surr, _ = compare_pair("proof_and_controls/surrounding_a.pdf", "surr_a", "proof_and_controls/surrounding_b.pdf", "surr_b")

    mat_regs = (rep_mat.get("appearance", {}).get("differences") or [{}])[0].get("regions", [])
    mat_sep_regs = (rep_mat_sep.get("appearance", {}).get("differences") or [{}])[0].get("regions", [])
    rad_regs = (rep_rad.get("appearance", {}).get("differences") or [{}])[0].get("regions", [])
    surr_diffs = rep_surr.get("appearance", {}).get("differences", [])
    checks["control_wiring_reversed_arrow"] = {
        "pass": len(rep_wire.get("appearance", {}).get("differences", [])) == 1 and len((rep_wire.get("appearance", {}).get("differences") or [{}])[0].get("regions", [])) >= 1,
        "counts": rep_wire.get("counts"),
        "regions": (rep_wire.get("appearance", {}).get("differences") or [{}])[0].get("regions", []),
    }
    checks["control_matrix_shaded_square"] = {
        "pass": (
            len(mat_regs) >= 1
            and sum(r.get("left_only_pixels", 0) for r in mat_regs) > 4000
            and sum(r.get("right_only_pixels", 0) for r in mat_regs) > 4000
            and len(mat_sep_regs) == 2
            and {r["kind"] for r in mat_sep_regs} == {"removed", "added"}
        ),
        "touching_r1c1_to_r2c2": mat_regs,
        "separated_r1c1_to_r3c3": mat_sep_regs,
    }
    checks["control_radio_selection"] = {
        "pass": len(rad_regs) == 2 and {r["kind"] for r in rad_regs} == {"removed", "added"},
        "regions": rad_regs,
    }
    checks["control_surrounding_text_only"] = {
        "pass": rep_surr.get("counts", {}).get("picture", 0) == 0 and len(surr_diffs) == 1 and all(r["bbox"]["y"] > 200 for r in surr_diffs[0].get("regions", [])),
        "counts": rep_surr.get("counts"),
        "regions": surr_diffs[0].get("regions", []) if surr_diffs else [],
    }

    # --- 4. Lead B: HTML status lamps, ornamental icon, inline unlabelled image ---
    html_out = out_dir / "parse_html"
    html_out.mkdir()
    rc_h, _, err_h, ms_h = run_cmd(lib_cmd(
        "parse", str(specimens / "html_suite/status_register.html"), "-o", str(html_out), "--json",
    ))
    html_md = (html_out / "status_register.md").read_text(encoding="utf-8") if rc_h == 0 else ""
    html_lay = json.loads((html_out / "status_register.layout.json").read_text(encoding="utf-8")) if rc_h == 0 else {}
    html_pics = [e for e in html_lay.get("document", {}).get("elements", []) if e["role"] == "picture"]
    html_tier = html_lay.get("document", {}).get("pages", [{}])[0].get("tier")
    checks["html_small_status_lamps_and_inline_unlabelled"] = {
        "pass": (
            rc_h == 0
            and "| Pump A | Failed |" in html_md
            and "| Pump B | Operational |" in html_md
            and "Ignored" not in html_md
            and len(html_pics) == 2
            and html_tier == "vision"
        ),
        "picture_elements": len(html_pics),
        "tier": html_tier,
        "markdown_excerpt": html_md,
        "err": err_h.strip()[:200],
    }
    timings_ms["parse_html"] = round(ms_h, 1)

    # 4b. HTML library import -> Markdown, audible text export, and search
    html_lib = out_dir / "lib_html"
    html_lib.mkdir()
    if (library / "engines").exists():
        os.symlink(library / "engines", html_lib / "engines")
    rc_hl, _, err_hl, _ = run_cmd([
        librarian, "--library", str(html_lib), "clean",
        str(specimens / "html_suite/status_register.html"),
        "--extract-only", "--create-output", "-o", str(out_dir / "html_lib_md"),
    ])
    rc_ht, _, _, _ = run_cmd([
        librarian, "--library", str(html_lib), "export", "1",
        "--format", "txt", "--create-output", "-o", str(out_dir / "html_lib_txt"),
    ])
    rc_hs, out_hs, _, _ = run_cmd([
        librarian, "--library", str(html_lib), "search", "Failed", "--json",
    ])
    lib_txt_files = list((out_dir / "html_lib_txt").glob("*.txt")) if (out_dir / "html_lib_txt").exists() else []
    lib_txt = lib_txt_files[0].read_text(encoding="utf-8") if lib_txt_files else ""
    search_hits = json.loads(out_hs) if rc_hs == 0 and out_hs.strip().startswith("[") else []
    checks["html_library_status_lamps_audible_and_searchable"] = {
        "pass": (
            rc_hl == 0
            and rc_ht == 0
            and "Status, Failed." in lib_txt
            and "Status, Operational." in lib_txt
            and "Ignored" not in lib_txt
            and len(search_hits) >= 1
        ),
        "search_hits": len(search_hits),
        "audible_excerpt": lib_txt,
        "err": err_hl.strip()[:200],
    }

    # --- 5. Lead C: TIFF tiled LZW, Predictor=2, corrupt refusal, half-row fax ---
    tiff_expected = manifest["tiff_suite"]["expected_lines"]
    tiff_results: dict[str, Any] = {}
    for key in ["stripped_lzw", "tiled_lzw", "tiled_lzw_pred2", "tiled_lzw_corrupt", "half_row_fax", "stripped_deflate"]:
        t_out = out_dir / f"parse_tiff_{key}"
        t_out.mkdir()
        cmd = lib_cmd("parse", str(specimens / "tiff_suite" / f"{key}.tif"), "-o", str(t_out), "--json")
        if args.ocr:
            cmd.append("--ocr")
        rc_t, _, err_t, ms_t = run_cmd(cmd)
        entry: dict[str, Any] = {"rc": rc_t, "elapsed_ms": round(ms_t, 1)}
        if rc_t == 0:
            lay = json.loads((t_out / f"{key}.layout.json").read_text(encoding="utf-8"))
            md = (t_out / f"{key}.md").read_text(encoding="utf-8")
            page0 = lay["document"]["pages"][0]
            entry["page_size_pt"] = [round(page0["width"], 1), round(page0["height"], 1)]
            entry["aspect_h_over_w"] = round(page0["height"] / max(page0["width"], 1.0), 3)
            if args.ocr:
                entry["word_recall"] = round(token_recall(tiff_expected, md), 3)
                entry["markdown"] = md.strip()
        else:
            entry["error"] = err_t.strip()[:240]
        tiff_results[key] = entry

    checks["tiff_tiled_lzw_decodes"] = {
        "pass": tiff_results["tiled_lzw"]["rc"] == 0 and tiff_results["tiled_lzw_pred2"]["rc"] == 0,
        "tiled_lzw": tiff_results["tiled_lzw"],
        "tiled_lzw_pred2": tiff_results["tiled_lzw_pred2"],
    }
    checks["tiff_corrupt_controlled_refusal"] = {
        "pass": tiff_results["tiled_lzw_corrupt"]["rc"] != 0 and "SIG" not in tiff_results["tiled_lzw_corrupt"].get("error", ""),
        "detail": tiff_results["tiled_lzw_corrupt"],
    }
    fax_ratio = tiff_results["half_row_fax"].get("aspect_h_over_w", 0.0)
    fax_recall = tiff_results["half_row_fax"].get("word_recall")
    checks["tiff_half_row_fax_aspect_restored"] = {
        "pass": tiff_results["half_row_fax"]["rc"] == 0 and 0.60 <= fax_ratio <= 0.78 and (not args.ocr or (fax_recall or 0.0) >= 0.85),
        "detail": tiff_results["half_row_fax"],
        "control_deflate": tiff_results["stripped_deflate"],
        "control_stripped_lzw": tiff_results["stripped_lzw"],
    }

    rusage = resource.getrusage(resource.RUSAGE_CHILDREN)
    rss_kb = rusage.ru_maxrss // 1024 if sys.platform == "darwin" else rusage.ru_maxrss
    passed = sum(1 for c in checks.values() if c["pass"])
    report = {
        "schema": "librarian.vision-trial-run.v1",
        "librarian": librarian,
        "librarian_sha256": sha256_file(Path(librarian)),
        "ocr_enabled": bool(args.ocr),
        "machine": {
            "platform": platform.platform(),
            "machine": platform.machine(),
            "python": platform.python_version(),
            "child_peak_rss_mb": round(rss_kb / 1024.0, 1),
        },
        "summary": {"passed": passed, "total": len(checks)},
        "timings_ms": timings_ms,
        "checks": checks,
    }
    report_path = out_dir / "results.json"
    report_path.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"Passed {passed}/{len(checks)} checks -> {report_path}")
    for name, item in checks.items():
        mark = "PASS" if item["pass"] else "FAIL"
        print(f"  [{mark}] {name}")


def cmd_compare_runs(args: argparse.Namespace) -> None:
    base = json.loads(Path(args.baseline).read_text(encoding="utf-8"))
    cand = json.loads(Path(args.candidate).read_text(encoding="utf-8"))
    print("| Check | Baseline | Candidate |")
    print("| --- | --- | --- |")
    all_keys = list(dict.fromkeys([*base["checks"].keys(), *cand["checks"].keys()]))
    for key in all_keys:
        b = "PASS" if base["checks"].get(key, {}).get("pass") else "FAIL"
        c = "PASS" if cand["checks"].get(key, {}).get("pass") else "FAIL"
        print(f"| `{key}` | {b} | {c} |")
    print()
    print(
        f"Baseline: {base['summary']['passed']}/{base['summary']['total']} "
        f"(peak child RSS {base['machine']['child_peak_rss_mb']} MB)"
    )
    print(
        f"Candidate: {cand['summary']['passed']}/{cand['summary']['total']} "
        f"(peak child RSS {cand['machine']['child_peak_rss_mb']} MB)"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description="Librarian independent image & vision trial")
    sub = parser.add_subparsers(dest="command", required=True)

    p_gen = sub.add_parser("generate", help="Generate reproducible specimens and manifest.json")
    p_gen.add_argument("--out", required=True, help="Output directory outside the repository")
    p_gen.set_defaults(func=cmd_generate)

    p_run = sub.add_parser("run", help="Run the trial suite against a librarian binary")
    p_run.add_argument("--librarian", required=True, help="Path to librarian executable")
    p_run.add_argument("--library", required=True, help="Library directory with installed engines")
    p_run.add_argument("--specimens", required=True, help="Generated specimens directory")
    p_run.add_argument("--out", required=True, help="New output directory for results.json")
    p_run.add_argument("--ocr", action="store_true", help="Enable local OCR on the TIFF suite")
    p_run.set_defaults(func=cmd_run)

    p_cmp = sub.add_parser("compare-runs", help="Compare baseline and candidate results.json")
    p_cmp.add_argument("baseline", help="Baseline results.json")
    p_cmp.add_argument("candidate", help="Candidate results.json")
    p_cmp.set_defaults(func=cmd_compare_runs)

    args = parser.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()
