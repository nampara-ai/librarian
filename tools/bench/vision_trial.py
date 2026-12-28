#!/usr/bin/env python3
"""Independent image and vision trial package for Librarian (Examiner v2).

Generates original, reproducible, copyright-free test specimens and runs
paired baseline-vs-candidate checks across:
  1. Second Impression (shared PDF XObject horse photo + vector/annotation arrows,
     completeness, pixel parity, directional arrowhead localization, adversarial controls)
  2. Studio Compare (Happy Little Tree, two corners, micro-changes, 2pt page shift,
     JPEG Q85 recompression noise vs real edits, fixed-text visual-state controls)
  3. Blinded Contradictory Lamp & Legitimate Reuse suite (HTML local/JPEG/data-URI + DOCX)
  4. Archival TIFF suite (tiled LZW, Predictor=2, big-endian 16-bit, planar RGB,
     1-bit WhiteIsZero, 8-bit palette, Orientation=6 fax, pixel reconstruction,
     exact structured OCR field/numeric fidelity, hardened controlled refusal)

Subcommands:
  generate      Write specimens and manifest.json to a directory outside the repo
  run           Run the trial suite against a librarian executable and save JSON
  compare-runs  Print a paired Markdown table comparing two saved run reports
  self-test     Verify the examiner itself rejects poisoned/adversarial answers

Requires Python 3.12+ and Pillow (`PIL`). Makes zero network or paid API calls.
"""

from __future__ import annotations

import argparse
import base64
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
import tempfile
import time
import zipfile
import zlib
from pathlib import Path
from typing import Any

from PIL import Image, ImageDraw, ImageFilter, ImageFont

EXAMINER_VERSION = "2.0"
MANIFEST_SCHEMA = "librarian.vision-trial.v2"
RUN_SCHEMA = "librarian.vision-trial-run.v2"


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


# ---------------------------------------------------------------------------
# Minimal PDF 1.7 writer with shared XObject, JPEG, and annotation support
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

    def add_jpeg_image(self, img: Image.Image, quality: int = 85) -> int:
        rgb = img.convert("RGB")
        w, h = rgb.size
        buf = io.BytesIO()
        rgb.save(buf, format="JPEG", quality=quality, subsampling=2)
        raw = buf.getvalue()
        header = (
            f"<< /Type /XObject /Subtype /Image /Width {w} /Height {h} "
            f"/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {len(raw)} >>\nstream\n"
        ).encode("ascii")
        return self.add_obj(header + raw + b"\nendstream")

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
        "hock_moved": {"u": 0.698, "v": 0.555},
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
    p1_arrow_inside = (hind_x - 35.0, fore_y - 32.0, fore_x + 8.0, fore_y - 4.0)
    p2_arrow_inside = (fore_x + 35.0, hind_y - 32.0, hind_x - 8.0, hind_y - 4.0)
    p2_arrow_moved = (fore_x + 35.0, hind_y - 104.0, hind_x - 8.0, hind_y - 76.0)
    p1_arrow_outside = (ix - 45.0, fore_y + 24.0, fore_x - 4.0, fore_y + 2.0)
    p2_arrow_outside = (ix + iw + 45.0, hind_y + 24.0, hind_x + 4.0, hind_y + 2.0)
    hock_x, hock_y = p2_arrow_moved[2], p2_arrow_moved[3]

    caption = "Figure detail. Examine the point indicated."
    header = "Veterinary Gait & Hoof Examination Report"
    body = (
        "Subject: Adult gray gelding, broadside view. Both impressions use the same "
        "calibrated photograph. Inspect the indicated anatomical landmark closely."
    )

    def make_shared_pdf(
        path: Path,
        page_specs: list[dict[str, Any]],
        jpeg_quality: int | None = None,
    ) -> dict[str, Any]:
        pdf = PdfBuilder()
        font_id = pdf.add_font_helvetica()
        img_id = (
            pdf.add_jpeg_image(horse_img, quality=jpeg_quality)
            if jpeg_quality is not None
            else pdf.add_rgb_image(horse_img)
        )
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
                    # Form XObject BBox matches the annotation Rect so PDFium
                    # and MuPDF map the appearance stream 1:1 without shrinking.
                    ap_id = pdf.add_stream(
                        f"/Type /XObject /Subtype /Form /BBox [{rx0:.2f} {ry0:.2f} {rx1:.2f} {ry1:.2f}]",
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
                    "arrow_top_left_pt": list(spec["arrow"]) if spec.get("arrow") else None,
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
                {"arrow": p2_arrow_moved, "expected_target": "hock_moved"},
            ],
        ),
        "veterinary_margin_arrow": make_shared_pdf(
            out_dir / "veterinary_margin_arrow.pdf",
            [
                {"arrow": p1_arrow_outside, "expected_target": "near_forefoot"},
                {"arrow": p2_arrow_outside, "expected_target": "near_hind_foot"},
            ],
        ),
        "veterinary_margin_annot_arrow": make_shared_pdf(
            out_dir / "veterinary_margin_annot_arrow.pdf",
            [
                {"arrow": p1_arrow_outside, "as_annot": True, "expected_target": "near_forefoot"},
                {"arrow": p2_arrow_outside, "as_annot": True, "expected_target": "near_hind_foot"},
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
        "veterinary_faint_1p": make_shared_pdf(
            out_dir / "veterinary_faint_1p.pdf",
            [
                {"arrow": p1_arrow_inside, "color": (0.76, 0.72, 0.72), "lw": 1.2, "expected_target": "near_forefoot"},
            ],
        ),
        "veterinary_annot_arrow": make_shared_pdf(
            out_dir / "veterinary_annot_arrow.pdf",
            [
                {"arrow": p1_arrow_inside, "as_annot": True, "expected_target": "near_forefoot"},
                {"arrow": p2_arrow_inside, "as_annot": True, "expected_target": "near_hind_foot"},
            ],
        ),
        "veterinary_jpeg_q85": make_shared_pdf(
            out_dir / "veterinary_jpeg_q85.pdf",
            [
                {"arrow": p1_arrow_inside, "expected_target": "near_forefoot"},
                {"arrow": p2_arrow_inside, "expected_target": "near_hind_foot"},
            ],
            jpeg_quality=85,
        ),
        "veterinary_jpeg_q85_moved": make_shared_pdf(
            out_dir / "veterinary_jpeg_q85_moved.pdf",
            [
                {"arrow": p1_arrow_inside, "expected_target": "near_forefoot"},
                {"arrow": p2_arrow_moved, "expected_target": "hock_moved"},
            ],
            jpeg_quality=85,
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
        "targets_pt": {
            "near_forefoot": [round(fore_x, 2), round(fore_y, 2)],
            "near_hind_foot": [round(hind_x, 2), round(hind_y, 2)],
            "hock_moved": [round(hock_x, 2), round(hock_y, 2)],
        },
        "files": records,
    }


# ---------------------------------------------------------------------------
# 2. Proof sheets, micro-changes, page shifts, and fixed-text controls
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
    small_tree_content = proof_text() + draw_happy_little_tree(555.0, 68.0, page_h, scale=1.0)
    no_tree_content = proof_text()
    meta["proof_with_small_tree"] = write_pdf("proof_with_small_tree.pdf", small_tree_content)
    meta["proof_without_tree"] = write_pdf("proof_without_tree.pdf", no_tree_content)
    meta["proof_with_large_tree"] = write_pdf(
        "proof_with_large_tree.pdf",
        proof_text() + draw_happy_little_tree(540.0, 115.0, page_h, scale=2.5),
    )
    bottom_left_mark = f"q 0.85 0.1 0.1 rg 72.0 {page_h - 720.0:.2f} 18.0 18.0 re f Q\n"
    meta["proof_two_corners"] = write_pdf(
        "proof_two_corners.pdf",
        small_tree_content + bottom_left_mark,
    )

    # Shifted page controls (+2pt right, +2pt down)
    meta["shift_2pt_identical"] = write_pdf(
        "shift_2pt_identical.pdf",
        f"q 1 0 0 1 2.0 -2.0 cm\n{small_tree_content}Q\n",
    )
    meta["shift_2pt_tree_removed"] = write_pdf(
        "shift_2pt_tree_removed.pdf",
        f"q 1 0 0 1 2.0 -2.0 cm\n{no_tree_content}Q\n",
    )

    # Micro-change controls: 1.8pt decimal point & 10pt drawn checkbox
    decimal_base = "0 0 0 rg\n" + pdf_text(72, 120, page_h, 12, "Dosage protocol: 12 5 mg per hour")
    decimal_dot = f"q 0 0 0 rg 179.0 {page_h - 120.5:.2f} 1.8 1.8 re f Q\n"
    meta["micro_decimal_a"] = write_pdf("micro_decimal_a.pdf", decimal_base)
    meta["micro_decimal_b"] = write_pdf("micro_decimal_b.pdf", decimal_base + decimal_dot)

    cb_base = (
        "0 0 0 rg 0 0 0 RG 1.0 w\n"
        + pdf_text(72, 90, page_h, 12, "Release Checklist")
        + f"72.0 {page_h - 130.0:.2f} 10.0 10.0 re S\n"
        + pdf_text(90, 129, page_h, 11, "Secondary interlock verified")
    )
    cb_tick = (
        "q 0 0 0 RG 1.4 w "
        f"74.0 {page_h - 125.0:.2f} m 76.8 {page_h - 128.2:.2f} l 80.5 {page_h - 121.8:.2f} l S Q\n"
    )
    meta["micro_checkbox_unchecked"] = write_pdf("micro_checkbox_unchecked.pdf", cb_base)
    meta["micro_checkbox_checked"] = write_pdf("micro_checkbox_checked.pdf", cb_base + cb_tick)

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
# 3. Blinded Contradictory Lamp, Legitimate Reuse, and DOCX status suite
# ---------------------------------------------------------------------------
def build_minimal_status_docx(path: Path, media: list[tuple[str, bytes]], rows: list[tuple[str, str, str, str]]) -> None:
    """Create a self-contained OOXML .docx with neutral image names inside a table."""
    content_types = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="png" ContentType="image/png"/>
  <Default Extension="jpg" ContentType="image/jpeg"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"""
    root_rels = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"""
    doc_rels_items = [
        f'<Relationship Id="rId{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/{name}"/>'
        for i, (name, _) in enumerate(media, start=1)
    ]
    doc_rels = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        + "".join(doc_rels_items)
        + "</Relationships>"
    )
    row_xml = [
        "<w:tr><w:trPr><w:tblHeader/></w:trPr>"
        "<w:tc><w:p><w:r><w:t>Unit</w:t></w:r></w:p></w:tc>"
        "<w:tc><w:p><w:r><w:t>State</w:t></w:r></w:p></w:tc>"
        "<w:tc><w:p><w:r><w:t>Log</w:t></w:r></w:p></w:tc></w:tr>"
    ]
    for idx, (unit, rid, descr, note) in enumerate(rows, start=1):
        row_xml.append(
            "<w:tr>"
            f"<w:tc><w:p><w:r><w:t>{unit}</w:t></w:r></w:p></w:tc>"
            "<w:tc><w:p><w:r><w:drawing><wp:inline>"
            '<wp:extent cx="152400" cy="152400"/>'
            f'<wp:docPr id="{idx}" name="Item {idx}" descr="{descr}"/>'
            "<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">"
            "<pic:pic><pic:blipFill>"
            f'<a:blip r:embed="{rid}"/>'
            "</pic:blipFill></pic:pic></a:graphicData></a:graphic>"
            "</wp:inline></w:drawing></w:r></w:p></w:tc>"
            f"<w:tc><w:p><w:r><w:t>{note}</w:t></w:r></w:p></w:tc>"
            "</w:tr>"
        )
    document_xml = (
        '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" '
        'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" '
        'xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" '
        'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" '
        'xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture">'
        "<w:body><w:tbl>"
        + "".join(row_xml)
        + "</w:tbl></w:body></w:document>"
    )
    with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("[Content_Types].xml", content_types)
        zf.writestr("_rels/.rels", root_rels)
        zf.writestr("word/_rels/document.xml.rels", doc_rels)
        zf.writestr("word/document.xml", document_xml)
        for name, data in media:
            zf.writestr(f"word/media/{name}", data)


def build_html_suite(out_dir: Path) -> dict[str, Any]:
    out_dir.mkdir(parents=True, exist_ok=True)
    # Neutral icon artwork (no revealing filenames in blind specimens)
    lamp_a = Image.new("RGB", (16, 16), (220, 30, 30))
    lamp_b = Image.new("RGB", (16, 16), (30, 180, 60))
    ornament = Image.new("RGB", (16, 16), (240, 240, 240))
    avatar = Image.new("RGB", (24, 24), (185, 195, 210))
    ad = ImageDraw.Draw(avatar)
    ad.ellipse([7, 4, 17, 14], fill=(90, 105, 125))
    ad.pieslice([3, 14, 21, 28], 180, 360, fill=(90, 105, 125))
    warn_icon = Image.new("RGB", (16, 16), (255, 255, 255))
    wd = ImageDraw.Draw(warn_icon)
    wd.polygon([(8, 2), (14, 14), (2, 14)], fill=(235, 185, 30), outline=(120, 85, 10))

    diag = Image.new("RGB", (400, 240), (245, 248, 255))
    d = ImageDraw.Draw(diag)
    d.rectangle([20, 20, 380, 220], outline=(30, 60, 120), width=4)
    d.line([(60, 180), (160, 120), (260, 140), (340, 60)], fill=(200, 40, 40), width=5)

    def png_bytes(im: Image.Image) -> bytes:
        b = io.BytesIO()
        im.save(b, format="PNG")
        return b.getvalue()

    def jpg_bytes(im: Image.Image, q: int = 75) -> bytes:
        b = io.BytesIO()
        im.save(b, format="JPEG", quality=q)
        return b.getvalue()

    lamp_a_png = png_bytes(lamp_a)
    lamp_b_png = png_bytes(lamp_b)
    lamp_a_jpg = jpg_bytes(lamp_a, q=75)

    (out_dir / "i_01.png").write_bytes(lamp_a_png)
    (out_dir / "i_02.png").write_bytes(lamp_b_png)
    (out_dir / "i_03.png").write_bytes(lamp_a_png)
    (out_dir / "i_04.jpg").write_bytes(lamp_a_jpg)
    (out_dir / "i_05.png").write_bytes(png_bytes(ornament))
    (out_dir / "i_06.png").write_bytes(png_bytes(avatar))
    (out_dir / "i_07.png").write_bytes(png_bytes(warn_icon))
    diag.save(out_dir / "fig_01.png")

    # 1. Blinded exact-duplicate status register (neutral filenames & neutral notes)
    blind_exact = """<!doctype html>
<html>
<head><title>Inspection Register</title></head>
<body>
<h1>System Inspection Register</h1>
<p><img src="i_05.png" width="16" height="16" alt="">Decorative bullet before intro.</p>
<p><img src="i_05.png" width="16" height="16" role="presentation" alt="Ignored">Presentation icon omitted.</p>
<table>
  <thead><tr><th>Unit</th><th>Status</th><th>Record</th></tr></thead>
  <tbody>
    <tr><td>Unit 101</td><td><img src="i_01.png" width="16" height="16" alt="Failed"></td><td>Cycle 14 reading</td></tr>
    <tr><td>Unit 102</td><td><img src="i_02.png" width="16" height="16" alt="Operational"></td><td>Cycle 14 reading</td></tr>
    <tr><td>Unit 103</td><td><img src="i_03.png" width="16" height="16" alt="Operational"></td><td>Cycle 14 reading</td></tr>
  </tbody>
</table>
<p>Inline unlabelled diagram: <img src="fig_01.png" width="400" height="240"></p>
<p>Standalone unlabelled diagram below:</p>
<img src="fig_01.png" width="400" height="240">
</body>
</html>
"""
    p_exact = out_dir / "blind_status_exact.html"
    p_exact.write_text(blind_exact, encoding="utf-8")

    # 2. Blinded re-encoded (PNG vs JPEG Q75) status register
    blind_reenc = """<!doctype html>
<html>
<head><title>Facility Log</title></head>
<body>
<h1>Facility Log</h1>
<table>
  <thead><tr><th>Unit</th><th>Status</th><th>Log</th></tr></thead>
  <tbody>
    <tr><td>Unit 201</td><td><img src="i_01.png" width="16" height="16" alt="Failed"></td><td>Shift 1</td></tr>
    <tr><td>Unit 202</td><td><img src="i_02.png" width="16" height="16" alt="Operational"></td><td>Shift 1</td></tr>
    <tr><td>Unit 203</td><td><img src="i_04.jpg" width="16" height="16" alt="Operational"></td><td>Shift 1</td></tr>
  </tbody>
</table>
</body>
</html>
"""
    p_reenc = out_dir / "blind_status_reencoded.html"
    p_reenc.write_text(blind_reenc, encoding="utf-8")

    # 3. Blinded inline data: URI status register (zero external files)
    u1 = "data:image/png;base64," + base64.b64encode(lamp_a_png).decode("ascii")
    u2 = "data:image/png;base64," + base64.b64encode(lamp_b_png).decode("ascii")
    u3 = "data:image/jpeg;base64," + base64.b64encode(lamp_a_jpg).decode("ascii")
    blind_data = f"""<!doctype html>
<html>
<head><title>Embedded Log</title></head>
<body>
<table>
  <thead><tr><th>Station</th><th>Condition</th></tr></thead>
  <tbody>
    <tr><td>Station A</td><td><img src="{u1}" width="16" height="16" alt="Offline"></td></tr>
    <tr><td>Station B</td><td><img src="{u2}" width="16" height="16" alt="Online"></td></tr>
    <tr><td>Station C</td><td><img src="{u3}" width="16" height="16" alt="Online"></td></tr>
  </tbody>
</table>
</body>
</html>
"""
    p_data = out_dir / "blind_status_data_uri.html"
    p_data.write_text(blind_data, encoding="utf-8")

    # 4. Blinded DOCX status register (neutral media names, JPEG re-encoding)
    p_docx = out_dir / "blind_status_register.docx"
    build_minimal_status_docx(
        p_docx,
        media=[("image1.png", lamp_a_png), ("image2.png", lamp_b_png), ("image3.jpg", lamp_a_jpg)],
        rows=[
            ("Unit 301", "rId1", "Failed", "Shift 2"),
            ("Unit 302", "rId2", "Operational", "Shift 2"),
            ("Unit 303", "rId3", "Operational", "Shift 2"),
        ],
    )

    # 5. Legitimate reuse controls (MUST produce ZERO conflict warnings)
    legit = """<!doctype html>
<html>
<head><title>Legitimate Reuse Controls</title></head>
<body>
<h1>Legitimate Reuse Controls</h1>

<h2>Staff Directory (single generic placeholder avatar)</h2>
<table>
  <thead><tr><th>Profile</th><th>Department</th></tr></thead>
  <tbody>
    <tr><td><img src="i_06.png" width="24" height="24" alt="Alice Chen"></td><td>Engineering</td></tr>
    <tr><td><img src="i_06.png" width="24" height="24" alt="Bob Rivera"></td><td>Operations</td></tr>
    <tr><td><img src="i_06.png" width="24" height="24" alt="Carol Okafor"></td><td>Quality</td></tr>
  </tbody>
</table>

<h2>Mixed Directory (distinct portraits alongside shared default avatar)</h2>
<table>
  <thead><tr><th>Member</th><th>Team</th></tr></thead>
  <tbody>
    <tr><td><img src="i_01.png" width="16" height="16" alt="Alice Chen"></td><td>Alpha</td></tr>
    <tr><td><img src="i_02.png" width="16" height="16" alt="Bob Rivera"></td><td>Beta</td></tr>
    <tr><td><img src="i_06.png" width="24" height="24" alt="Carol Okafor"></td><td>Gamma</td></tr>
    <tr><td><img src="i_06.png" width="24" height="24" alt="Dave Patel"></td><td>Delta</td></tr>
  </tbody>
</table>

<h2>Advisory Log (single generic warning glyph with unique messages)</h2>
<table>
  <thead><tr><th>Notice</th><th>Owner</th></tr></thead>
  <tbody>
    <tr><td><img src="i_07.png" width="16" height="16" alt="Pressure low"></td><td>Team 1</td></tr>
    <tr><td><img src="i_07.png" width="16" height="16" alt="Filter due"></td><td>Team 2</td></tr>
    <tr><td><img src="i_07.png" width="16" height="16" alt="Calibration pending"></td><td>Team 3</td></tr>
  </tbody>
</table>

<h2>Formatting Variants (same semantic label with case/punctuation differences)</h2>
<table>
  <thead><tr><th>Item</th><th>State</th></tr></thead>
  <tbody>
    <tr><td>Line 1</td><td><img src="i_01.png" width="16" height="16" alt="Failed"></td></tr>
    <tr><td>Line 2</td><td><img src="i_02.png" width="16" height="16" alt="Operational"></td></tr>
    <tr><td>Line 3</td><td><img src="i_03.png" width="16" height="16" alt="failed."></td></tr>
    <tr><td>Line 4</td><td><img src="i_02.png" width="16" height="16" alt="Operational "></td></tr>
  </tbody>
</table>

<h2>Separate Table A (Traffic Signals)</h2>
<table>
  <thead><tr><th>Light</th><th>Rule</th></tr></thead>
  <tbody>
    <tr><td>Signal 1</td><td><img src="i_01.png" width="16" height="16" alt="Stop"></td></tr>
    <tr><td>Signal 2</td><td><img src="i_02.png" width="16" height="16" alt="Proceed"></td></tr>
  </tbody>
</table>

<h2>Separate Table B (Thermal Scale - unrelated domain)</h2>
<table>
  <thead><tr><th>Band</th><th>Label</th></tr></thead>
  <tbody>
    <tr><td>Band 1</td><td><img src="i_01.png" width="16" height="16" alt="Hot"></td></tr>
    <tr><td>Band 2</td><td><img src="i_02.png" width="16" height="16" alt="Cool"></td></tr>
  </tbody>
</table>
</body>
</html>
"""
    p_legit = out_dir / "legitimate_reuse_controls.html"
    p_legit.write_text(legit, encoding="utf-8")

    return {
        "files": {
            "blind_status_exact": {"file": p_exact.name, "sha256": sha256_file(p_exact)},
            "blind_status_reencoded": {"file": p_reenc.name, "sha256": sha256_file(p_reenc)},
            "blind_status_data_uri": {"file": p_data.name, "sha256": sha256_file(p_data)},
            "blind_status_register_docx": {"file": p_docx.name, "sha256": sha256_file(p_docx)},
            "legitimate_reuse_controls": {"file": p_legit.name, "sha256": sha256_file(p_legit)},
        }
    }


# ---------------------------------------------------------------------------
# 4. Archival TIFF suite (tiled LZW, Predictor=2, big-endian 16-bit, planar,
#    1-bit WhiteIsZero, 8-bit palette, Orientation=6 fax, corrupt tile refusal)
# ---------------------------------------------------------------------------
def _compress_lzw_bytes(raw_bytes: bytes, w: int, h: int, mode: str) -> bytes:
    """Use Pillow's libtiff LZW encoder on a single-strip image to get compliant LZW bytes."""
    im = Image.frombytes(mode, (w, h), raw_bytes)
    tmp = io.BytesIO()
    im.save(tmp, format="TIFF", compression="tiff_lzw")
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


def _pack_tiff(
    endian: str,
    entries: list[tuple[int, int, int, Any]],
    tile_blobs: list[bytes],
) -> bytes:
    """Pack a classic TIFF with sorted IFD entries and external array payloads."""
    entries = sorted(entries, key=lambda item: item[0])
    ifd_offset = 8
    ifd_size = 2 + len(entries) * 12 + 4
    extra = bytearray()
    extra_base = ifd_offset + ifd_size
    resolved: list[tuple[int, int, int, bytes]] = []

    def type_size(typ: int) -> int:
        return {1: 1, 2: 1, 3: 2, 4: 4, 5: 8}[typ]

    # First pass: lay out non-tile external values
    tile_off_idx = tile_cnt_idx = None
    for idx, (tag, typ, cnt, val) in enumerate(entries):
        if tag == 324:
            tile_off_idx = idx
            resolved.append((tag, typ, cnt, b"\x00\x00\x00\x00"))
            continue
        if tag == 325:
            tile_cnt_idx = idx
            resolved.append((tag, typ, cnt, b"\x00\x00\x00\x00"))
            continue
        if isinstance(val, bytes):
            payload = val
        elif typ == 5:
            payload = struct.pack(endian + "II", val[0], val[1])
        elif isinstance(val, (list, tuple)):
            fmt = {3: "H", 4: "I"}[typ]
            payload = struct.pack(endian + fmt * len(val), *val)
        else:
            fmt = {3: "H", 4: "I"}[typ]
            payload = struct.pack(endian + fmt, int(val))
        if len(payload) <= 4:
            resolved.append((tag, typ, cnt, payload.ljust(4, b"\x00")))
        else:
            if len(extra) % 2:
                extra.append(0)
            off = extra_base + len(extra)
            extra.extend(payload)
            resolved.append((tag, typ, cnt, struct.pack(endian + "I", off)))

    # Reserve space for tile offsets and byte counts arrays
    num_tiles = len(tile_blobs)
    if num_tiles > 1:
        if len(extra) % 4:
            extra.extend(b"\x00" * (4 - len(extra) % 4))
        offsets_pos = extra_base + len(extra)
        extra.extend(b"\x00" * (4 * num_tiles))
        counts_pos = extra_base + len(extra)
        extra.extend(b"\x00" * (4 * num_tiles))
    else:
        offsets_pos = counts_pos = 0

    data_start = extra_base + len(extra)
    tile_offsets: list[int] = []
    cur = data_start
    for blob in tile_blobs:
        tile_offsets.append(cur)
        cur += len(blob)

    if num_tiles > 1:
        off_bytes = struct.pack(endian + f"{num_tiles}I", *tile_offsets)
        cnt_bytes = struct.pack(endian + f"{num_tiles}I", *[len(b) for b in tile_blobs])
        extra[offsets_pos - extra_base : offsets_pos - extra_base + len(off_bytes)] = off_bytes
        extra[counts_pos - extra_base : counts_pos - extra_base + len(cnt_bytes)] = cnt_bytes
        assert tile_off_idx is not None and tile_cnt_idx is not None
        resolved[tile_off_idx] = (324, 4, num_tiles, struct.pack(endian + "I", offsets_pos))
        resolved[tile_cnt_idx] = (325, 4, num_tiles, struct.pack(endian + "I", counts_pos))
    else:
        assert tile_off_idx is not None and tile_cnt_idx is not None
        resolved[tile_off_idx] = (324, 4, 1, struct.pack(endian + "I", tile_offsets[0]))
        resolved[tile_cnt_idx] = (325, 4, 1, struct.pack(endian + "I", len(tile_blobs[0])))

    buf = io.BytesIO()
    buf.write(b"II" if endian == "<" else b"MM")
    buf.write(struct.pack(endian + "HI", 42, ifd_offset))
    buf.write(struct.pack(endian + "H", len(resolved)))
    for tag, typ, cnt, val_bytes in resolved:
        buf.write(struct.pack(endian + "HHI", tag, typ, cnt))
        buf.write(val_bytes)
    buf.write(struct.pack(endian + "I", 0))
    buf.write(extra)
    for blob in tile_blobs:
        buf.write(blob)
    return buf.getvalue()


def write_tiled_lzw_tiff(
    img: Image.Image,
    path: Path,
    tile_w: int = 64,
    tile_h: int = 64,
    predictor: int = 1,
    corrupt_last_tile: bool = False,
    endian: str = "<",
    bits_per_sample: int = 8,
    planar: int = 1,
    orientation: int | None = None,
    dpi: tuple[int, int] | None = None,
) -> None:
    rgb = img.convert("RGB")
    w, h = rgb.size
    tiles_x = math.ceil(w / tile_w)
    tiles_y = math.ceil(h / tile_h)
    tile_blobs: list[bytes] = []

    if planar == 2:
        channels = rgb.split()
        for ch in channels:
            for ty in range(tiles_y):
                for tx in range(tiles_x):
                    tile = Image.new("L", (tile_w, tile_h), 255)
                    box = (tx * tile_w, ty * tile_h, min((tx + 1) * tile_w, w), min((ty + 1) * tile_h, h))
                    tile.paste(ch.crop(box), (0, 0))
                    tile_blobs.append(_compress_lzw_bytes(tile.tobytes(), tile_w, tile_h, "L"))
    elif bits_per_sample == 16:
        for ty in range(tiles_y):
            for tx in range(tiles_x):
                tile = Image.new("RGB", (tile_w, tile_h), (255, 255, 255))
                box = (tx * tile_w, ty * tile_h, min((tx + 1) * tile_w, w), min((ty + 1) * tile_h, h))
                tile.paste(rgb.crop(box), (0, 0))
                raw8 = tile.tobytes()
                u16_vals = [(b << 8) | b for b in raw8]
                if predictor == 2:
                    stride = tile_w * 3
                    for row in range(tile_h):
                        base = row * stride
                        for col in range(stride - 1, 2, -1):
                            u16_vals[base + col] = (u16_vals[base + col] - u16_vals[base + col - 3]) & 0xFFFF
                packed = struct.pack(endian + f"{len(u16_vals)}H", *u16_vals)
                tile_blobs.append(_compress_lzw_bytes(packed, tile_w * 2, tile_h, "RGB"))
    else:
        for ty in range(tiles_y):
            for tx in range(tiles_x):
                tile = Image.new("RGB", (tile_w, tile_h), (255, 255, 255))
                box = (tx * tile_w, ty * tile_h, min((tx + 1) * tile_w, w), min((ty + 1) * tile_h, h))
                tile.paste(rgb.crop(box), (0, 0))
                px = bytearray(tile.tobytes())
                if predictor == 2:
                    stride = tile_w * 3
                    for row in range(tile_h):
                        base = row * stride
                        for col in range(stride - 1, 2, -1):
                            px[base + col] = (px[base + col] - px[base + col - 3]) & 0xFF
                tile_blobs.append(_compress_lzw_bytes(bytes(px), tile_w, tile_h, "RGB"))

    if corrupt_last_tile and tile_blobs:
        tile_blobs[-1] = tile_blobs[-1][: max(1, len(tile_blobs[-1]) // 4)]

    entries: list[tuple[int, int, int, Any]] = [
        (256, 4, 1, w),
        (257, 4, 1, h),
        (258, 3, 3, (bits_per_sample, bits_per_sample, bits_per_sample)),
        (259, 3, 1, 5),
        (262, 3, 1, 2),
        (277, 3, 1, 3),
        (284, 3, 1, planar),
        (317, 3, 1, predictor),
        (322, 4, 1, tile_w),
        (323, 4, 1, tile_h),
        (324, 4, len(tile_blobs), None),
        (325, 4, len(tile_blobs), None),
    ]
    if orientation is not None:
        entries.append((274, 3, 1, orientation))
    if dpi is not None:
        entries.append((282, 5, 1, (dpi[0], 1)))
        entries.append((283, 5, 1, (dpi[1], 1)))
        entries.append((296, 3, 1, 2))
    path.write_bytes(_pack_tiff(endian, entries, tile_blobs))


def write_bilevel_whitezero_tiled_lzw(img_1bit: Image.Image, path: Path, tile_w: int = 64, tile_h: int = 64) -> None:
    bw = img_1bit.convert("1")
    w, h = bw.size
    tiles_x = math.ceil(w / tile_w)
    tiles_y = math.ceil(h / tile_h)
    tile_blobs: list[bytes] = []
    for ty in range(tiles_y):
        for tx in range(tiles_x):
            tile = Image.new("1", (tile_w, tile_h), 1)
            box = (tx * tile_w, ty * tile_h, min((tx + 1) * tile_w, w), min((ty + 1) * tile_h, h))
            tile.paste(bw.crop(box), (0, 0))
            # WhiteIsZero: bit 0 = white, bit 1 = black (invert Pillow's 1=white bits)
            inv = bytes(b ^ 0xFF for b in tile.tobytes())
            tile_blobs.append(_compress_lzw_bytes(inv, tile_w // 8, tile_h, "L"))
    entries = [
        (256, 4, 1, w),
        (257, 4, 1, h),
        (258, 3, 1, 1),
        (259, 3, 1, 5),
        (262, 3, 1, 0),  # WhiteIsZero
        (277, 3, 1, 1),
        (284, 3, 1, 1),
        (322, 4, 1, tile_w),
        (323, 4, 1, tile_h),
        (324, 4, len(tile_blobs), None),
        (325, 4, len(tile_blobs), None),
    ]
    path.write_bytes(_pack_tiff("<", entries, tile_blobs))


def write_palette8_tiled_lzw(w: int, h: int, path: Path, tile_w: int = 64, tile_h: int = 64) -> Image.Image:
    palette_rgb = [(245, 245, 240), (200, 35, 35), (30, 140, 60), (30, 75, 190)]
    cmap_r = [0] * 256
    cmap_g = [0] * 256
    cmap_b = [0] * 256
    for i, (r, g, b) in enumerate(palette_rgb):
        cmap_r[i] = r * 257
        cmap_g[i] = g * 257
        cmap_b[i] = b * 257
    idx_img = Image.new("L", (w, h), 0)
    idraw = ImageDraw.Draw(idx_img)
    idraw.rectangle([10, 10, w // 2, h // 2], fill=1)
    idraw.rectangle([w // 2, 10, w - 10, h // 2], fill=2)
    idraw.rectangle([10, h // 2, w - 10, h - 10], fill=3)

    expected_rgb = Image.new("RGB", (w, h))
    ipx = idx_img.load()
    epx = expected_rgb.load()
    for y in range(h):
        for x in range(w):
            epx[x, y] = palette_rgb[ipx[x, y]]

    tiles_x = math.ceil(w / tile_w)
    tiles_y = math.ceil(h / tile_h)
    tile_blobs: list[bytes] = []
    for ty in range(tiles_y):
        for tx in range(tiles_x):
            tile = Image.new("L", (tile_w, tile_h), 0)
            box = (tx * tile_w, ty * tile_h, min((tx + 1) * tile_w, w), min((ty + 1) * tile_h, h))
            tile.paste(idx_img.crop(box), (0, 0))
            tile_blobs.append(_compress_lzw_bytes(tile.tobytes(), tile_w, tile_h, "L"))

    entries = [
        (256, 4, 1, w),
        (257, 4, 1, h),
        (258, 3, 1, 8),
        (259, 3, 1, 5),
        (262, 3, 1, 3),  # Palette
        (277, 3, 1, 1),
        (284, 3, 1, 1),
        (320, 3, 768, cmap_r + cmap_g + cmap_b),
        (322, 4, 1, tile_w),
        (323, 4, 1, tile_h),
        (324, 4, len(tile_blobs), None),
        (325, 4, len(tile_blobs), None),
    ]
    path.write_bytes(_pack_tiff("<", entries, tile_blobs))
    return expected_rgb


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

    ref_png = out_dir / "reference_page.png"
    page.save(ref_png)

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

    # Archival edge-case TIFF stress suite
    pattern = Image.new("RGB", (90, 70), (240, 244, 248))
    pd = ImageDraw.Draw(pattern)
    pd.rectangle([6, 6, 44, 34], fill=(210, 45, 45))
    pd.rectangle([45, 6, 83, 34], fill=(40, 155, 70))
    pd.rectangle([6, 35, 83, 63], fill=(45, 85, 200))
    pd.line([(0, 0), (89, 69)], fill=(20, 20, 20), width=2)
    pattern.save(out_dir / "archival_pattern_ref.png")

    p_mm16 = out_dir / "mm_16bit_tiled_lzw_pred2.tif"
    write_tiled_lzw_tiff(pattern, p_mm16, tile_w=64, tile_h=64, predictor=2, endian=">", bits_per_sample=16)
    files["mm_16bit_tiled_lzw_pred2"] = {"file": p_mm16.name, "sha256": sha256_file(p_mm16)}

    p_planar = out_dir / "planar_rgb_tiled_lzw.tif"
    write_tiled_lzw_tiff(pattern, p_planar, tile_w=64, tile_h=64, predictor=1, planar=2)
    files["planar_rgb_tiled_lzw"] = {"file": p_planar.name, "sha256": sha256_file(p_planar)}

    bw_ref = pattern.convert("L").point(lambda v: 0 if v < 128 else 255).convert("1")
    bw_ref.convert("RGB").save(out_dir / "bilevel_ref.png")
    p_bw = out_dir / "bilevel_whitezero_tiled_lzw.tif"
    write_bilevel_whitezero_tiled_lzw(bw_ref, p_bw, tile_w=64, tile_h=64)
    files["bilevel_whitezero_tiled_lzw"] = {"file": p_bw.name, "sha256": sha256_file(p_bw)}

    p_pal = out_dir / "palette8_tiled_lzw.tif"
    pal_ref = write_palette8_tiled_lzw(90, 70, p_pal, tile_w=64, tile_h=64)
    pal_ref.save(out_dir / "palette8_ref.png")
    files["palette8_tiled_lzw"] = {"file": p_pal.name, "sha256": sha256_file(p_pal)}

    # Orientation=6 (Rotate 90 CW) + swapped fax DPI (98 x 204 stored -> 204 x 98 displayed)
    rot_src = half.rotate(90, expand=True)  # 200 x 600 stored; Orientation=6 rotates 90 CW back to 600 x 200
    p_rot_fax = out_dir / "rot90_fax_tiled_lzw.tif"
    write_tiled_lzw_tiff(rot_src, p_rot_fax, tile_w=64, tile_h=64, predictor=1, orientation=6, dpi=(98, 204))
    files["rot90_fax_tiled_lzw"] = {"file": p_rot_fax.name, "sha256": sha256_file(p_rot_fax)}

    return {
        "expected_lines": lines,
        "expected_fields": {
            "account": "4092-ALPHA",
            "status": "VERIFIED 2026",
            "total": "1,234.56 USD",
        },
        "expected_numbers": ["4092", "2026", "1,234.56"],
        "files": files,
    }


def cmd_generate(args: argparse.Namespace) -> None:
    out_root = Path(args.out).resolve()
    out_root.mkdir(parents=True, exist_ok=True)
    manifest = {
        "schema": MANIFEST_SCHEMA,
        "examiner_version": EXAMINER_VERSION,
        "second_impression": build_second_impression_suite(out_root / "second_impression"),
        "proof_and_controls": build_proof_sheets_and_controls(out_root / "proof_and_controls"),
        "html_suite": build_html_suite(out_root / "html_suite"),
        "tiff_suite": build_tiff_suite(out_dir=out_root / "tiff_suite"),
    }
    manifest_path = out_root / "manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"Generated vision trial v2 specimens in {out_root}")
    print(f"Manifest: {manifest_path} (sha256={sha256_file(manifest_path)[:16]})")


# ---------------------------------------------------------------------------
# Pure Examiner v2 scoring & verification primitives
# ---------------------------------------------------------------------------
def count_red_pixels(png_path: Path) -> int:
    im = Image.open(png_path).convert("RGB")
    data = im.tobytes()
    red = 0
    for i in range(0, len(data), 3):
        r, g, b = data[i], data[i + 1], data[i + 2]
        if r > 150 and r - g > 60 and r - b > 60:
            red += 1
    return red


def compare_image_parity(path_a: Path, path_b: Path) -> dict[str, Any]:
    im_a = Image.open(path_a).convert("RGB")
    im_b = Image.open(path_b).convert("RGB")
    if im_a.size != im_b.size:
        return {"same_size": False, "size_a": list(im_a.size), "size_b": list(im_b.size), "mae": 255.0, "max_diff": 255}
    raw_a = im_a.tobytes()
    raw_b = im_b.tobytes()
    total_abs = 0
    max_diff = 0
    diff_channels = 0
    for ca, cb in zip(raw_a, raw_b, strict=True):
        d = abs(ca - cb)
        if d:
            diff_channels += 1
            total_abs += d
            if d > max_diff:
                max_diff = d
    return {
        "same_size": True,
        "size": list(im_a.size),
        "mae": round(total_abs / max(len(raw_a), 1), 4),
        "max_diff": max_diff,
        "byte_exact": diff_channels == 0,
    }


def analyze_arrow_in_crop(
    png_path: Path,
    crop_bbox_pt: list[float],
    targets_pt: dict[str, list[float]],
    expected_target: str | None = None,
    min_red_pixels: int = 1800,
    max_tip_error_pt: float = 18.0,
) -> dict[str, Any]:
    """Verify red-arrow completeness, arrowhead presence, direction, and target localization."""
    im = Image.open(png_path).convert("RGB")
    w, h = im.size
    bx, by, bw, bh = crop_bbox_pt
    data = im.tobytes()
    pts: list[tuple[float, float]] = []
    for py in range(h):
        row_off = py * w * 3
        y_pt = by + (py + 0.5) * bh / h
        for px in range(w):
            i = row_off + px * 3
            r, g, b = data[i], data[i + 1], data[i + 2]
            if r > 150 and r - g > 60 and r - b > 60:
                x_pt = bx + (px + 0.5) * bw / w
                pts.append((x_pt, y_pt))

    red_pixels = len(pts)
    if red_pixels == 0:
        return {
            "red_pixels": 0,
            "span_pt": 0.0,
            "has_arrowhead": False,
            "localized_target": None,
            "targets_hit": [],
            "ambiguous_targets": False,
            "pass": expected_target == "none_absent",
        }

    xs = [p[0] for p in pts]
    ys = [p[1] for p in pts]
    span_pt = math.hypot(max(xs) - min(xs), max(ys) - min(ys))

    # Principal axis via covariance of red-ink coordinates
    mx = sum(xs) / red_pixels
    my = sum(ys) / red_pixels
    sxx = sum((x - mx) ** 2 for x in xs)
    syy = sum((y - my) ** 2 for y in ys)
    sxy = sum((x - mx) * (y - my) for x, y in pts)
    theta = 0.5 * math.atan2(2.0 * sxy, sxx - syy)
    ux, uy = math.cos(theta), math.sin(theta)
    nx, ny = -uy, ux

    projs = [(x - mx) * ux + (y - my) * uy for x, y in pts]
    min_i = min(range(red_pixels), key=lambda k: projs[k])
    max_i = max(range(red_pixels), key=lambda k: projs[k])
    e0, e1 = pts[min_i], pts[max_i]

    def end_stats(end_pt: tuple[float, float], radius: float = 15.0) -> tuple[int, float]:
        ex, ey = end_pt
        count = 0
        perp_vals: list[float] = []
        r2 = radius * radius
        for x, y in pts:
            if (x - ex) ** 2 + (y - ey) ** 2 <= r2:
                count += 1
                perp_vals.append((x - ex) * nx + (y - ey) * ny)
        width_pt = (max(perp_vals) - min(perp_vals)) if perp_vals else 0.0
        return count, width_pt

    c0, w0 = end_stats(e0)
    c1, w1 = end_stats(e1)
    # Arrowhead end is significantly wider perpendicular to the shaft than the tail
    if w0 >= w1:
        tip_pt, tail_pt = e0, e1
        head_w, tail_w = w0, max(w1, 0.1)
        head_c, tail_c = c0, max(c1, 1)
    else:
        tip_pt, tail_pt = e1, e0
        head_w, tail_w = w1, max(w0, 0.1)
        head_c, tail_c = c1, max(c0, 1)

    width_ratio = head_w / tail_w
    density_ratio = head_c / tail_c
    has_arrowhead = head_w >= 7.0 and (width_ratio >= 1.45 or density_ratio >= 1.35)

    # Distance from each named landmark to nearest red pixel (catches two-target ambiguity)
    targets_hit: list[str] = []
    tip_distances: dict[str, float] = {}
    for name, (tx, ty) in targets_pt.items():
        tip_distances[name] = round(math.hypot(tip_pt[0] - tx, tip_pt[1] - ty), 2)
        nearest = min(math.hypot(x - tx, y - ty) for x, y in pts)
        if nearest <= max_tip_error_pt:
            targets_hit.append(name)

    ambiguous_targets = "near_forefoot" in targets_hit and "near_hind_foot" in targets_hit
    nearest_tip_target = min(tip_distances, key=lambda k: tip_distances[k])
    nearest_tip_dist = tip_distances[nearest_tip_target]
    localized_target = (
        nearest_tip_target
        if (has_arrowhead and not ambiguous_targets and nearest_tip_dist <= max_tip_error_pt)
        else None
    )

    passed = True
    if expected_target == "none_absent":
        passed = red_pixels == 0
    elif expected_target == "uncertain_clipped_head":
        passed = red_pixels >= 800 and not has_arrowhead
    elif expected_target == "ambiguous_both_feet":
        passed = ambiguous_targets
    elif expected_target is not None:
        other_dists = [d for k, d in tip_distances.items() if k != expected_target]
        passed = (
            red_pixels >= min_red_pixels
            and span_pt >= 60.0
            and has_arrowhead
            and not ambiguous_targets
            and localized_target == expected_target
            and tip_distances[expected_target] <= max_tip_error_pt
            and all(tip_distances[expected_target] < d * 0.35 for d in other_dists)
        )

    return {
        "red_pixels": red_pixels,
        "span_pt": round(span_pt, 1),
        "tip_pt": [round(tip_pt[0], 1), round(tip_pt[1], 1)],
        "tail_pt": [round(tail_pt[0], 1), round(tail_pt[1], 1)],
        "head_width_pt": round(head_w, 2),
        "tail_width_pt": round(tail_w, 2),
        "width_ratio": round(width_ratio, 2),
        "has_arrowhead": has_arrowhead,
        "tip_distances_pt": tip_distances,
        "targets_hit": sorted(targets_hit),
        "ambiguous_targets": ambiguous_targets,
        "localized_target": localized_target,
        "pass": passed,
    }


def token_recall(expected_lines: list[str], actual_text: str) -> float:
    """Legacy Cycle-1 bag-of-tokens recall (retained ONLY as secondary diagnostic)."""
    exp = re.findall(r"[A-Za-z0-9]+", " ".join(expected_lines).lower())
    act = set(re.findall(r"[A-Za-z0-9]+", actual_text.lower()))
    if not exp:
        return 1.0
    return sum(1 for tok in exp if tok in act) / len(exp)


def score_structured_ocr(
    actual_text: str,
    allow_fax_alpha_space: bool = False,
) -> dict[str, Any]:
    """Exact field-value association and ordered numerical fidelity examiner.

    Rejects swapped fields (Account 2026 / Status 4092), transposed digits
    (1,234.65), and optical digit errors (4O92 / 2O26).
    """
    cleaned = re.sub(r"<!--.*?-->", " ", actual_text, flags=re.S)
    cleaned = re.sub(r"[*_`#]+", "", cleaned)
    flat = re.sub(r"\s+", " ", cleaned).strip()

    # Slice strictly by ordered field labels so values cannot cross field boundaries
    m_acct = re.search(r"(?i)\baccount\s*:\s*(.*?)(?=\bstatus\s*:|\btotal\s*:|$)", flat)
    m_stat = re.search(r"(?i)\bstatus\s*:\s*(.*?)(?=\btotal\s*:|\baccount\s*:|$)", flat)
    m_tot = re.search(r"(?i)\btotal\s*:\s*(.*?)(?=\baccount\s*:|\bstatus\s*:|$)", flat)

    acct_val = m_acct.group(1).strip() if m_acct else ""
    stat_val = m_stat.group(1).strip() if m_stat else ""
    tot_val = m_tot.group(1).strip() if m_tot else ""

    if allow_fax_alpha_space:
        acct_ok = re.fullmatch(r"4092-AL\s*PHA", acct_val) is not None
    else:
        acct_ok = acct_val == "4092-ALPHA"
    stat_ok = stat_val == "VERIFIED 2026"
    tot_ok = tot_val == "1,234.56 USD"

    extracted_numbers = re.findall(r"\b\d[\d,]*(?:\.\d+)?\b", flat)
    expected_numbers = ["4092", "2026", "1,234.56"]
    numbers_exact = extracted_numbers == expected_numbers

    legacy = round(
        token_recall(
            [
                "INDEPENDENT TIFF SPECIMEN",
                "Account: 4092-ALPHA",
                "Status: VERIFIED 2026",
                "Total: 1,234.56 USD",
            ],
            actual_text,
        ),
        3,
    )
    return {
        "pass": acct_ok and stat_ok and tot_ok and numbers_exact,
        "field_matches": {"account": acct_ok, "status": stat_ok, "total": tot_ok},
        "extracted_fields": {"account": acct_val, "status": stat_val, "total": tot_val},
        "extracted_numbers": extracted_numbers,
        "ordered_numbers_exact": numbers_exact,
        "legacy_token_recall": legacy,
    }


def score_controlled_refusal(
    rc: int,
    stderr: str,
    out_dir: Path | None,
    expected_terms: tuple[str, ...] = ("tiff", "tile", "lzw", "truncated", "decode", "corrupt", "invalid"),
) -> dict[str, Any]:
    """Verify a clean, non-crashing refusal with explicit diagnostic output and zero partial files."""
    exited_cleanly = 0 < rc < 128
    err_clean = stderr.strip()
    err_lower = err_clean.lower()
    crash_markers = ("panicked at", "segmentation fault", "sigsegv", "sigabrt", "core dumped")
    no_crash_marker = not any(m in err_lower for m in crash_markers)
    has_diagnostic = len(err_clean) >= 12 and any(t in err_lower for t in expected_terms)
    leftover = (
        sorted(p.name for p in out_dir.iterdir() if p.suffix in {".md", ".json"})
        if (out_dir is not None and out_dir.exists())
        else []
    )
    no_partial_outputs = len(leftover) == 0
    return {
        "pass": exited_cleanly and no_crash_marker and has_diagnostic and no_partial_outputs,
        "rc": rc,
        "exited_cleanly": exited_cleanly,
        "no_crash_marker": no_crash_marker,
        "has_diagnostic": has_diagnostic,
        "leftover_outputs": leftover,
        "error": err_clean[:240],
    }


# ---------------------------------------------------------------------------
# Self-test: prove Examiner v2 rejects poisoned/adversarial inputs
# ---------------------------------------------------------------------------
def cmd_self_test(_args: argparse.Namespace) -> None:
    failures: list[str] = []

    def expect(name: str, cond: bool, detail: Any = None) -> None:
        mark = "PASS" if cond else "FAIL"
        print(f"  [{mark}] {name}")
        if not cond:
            failures.append(f"{name}: {detail}")

    print(f"Running Examiner v{EXAMINER_VERSION} adversarial self-test...")

    # 1. OCR field association & numerical fidelity attacks
    good = "INDEPENDENT TIFF SPECIMEN\nAccount: 4092-ALPHA\nStatus: VERIFIED 2026\nTotal: 1,234.56 USD"
    r_good = score_structured_ocr(good)
    expect("ocr_accepts_exact_reading", r_good["pass"], r_good)

    swapped = "INDEPENDENT TIFF SPECIMEN\nAccount: 2026-ALPHA\nStatus: VERIFIED 4092\nTotal: 1,234.56 USD"
    r_swap = score_structured_ocr(swapped)
    expect(
        "ocr_rejects_swapped_4092_2026_despite_1.0_token_recall",
        (not r_swap["pass"]) and r_swap["legacy_token_recall"] == 1.0,
        r_swap,
    )

    transposed = "INDEPENDENT TIFF SPECIMEN\nAccount: 4092-ALPHA\nStatus: VERIFIED 2026\nTotal: 1,234.65 USD"
    r_trans = score_structured_ocr(transposed)
    expect(
        "ocr_rejects_transposed_1234_65_despite_high_recall",
        (not r_trans["pass"]) and r_trans["legacy_token_recall"] >= 0.9,
        r_trans,
    )

    optical = "INDEPENDENT TIFF SPECIMEN\nAccount: 4O92-ALPHA\nStatus: VERIFIED 2O26\nTotal: 1,234.56 USD"
    r_opt = score_structured_ocr(optical)
    expect(
        "ocr_rejects_optical_4O92_2O26_despite_0.857_recall",
        (not r_opt["pass"]) and r_opt["legacy_token_recall"] >= 0.85,
        r_opt,
    )

    # 2. Controlled refusal attacks
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        r_sigsegv = score_controlled_refusal(-11, "", tmp)
        expect("refusal_rejects_unix_sigsegv_rc_neg11", not r_sigsegv["pass"], r_sigsegv)

        r_139 = score_controlled_refusal(139, "Segmentation fault (core dumped)", tmp)
        expect("refusal_rejects_shell_signal_139", not r_139["pass"], r_139)

        r_empty = score_controlled_refusal(1, "", tmp)
        expect("refusal_rejects_empty_stderr", not r_empty["pass"], r_empty)

        r_panic = score_controlled_refusal(101, "thread 'main' panicked at tiff tile decode", tmp)
        expect("refusal_rejects_rust_panic", not r_panic["pass"], r_panic)

        dirty = tmp / "dirty"
        dirty.mkdir()
        (dirty / "partial.md").write_text("partial", encoding="utf-8")
        r_dirty = score_controlled_refusal(1, "Truncated TIFF LZW tile stream", dirty)
        expect("refusal_rejects_leftover_partial_output", not r_dirty["pass"], r_dirty)

        clean = tmp / "clean"
        clean.mkdir()
        r_ok = score_controlled_refusal(1, "error: Truncated TIFF LZW tile stream", clean)
        expect("refusal_accepts_clean_error_exit", r_ok["pass"], r_ok)

        # 3. Graphical arrow localization attacks (synthetic crops)
        crop_bbox = [106.0, 140.0, 400.0, 262.5]
        targets_pt = {
            "near_forefoot": [233.2, 361.8],
            "near_hind_foot": [393.2, 361.8],
            "hock_moved": [385.2, 285.8],
        }
        scale_x, scale_y = 1112 / 400.0, 731 / 262.5

        def pt_to_px(x: float, y: float) -> tuple[float, float]:
            return ((x - 106.0) * scale_x, (y - 140.0) * scale_y)

        def draw_synth_arrow(
            out_png: Path,
            arrows: list[tuple[float, float, float, float]],
            clip_head: bool = False,
            shrunken_59px: bool = False,
        ) -> None:
            im = Image.new("RGB", (1112, 731), (220, 224, 220))
            dr = ImageDraw.Draw(im)
            if shrunken_59px:
                dr.rectangle([500, 556, 514, 560], fill=(217, 20, 20))
                im.save(out_png)
                return
            for x0, y0, x1, y1 in arrows:
                p0, p1 = pt_to_px(x0, y0), pt_to_px(x1, y1)
                dx, dy = p1[0] - p0[0], p1[1] - p0[1]
                dist = math.hypot(dx, dy)
                ux, uy = dx / dist, dy / dist
                nx, ny = -uy, ux
                bx, by = p1[0] - ux * 33.0, p1[1] - uy * 33.0
                dr.line([p0, (bx, by)], fill=(217, 20, 20), width=7)
                if not clip_head:
                    dr.polygon(
                        [p1, (bx + nx * 15.0, by + ny * 15.0), (bx - nx * 15.0, by - ny * 15.0)],
                        fill=(217, 20, 20),
                    )
            im.save(out_png)

        fore_arrow = (358.2, 329.8, 241.2, 357.8)
        hind_arrow = (268.2, 329.8, 385.2, 357.8)

        p_smudge = tmp / "smudge.png"
        draw_synth_arrow(p_smudge, [], shrunken_59px=True)
        r_smudge = analyze_arrow_in_crop(p_smudge, crop_bbox, targets_pt, expected_target="near_forefoot")
        expect("arrow_rejects_59px_shrunken_annot_smudge", not r_smudge["pass"], r_smudge)

        p_wrong = tmp / "wrong_foot.png"
        draw_synth_arrow(p_wrong, [hind_arrow])
        r_wrong = analyze_arrow_in_crop(p_wrong, crop_bbox, targets_pt, expected_target="near_forefoot")
        expect("arrow_rejects_wrong_foot_target", not r_wrong["pass"], r_wrong)

        p_clipped = tmp / "clipped.png"
        draw_synth_arrow(p_clipped, [fore_arrow], clip_head=True)
        r_clip_fail = analyze_arrow_in_crop(p_clipped, crop_bbox, targets_pt, expected_target="near_forefoot")
        r_clip_ok = analyze_arrow_in_crop(p_clipped, crop_bbox, targets_pt, expected_target="uncertain_clipped_head")
        expect("arrow_detects_clipped_head_missing_direction", (not r_clip_fail["pass"]) and r_clip_ok["pass"], r_clip_fail)

        p_both = tmp / "both.png"
        draw_synth_arrow(p_both, [fore_arrow, hind_arrow])
        r_both_fail = analyze_arrow_in_crop(p_both, crop_bbox, targets_pt, expected_target="near_forefoot")
        r_both_ok = analyze_arrow_in_crop(p_both, crop_bbox, targets_pt, expected_target="ambiguous_both_feet")
        expect("arrow_detects_two_target_ambiguity", (not r_both_fail["pass"]) and r_both_ok["pass"], r_both_fail)

        p_valid = tmp / "valid_fore.png"
        draw_synth_arrow(p_valid, [fore_arrow])
        r_valid = analyze_arrow_in_crop(p_valid, crop_bbox, targets_pt, expected_target="near_forefoot")
        expect("arrow_accepts_complete_localized_forefoot_arrow", r_valid["pass"], r_valid)

    if failures:
        raise SystemExit("Self-test FAILED:\n  - " + "\n  - ".join(failures))
    print("All Examiner v2 self-tests passed.")


# ---------------------------------------------------------------------------
# Automated verification runner & baseline-vs-candidate scorer (Examiner v2)
# ---------------------------------------------------------------------------
def run_cmd(cmd: list[str]) -> tuple[int, str, str, float]:
    t0 = time.perf_counter()
    proc = subprocess.run(cmd, capture_output=True, text=True, check=False)
    elapsed_ms = (time.perf_counter() - t0) * 1000.0
    return proc.returncode, proc.stdout, proc.stderr, elapsed_ms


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

    def make_sub_lib(name: str, pipeline: str = "archival") -> Path:
        sub = out_dir / name
        sub.mkdir()
        if (library / "engines").exists():
            os.symlink(library / "engines", sub / "engines")
        (sub / "config.toml").write_text(f'[processing]\npipeline = "{pipeline}"\n', encoding="utf-8")
        return sub

    targets_pt = manifest["second_impression"]["targets_pt"]
    img_bbox_pt = manifest["second_impression"]["image_bbox_pt"]

    # --- 1. Second Impression: Archival composed extraction, completeness & target localization ---
    arch_lib = make_sub_lib("lib_archival", "archival")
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
    asset_analyses = {
        p.name: analyze_arrow_in_crop(p, img_bbox_pt, targets_pt, min_red_pixels=1800)
        for p in arch_assets
    }
    localized_set = {a["localized_target"] for a in asset_analyses.values()}
    checks["second_impression_archival_distinct_and_localized"] = {
        "pass": (
            rc1 == 0
            and rc2 == 0
            and len(arch_assets) == 3
            and localized_set == {"near_forefoot", "near_hind_foot", "hock_moved"}
            and all(a["has_arrowhead"] and a["red_pixels"] >= 1800 for a in asset_analyses.values())
        ),
        "asset_count": len(arch_assets),
        "localized_targets": sorted(t for t in localized_set if t),
        "analyses": asset_analyses,
        "rc": [rc1, rc2],
        "err": [err1.strip()[:200], err2.strip()[:200]],
    }
    timings_ms["archival_two_docs"] = round(ms1 + ms2, 1)

    # --- 2. Second Impression: Annotation BBox parity + Margin-crossing vector & annotation arrows ---
    def parse_and_rip_crops(rel_pdf: str, tag: str) -> tuple[int, dict[str, Any], list[Path], list[list[float]], float]:
        p_out = out_dir / f"parse_{tag}"
        p_out.mkdir()
        rc_p, _, _err_p, ms_p = run_cmd(lib_cmd("parse", str(specimens / rel_pdf), "-o", str(p_out), "--json"))
        lay_files = list(p_out.glob("*.layout.json"))
        lay = json.loads(lay_files[0].read_text(encoding="utf-8")) if rc_p == 0 and lay_files else {}
        pics = [e for e in lay.get("document", {}).get("elements", []) if e["role"] == "picture"]
        bboxes = [[p["bbox"]["x"], p["bbox"]["y"], p["bbox"]["w"], p["bbox"]["h"]] for p in pics]
        r_out = out_dir / f"rip_{tag}"
        exp_out = out_dir / f"exp_{tag}"
        rc_r, _, _, _ = run_cmd(lib_cmd("rip", str(specimens / rel_pdf), "-o", str(r_out), "--json"))
        crop_paths: list[Path] = []
        if rc_r == 0:
            rc_e, _, _, _ = run_cmd(
                lib_cmd("studio", "export", str(r_out), "-o", str(exp_out), "--sensitive-copy", "--json")
            )
            if rc_e == 0 and exp_out.exists():
                crop_paths = sorted(exp_out.rglob("*.png"))
        return rc_p, lay, crop_paths, bboxes, ms_p

    rc_vi, _, vi_crops, vi_boxes, _ = parse_and_rip_crops("second_impression/veterinary_inside.pdf", "vet_inside")
    rc_va, _, va_crops, va_boxes, ms_va = parse_and_rip_crops("second_impression/veterinary_annot_arrow.pdf", "vet_annot")
    annot_analyses = [
        analyze_arrow_in_crop(p, b, targets_pt, expected_target=exp)
        for p, b, exp in zip(va_crops, va_boxes, ["near_forefoot", "near_hind_foot"], strict=False)
    ]
    annot_parity = [
        compare_image_parity(a, b) for a, b in zip(vi_crops, va_crops, strict=False)
    ]
    checks["second_impression_annot_pixel_parity_and_target"] = {
        "pass": (
            rc_vi == 0
            and rc_va == 0
            and len(annot_analyses) == 2
            and all(a["pass"] for a in annot_analyses)
            and len(annot_parity) == 2
            and all(p["same_size"] and p["mae"] <= 0.5 for p in annot_parity)
        ),
        "analyses": annot_analyses,
        "parity_vs_vector": annot_parity,
    }
    timings_ms["parse_annot_arrow"] = round(ms_va, 1)

    rc_vm, _, vm_crops, vm_boxes, ms_vm = parse_and_rip_crops("second_impression/veterinary_margin_arrow.pdf", "vet_margin")
    rc_vma, _, vma_crops, vma_boxes, _ = parse_and_rip_crops("second_impression/veterinary_margin_annot_arrow.pdf", "vet_margin_annot")
    margin_vec_analyses = [
        analyze_arrow_in_crop(p, b, targets_pt, expected_target=exp)
        for p, b, exp in zip(vm_crops, vm_boxes, ["near_forefoot", "near_hind_foot"], strict=False)
    ]
    margin_annot_analyses = [
        analyze_arrow_in_crop(p, b, targets_pt, expected_target=exp)
        for p, b, exp in zip(vma_crops, vma_boxes, ["near_forefoot", "near_hind_foot"], strict=False)
    ]
    margin_parity = [
        {
            "red_pixel_diff": abs(va["red_pixels"] - aa["red_pixels"]),
            "tip_delta_pt": round(
                math.hypot(va["tip_pt"][0] - aa["tip_pt"][0], va["tip_pt"][1] - aa["tip_pt"][1]),
                2,
            ),
            "vector_red_pixels": va["red_pixels"],
            "annot_red_pixels": aa["red_pixels"],
        }
        for va, aa in zip(margin_vec_analyses, margin_annot_analyses, strict=False)
    ]
    checks["second_impression_margin_vector_and_annot_unclipped"] = {
        "pass": (
            rc_vm == 0
            and rc_vma == 0
            and len(vm_boxes) == 2
            and all(b[2] >= 440.0 for b in vm_boxes)
            and len(vma_boxes) == 2
            and all(b[2] >= 440.0 for b in vma_boxes)
            and len(margin_vec_analyses) == 2
            and all(a["pass"] for a in margin_vec_analyses)
            and len(margin_annot_analyses) == 2
            and all(a["pass"] for a in margin_annot_analyses)
            and len(margin_parity) == 2
            and all(p["red_pixel_diff"] <= 5 and p["tip_delta_pt"] <= 1.0 for p in margin_parity)
        ),
        "vector_widths_pt": [round(b[2], 1) for b in vm_boxes],
        "annot_widths_pt": [round(b[2], 1) for b in vma_boxes],
        "vector_analyses": margin_vec_analyses,
        "annot_analyses": margin_annot_analyses,
        "parity": margin_parity,
    }
    timings_ms["parse_margin_arrow"] = round(ms_vm, 1)

    # Adversarial graphical controls (no arrow, clipped head, two targets)
    _, _, no_crops, no_boxes, _ = parse_and_rip_crops("second_impression/veterinary_no_arrow.pdf", "vet_no_arrow")
    _, _, clip_crops, clip_boxes, _ = parse_and_rip_crops("second_impression/veterinary_clipped_head.pdf", "vet_clipped")
    _, _, two_crops, two_boxes, _ = parse_and_rip_crops("second_impression/veterinary_two_targets.pdf", "vet_two_targets")
    adv_no = analyze_arrow_in_crop(no_crops[0], no_boxes[0], targets_pt, expected_target="none_absent") if no_crops else {"pass": False}
    adv_clip = analyze_arrow_in_crop(clip_crops[0], clip_boxes[0], targets_pt, expected_target="uncertain_clipped_head") if clip_crops else {"pass": False}
    adv_two = analyze_arrow_in_crop(two_crops[0], two_boxes[0], targets_pt, expected_target="ambiguous_both_feet") if two_crops else {"pass": False}
    checks["second_impression_adversarial_controls"] = {
        "pass": bool(adv_no["pass"] and adv_clip["pass"] and adv_two["pass"]),
        "no_arrow": adv_no,
        "clipped_head": adv_clip,
        "two_targets": adv_two,
    }

    # --- 3. Studio Compare: Tree, Micro-Changes, Shift Alignment, JPEG Noise vs Edits, Controls ---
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

    # Micro-changes: decimal point & drawn checkbox
    rep_dec, _ = compare_pair(
        "proof_and_controls/micro_decimal_a.pdf", "micro_dec_a",
        "proof_and_controls/micro_decimal_b.pdf", "micro_dec_b",
    )
    dec_regs = (rep_dec.get("appearance", {}).get("differences") or [{}])[0].get("regions", [])
    rep_cb, _ = compare_pair(
        "proof_and_controls/micro_checkbox_unchecked.pdf", "micro_cb_u",
        "proof_and_controls/micro_checkbox_checked.pdf", "micro_cb_c",
    )
    cb_regs = (rep_cb.get("appearance", {}).get("differences") or [{}])[0].get("regions", [])
    checks["studio_micro_changes_decimal_and_checkbox"] = {
        "pass": (
            len(dec_regs) == 1
            and dec_regs[0].get("kind") == "added"
            and dec_regs[0].get("changed_pixels", 0) >= 4
            and len(cb_regs) == 1
            and cb_regs[0].get("kind") == "added"
        ),
        "decimal_regions": dec_regs,
        "checkbox_regions": cb_regs,
    }

    # Global 2pt page shift: identical vs removed corner tree
    rep_shift_id, _ = compare_pair(
        "proof_and_controls/proof_with_small_tree.pdf", "tree_small",
        "proof_and_controls/shift_2pt_identical.pdf", "shift_id",
    )
    rep_shift_rm, _ = compare_pair(
        "proof_and_controls/proof_with_small_tree.pdf", "tree_small",
        "proof_and_controls/shift_2pt_tree_removed.pdf", "shift_rm",
    )
    shift_id_diffs = rep_shift_id.get("appearance", {}).get("differences", [])
    shift_id_regs = shift_id_diffs[0].get("regions", []) if shift_id_diffs else []
    shift_id_align = shift_id_diffs[0].get("alignment") if shift_id_diffs else None
    shift_rm_diffs = rep_shift_rm.get("appearance", {}).get("differences", [])
    shift_rm_regs = shift_rm_diffs[0].get("regions", []) if shift_rm_diffs else []
    shift_rm_align = shift_rm_diffs[0].get("alignment") if shift_rm_diffs else None
    checks["studio_shift_2pt_alignment_and_isolation"] = {
        "pass": (
            shift_id_align is not None
            and len(shift_id_regs) == 0
            and shift_rm_align is not None
            and len(shift_rm_regs) == 1
            and shift_rm_regs[0].get("kind") == "removed"
            and shift_rm_regs[0]["bbox"]["x"] > 500
        ),
        "shift_identical_alignment": shift_id_align,
        "shift_identical_regions": len(shift_id_regs),
        "shift_removed_alignment": shift_rm_align,
        "shift_removed_regions": shift_rm_regs,
    }

    # JPEG Q85 recompression noise vs real arrow move + faint arrow sensitivity
    rep_jpg_same, _ = compare_pair(
        "second_impression/veterinary_inside.pdf", "vet_inside",
        "second_impression/veterinary_jpeg_q85.pdf", "vet_jpg85",
    )
    rep_jpg_moved, _ = compare_pair(
        "second_impression/veterinary_inside.pdf", "vet_inside",
        "second_impression/veterinary_jpeg_q85_moved.pdf", "vet_jpg85_moved",
    )
    rep_faint, _ = compare_pair(
        "second_impression/veterinary_no_arrow.pdf", "vet_no_arrow_s",
        "second_impression/veterinary_faint_1p.pdf", "vet_faint_1p_s",
    )
    jpg_same_diffs = rep_jpg_same.get("appearance", {}).get("differences", [])
    checks["studio_jpeg_recompression_vs_real_and_faint_edits"] = {
        "pass": (
            rep_jpg_same.get("counts", {}).get("picture", 0) == 0
            and all(d.get("rendering_noise_only") is True for d in jpg_same_diffs)
            and rep_jpg_moved.get("counts", {}).get("picture", 0) == 1
            and rep_faint.get("counts", {}).get("picture", 0) == 1
        ),
        "jpeg_unchanged_counts": rep_jpg_same.get("counts"),
        "jpeg_unchanged_noise_flags": [d.get("rendering_noise_only") for d in jpg_same_diffs],
        "jpeg_moved_counts": rep_jpg_moved.get("counts"),
        "faint_arrow_counts": rep_faint.get("counts"),
    }

    # Fixed-text controls: wiring, matrix, radio, surrounding-text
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

    # --- 4. Blinded Contradictory Lamp & Legitimate Reuse Suite ---
    def parse_doc(rel_path: str, tag: str) -> tuple[int, str, dict[str, Any], float]:
        p_out = out_dir / f"parse_{tag}"
        p_out.mkdir()
        rc_d, _, _err_d, ms_d = run_cmd(lib_cmd("parse", str(specimens / rel_path), "-o", str(p_out), "--json"))
        md_files = list(p_out.glob("*.md"))
        lay_files = list(p_out.glob("*.layout.json"))
        md = md_files[0].read_text(encoding="utf-8") if rc_d == 0 and md_files else ""
        lay = json.loads(lay_files[0].read_text(encoding="utf-8")) if rc_d == 0 and lay_files else {}
        return rc_d, md, lay, ms_d

    def routing_info(lay: dict[str, Any]) -> tuple[str | None, list[str]]:
        doc = lay.get("document", {})
        tier = (doc.get("pages") or [{}])[0].get("tier")
        reasons = [r for rt in doc.get("routing", []) for r in rt.get("reasons", [])]
        return tier, reasons

    rc_hx, md_hx, lay_hx, ms_hx = parse_doc("html_suite/blind_status_exact.html", "blind_exact")
    hx_pics = [e for e in lay_hx.get("document", {}).get("elements", []) if e["role"] == "picture"]
    hx_tier, hx_reasons = routing_info(lay_hx)
    checks["html_small_status_lamps_and_inline_unlabelled"] = {
        "pass": (
            rc_hx == 0
            and "| Unit 101 | Failed |" in md_hx
            and "| Unit 102 | Operational |" in md_hx
            and "| Unit 103 | Operational |" in md_hx
            and "Ignored" not in md_hx
            and len(hx_pics) == 2
            and hx_tier in ("vision", "review")
        ),
        "picture_elements": len(hx_pics),
        "tier": hx_tier,
        "reasons": hx_reasons,
    }
    timings_ms["parse_html"] = round(ms_hx, 1)

    rc_hr, md_hr, lay_hr, _ = parse_doc("html_suite/blind_status_reencoded.html", "blind_reenc")
    rc_hd, md_hd, lay_hd, _ = parse_doc("html_suite/blind_status_data_uri.html", "blind_data")
    rc_dx, md_dx, lay_dx, _ = parse_doc("html_suite/blind_status_register.docx", "blind_docx")
    rc_lg, _, lay_lg, _ = parse_doc("html_suite/legitimate_reuse_controls.html", "legit_reuse")

    hr_tier, hr_reasons = routing_info(lay_hr)
    hd_tier, hd_reasons = routing_info(lay_hd)
    dx_tier, dx_reasons = routing_info(lay_dx)
    lg_tier, lg_reasons = routing_info(lay_lg)

    def has_conflict_reason(reasons: list[str]) -> bool:
        return any("conflicting" in r.lower() and "image" in r.lower() for r in reasons)

    checks["contradictory_lamp_blinded_html_and_docx_detection"] = {
        "pass": (
            rc_hx == 0 and hx_tier == "review" and has_conflict_reason(hx_reasons)
            and rc_hr == 0 and hr_tier == "review" and has_conflict_reason(hr_reasons)
            and rc_hd == 0 and hd_tier == "review" and has_conflict_reason(hd_reasons)
            and rc_dx == 0 and dx_tier == "review" and has_conflict_reason(dx_reasons)
            # Must NOT fabricate/rewrite Unit 103 / 203 / 303 text
            and "| Unit 103 | Operational |" in md_hx
            and "| Unit 203 | Operational |" in md_hr
            and "| Station C | Online |" in md_hd
            and "| Unit 303 | Operational |" in md_dx
        ),
        "exact_html": {"tier": hx_tier, "reasons": hx_reasons},
        "reencoded_jpeg_html": {"tier": hr_tier, "reasons": hr_reasons},
        "data_uri_html": {"tier": hd_tier, "reasons": hd_reasons},
        "docx": {"tier": dx_tier, "reasons": dx_reasons},
    }
    checks["contradictory_lamp_legitimate_reuse_zero_false_positives"] = {
        "pass": rc_lg == 0 and lg_tier == "deterministic" and not has_conflict_reason(lg_reasons),
        "tier": lg_tier,
        "reasons": lg_reasons,
    }

    # Library import -> Markdown, audible text export, and search
    html_lib = make_sub_lib("lib_html", "fast")
    rc_hl, _, err_hl, _ = run_cmd([
        librarian, "--library", str(html_lib), "clean",
        str(specimens / "html_suite/blind_status_exact.html"),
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
            rc_hl in (0, 2)
            and rc_ht == 0
            and "Status, Failed." in lib_txt
            and "Status, Operational." in lib_txt
            and "Ignored" not in lib_txt
            and len(search_hits) >= 1
        ),
        "rc_clean": rc_hl,
        "search_hits": len(search_hits),
        "audible_excerpt": lib_txt,
        "err": err_hl.strip()[:200],
    }

    # --- 5. TIFF suite: decoding, pixel reconstruction, exact OCR, hardened refusal, archival edge cases ---
    tiff_results: dict[str, Any] = {}
    core_tiffs = [
        "stripped_lzw",
        "tiled_lzw",
        "tiled_lzw_pred2",
        "tiled_lzw_corrupt",
        "half_row_fax",
        "stripped_deflate",
        "rot90_fax_tiled_lzw",
    ]
    for key in core_tiffs:
        t_out = out_dir / f"parse_tiff_{key}"
        t_out.mkdir()
        cmd = lib_cmd("parse", str(specimens / "tiff_suite" / f"{key}.tif"), "-o", str(t_out), "--json")
        if args.ocr and key != "tiled_lzw_corrupt":
            cmd.append("--ocr")
        rc_t, _, err_t, ms_t = run_cmd(cmd)
        entry: dict[str, Any] = {"rc": rc_t, "elapsed_ms": round(ms_t, 1)}
        if key == "tiled_lzw_corrupt":
            entry["refusal"] = score_controlled_refusal(rc_t, err_t, t_out)
        elif rc_t == 0:
            lay = json.loads((t_out / f"{key}.layout.json").read_text(encoding="utf-8"))
            md = (t_out / f"{key}.md").read_text(encoding="utf-8")
            page0 = lay["document"]["pages"][0]
            entry["page_size_pt"] = [round(page0["width"], 1), round(page0["height"], 1)]
            entry["aspect_h_over_w"] = round(page0["height"] / max(page0["width"], 1.0), 3)
            if args.ocr:
                allow_fax_space = key in ("half_row_fax", "rot90_fax_tiled_lzw")
                entry["ocr_exam"] = score_structured_ocr(md, allow_fax_alpha_space=allow_fax_space)
                entry["markdown"] = md.strip()
        else:
            entry["error"] = err_t.strip()[:240]
        tiff_results[key] = entry

    # Pixel reconstruction check via archival extraction on tiled LZW & archival edge cases
    pixel_cases = [
        ("tiled_lzw", "reference_page.png", 0.0),
        ("tiled_lzw_pred2", "reference_page.png", 0.0),
        ("mm_16bit_tiled_lzw_pred2", "archival_pattern_ref.png", 1.0),
        ("planar_rgb_tiled_lzw", "archival_pattern_ref.png", 0.0),
        ("bilevel_whitezero_tiled_lzw", "bilevel_ref.png", 0.0),
        ("palette8_tiled_lzw", "palette8_ref.png", 0.0),
    ]
    pixel_recon: dict[str, Any] = {}
    for key, ref_name, max_mae in pixel_cases:
        sub = make_sub_lib(f"lib_tiff_{key}", "archival")
        rc_p, _, err_p, _ = run_cmd([
            librarian, "--library", str(sub), "clean",
            str(specimens / "tiff_suite" / f"{key}.tif"),
            "--extract-only", "--create-output", "-o", str(out_dir / f"arch_tiff_{key}"),
        ])
        assets = sorted((sub / "assets").glob("*.png")) if (sub / "assets").exists() else []
        if rc_p in (0, 2) and len(assets) == 1:
            parity = compare_image_parity(specimens / "tiff_suite" / ref_name, assets[0])
            pixel_recon[key] = {
                "pass": parity["same_size"] and parity["mae"] <= max_mae,
                "rc": rc_p,
                "parity": parity,
            }
        else:
            pixel_recon[key] = {"pass": False, "rc": rc_p, "assets": len(assets), "err": err_p.strip()[:200]}

    checks["tiff_tiled_lzw_pixel_exact_and_ocr"] = {
        "pass": (
            tiff_results["tiled_lzw"]["rc"] == 0
            and tiff_results["tiled_lzw_pred2"]["rc"] == 0
            and pixel_recon["tiled_lzw"]["pass"]
            and pixel_recon["tiled_lzw_pred2"]["pass"]
            and (not args.ocr or (
                tiff_results["tiled_lzw"].get("ocr_exam", {}).get("pass")
                and tiff_results["tiled_lzw_pred2"].get("ocr_exam", {}).get("pass")
            ))
        ),
        "tiled_lzw": tiff_results["tiled_lzw"],
        "tiled_lzw_pred2": tiff_results["tiled_lzw_pred2"],
        "pixel_recon": {k: pixel_recon[k] for k in ("tiled_lzw", "tiled_lzw_pred2")},
    }
    checks["tiff_archival_variants_pixel_exact"] = {
        "pass": all(
            pixel_recon[k]["pass"]
            for k in ("mm_16bit_tiled_lzw_pred2", "planar_rgb_tiled_lzw", "bilevel_whitezero_tiled_lzw", "palette8_tiled_lzw")
        ),
        "variants": {
            k: pixel_recon[k]
            for k in ("mm_16bit_tiled_lzw_pred2", "planar_rgb_tiled_lzw", "bilevel_whitezero_tiled_lzw", "palette8_tiled_lzw")
        },
    }
    checks["tiff_corrupt_controlled_refusal"] = {
        "pass": tiff_results["tiled_lzw_corrupt"]["refusal"]["pass"],
        "detail": tiff_results["tiled_lzw_corrupt"]["refusal"],
    }
    fax_ratio = tiff_results["half_row_fax"].get("aspect_h_over_w", 0.0)
    rot_fax_ratio = tiff_results["rot90_fax_tiled_lzw"].get("aspect_h_over_w", 0.0)
    checks["tiff_fax_aspect_and_exact_field_ocr"] = {
        "pass": (
            tiff_results["half_row_fax"]["rc"] == 0
            and 0.60 <= fax_ratio <= 0.78
            and tiff_results["rot90_fax_tiled_lzw"]["rc"] == 0
            and 0.60 <= rot_fax_ratio <= 0.78
            and (not args.ocr or (
                tiff_results["half_row_fax"].get("ocr_exam", {}).get("pass")
                and tiff_results["rot90_fax_tiled_lzw"].get("ocr_exam", {}).get("pass")
            ))
        ),
        "half_row_fax": tiff_results["half_row_fax"],
        "rot90_fax_tiled_lzw": tiff_results["rot90_fax_tiled_lzw"],
        "control_deflate": tiff_results["stripped_deflate"],
        "control_stripped_lzw": tiff_results["stripped_lzw"],
    }

    rusage = resource.getrusage(resource.RUSAGE_CHILDREN)
    rss_kb = rusage.ru_maxrss // 1024 if sys.platform == "darwin" else rusage.ru_maxrss
    passed = sum(1 for c in checks.values() if c["pass"])
    report = {
        "schema": RUN_SCHEMA,
        "examiner_version": EXAMINER_VERSION,
        "librarian": librarian,
        "librarian_sha256": sha256_file(Path(librarian)),
        "manifest_sha256": sha256_file(specimens / "manifest.json"),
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
    print(f"Passed {passed}/{len(checks)} checks (Examiner v{EXAMINER_VERSION}) -> {report_path}")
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
        f"Baseline ({base.get('schema')}): {base['summary']['passed']}/{base['summary']['total']} "
        f"(peak child RSS {base['machine']['child_peak_rss_mb']} MB)"
    )
    print(
        f"Candidate ({cand.get('schema')}): {cand['summary']['passed']}/{cand['summary']['total']} "
        f"(peak child RSS {cand['machine']['child_peak_rss_mb']} MB)"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description="Librarian independent image & vision trial (Examiner v2)")
    sub = parser.add_subparsers(dest="command", required=True)

    p_gen = sub.add_parser("generate", help="Generate reproducible v2 specimens and manifest.json")
    p_gen.add_argument("--out", required=True, help="Output directory outside the repository")
    p_gen.set_defaults(func=cmd_generate)

    p_run = sub.add_parser("run", help="Run the v2 trial suite against a librarian binary")
    p_run.add_argument("--librarian", required=True, help="Path to librarian executable")
    p_run.add_argument("--library", required=True, help="Library directory with installed engines")
    p_run.add_argument("--specimens", required=True, help="Generated v2 specimens directory")
    p_run.add_argument("--out", required=True, help="New output directory for results.json")
    p_run.add_argument("--ocr", action="store_true", help="Enable local OCR on the TIFF suite")
    p_run.set_defaults(func=cmd_run)

    p_cmp = sub.add_parser("compare-runs", help="Compare baseline and candidate results.json")
    p_cmp.add_argument("baseline", help="Baseline results.json")
    p_cmp.add_argument("candidate", help="Candidate results.json")
    p_cmp.set_defaults(func=cmd_compare_runs)

    p_st = sub.add_parser("self-test", help="Verify the examiner rejects poisoned/adversarial inputs")
    p_st.set_defaults(func=cmd_self_test)

    args = parser.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()
