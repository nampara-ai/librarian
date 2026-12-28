#!/usr/bin/env python3
"""Generate synthetic PDF control fixtures for hierarchy and cross-reference evaluation.

Produces deterministic, self-contained PDFs with ground-truth `.ref.json` manifests
outside the repository (no raw external PDFs are committed to Git):
  01_insurance_twin_exclusions.pdf   - Twin commercial/personal Exclusions + Exhibit A reset
  02_short_caps_siblings.pdf         - Short all-caps siblings (SCOPE, LOSSES, LIMITS, ...)
  03_legal_articles_and_leadins.pdf  - ARTICLE I -> Section 1 -> A. with bold lead-ins
  04_one_level_circular.pdf          - Flat one-level administrative circular
  05_toc_and_appendix.pdf            - Printed ToC + numbered sections + Appendix A
  06_multiref_conflict_and_subclauses.pdf - Neighbor link, direct conflicting link, hyphenated scopes, § 4.2, nested sub-clauses
  07_roman_arabic_folios.pdf         - Six-page Roman (i, ii) + Arabic (1..4) folio control

Usage:
    python3 review/linnaeus/controls_gen.py --out /tmp/linnaeus_controls
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

try:
    from reportlab.lib.pagesizes import letter
    from reportlab.lib.styles import ParagraphStyle, getSampleStyleSheet
    from reportlab.lib.units import inch
    from reportlab.pdfgen import canvas
    from reportlab.platypus import PageBreak, Paragraph, SimpleDocTemplate, Spacer

    W, H = letter
    _HAVE_REPORTLAB = True
except ModuleNotFoundError:
    ParagraphStyle = object  # type: ignore[assignment,misc]
    SimpleDocTemplate = object  # type: ignore[assignment,misc]
    W, H = 612.0, 792.0
    _HAVE_REPORTLAB = False


FILLER = (
    "Subject to all terms, conditions, limits of insurance, and endorsements forming part of this "
    "agreement, the insurer agrees to indemnify the named insured for direct physical loss or damage "
    "to covered property at the described premises caused by or resulting from any covered cause of "
    "loss occurring during the policy period. Written notice of any occurrence must be delivered "
    "promptly together with a signed proof of loss and supporting inventory schedules."
)


def make_styles() -> dict[str, ParagraphStyle]:
    base = getSampleStyleSheet()
    return {
        "title": ParagraphStyle("T", parent=base["Normal"], fontName="Helvetica-Bold", fontSize=18, leading=22, spaceBefore=0, spaceAfter=14, alignment=1),
        "h1": ParagraphStyle("H1", parent=base["Normal"], fontName="Helvetica-Bold", fontSize=14, leading=18, spaceBefore=14, spaceAfter=6),
        "h1_center": ParagraphStyle("H1C", parent=base["Normal"], fontName="Helvetica-Bold", fontSize=14, leading=18, spaceBefore=16, spaceAfter=8, alignment=1),
        "h2": ParagraphStyle("H2", parent=base["Normal"], fontName="Helvetica-Bold", fontSize=12, leading=15, spaceBefore=10, spaceAfter=4),
        "h3": ParagraphStyle("H3", parent=base["Normal"], fontName="Helvetica-Bold", fontSize=10.5, leading=13, spaceBefore=8, spaceAfter=3),
        "h3_indent": ParagraphStyle("H3I", parent=base["Normal"], fontName="Helvetica-Bold", fontSize=10.5, leading=13, leftIndent=18, spaceBefore=7, spaceAfter=3),
        "h_same": ParagraphStyle("HS", parent=base["Normal"], fontName="Helvetica-Bold", fontSize=11, leading=14, spaceBefore=10, spaceAfter=4),
        "h_same_i1": ParagraphStyle("HS1", parent=base["Normal"], fontName="Helvetica-Bold", fontSize=11, leading=14, leftIndent=20, spaceBefore=8, spaceAfter=3),
        "body": ParagraphStyle("B", parent=base["Normal"], fontName="Helvetica", fontSize=10, leading=13.5, spaceBefore=0, spaceAfter=6),
        "body_i1": ParagraphStyle("BI1", parent=base["Normal"], fontName="Helvetica", fontSize=10, leading=13.5, leftIndent=20, spaceBefore=0, spaceAfter=5),
        "toc": ParagraphStyle("TOC", parent=base["Normal"], fontName="Helvetica", fontSize=10, leading=14, spaceBefore=0, spaceAfter=2),
    }


class TrackedDocTemplate(SimpleDocTemplate):
    def __init__(self, filename: str, **kwargs):
        self.recorded: list[dict] = []
        super().__init__(filename, **kwargs)

    def afterFlowable(self, flowable) -> None:
        meta = getattr(flowable, "_truth_meta", None)
        if meta is not None:
            self.recorded.append(
                {
                    "id": meta["id"],
                    "depth": meta["depth"],
                    "parent_id": meta["parent_id"],
                    "title": meta["title"],
                    "page": self.page,
                }
            )


def make_heading(text: str, style: ParagraphStyle, meta: dict) -> Paragraph:
    p = Paragraph(text, style)
    p._truth_meta = meta
    return p


def finalize_truth(out_pdf: Path, recorded: list[dict], total_pages: int) -> None:
    for i, node in enumerate(recorded):
        path = []
        cur = node["parent_id"]
        while cur is not None and cur >= 0:
            path.append(recorded[cur]["title"])
            cur = recorded[cur]["parent_id"]
        node["path"] = list(reversed(path))
        end_page = total_pages
        for j in range(i + 1, len(recorded)):
            if recorded[j]["depth"] <= node["depth"]:
                end_page = max(node["page"], recorded[j]["page"] - 1)
                break
        node["start_page"] = node["page"]
        node["end_page"] = end_page
        if node["parent_id"] == -1:
            node["parent_id"] = None
    out_pdf.with_suffix(".ref.json").write_text(json.dumps(recorded, indent=2) + "\n")


def build_01_insurance_twin_exclusions(out_dir: Path, st: dict[str, ParagraphStyle]) -> None:
    pdf = out_dir / "01_insurance_twin_exclusions.pdf"
    story = [Paragraph("STANDARD MASTER PROPERTY INSURANCE POLICY", st["title"]), Spacer(1, 10)]
    nid = 0

    def add_h(title: str, depth: int, parent: int, style_key: str) -> int:
        nonlocal nid
        cur = nid
        nid += 1
        story.append(make_heading(title, st[style_key], {"id": cur, "depth": depth, "parent_id": parent, "title": title}))
        return cur

    cp = add_h("COMMERCIAL PROPERTY", 1, -1, "h1_center")
    cp_cov = add_h("A. COVERAGE", 2, cp, "h_same")
    add_h("1. Covered Buildings", 3, cp_cov, "h_same_i1")
    for k in range(12):
        story.append(Paragraph(f"Commercial building clause {k+1}. {FILLER} {FILLER}", st["body_i1"]))
    add_h("2. Business Equipment", 3, cp_cov, "h_same_i1")
    for k in range(12):
        story.append(Paragraph(f"Business equipment clause {k+1}. {FILLER} {FILLER}", st["body_i1"]))
    cp_exc = add_h("B. EXCLUSIONS", 2, cp, "h_same")
    add_h("1. Governmental Action", 3, cp_exc, "h_same_i1")
    story.append(Paragraph(f"Seizure or destruction of commercial property by governmental authority is excluded. See Section A.1 above and Exhibit A, Section 1. {FILLER}", st["body_i1"]))
    add_h("2. Utility Failure", 3, cp_exc, "h_same_i1")
    for k in range(18):
        story.append(Paragraph(f"Commercial utility exclusion paragraph {k+1}. {FILLER} {FILLER}", st["body_i1"]))
    add_h("C. CONDITIONS", 2, cp, "h_same")
    for k in range(16):
        story.append(Paragraph(f"Commercial policy condition {k+1}. {FILLER} {FILLER}", st["body"]))

    story.append(PageBreak())
    pp = add_h("PERSONAL PROPERTY", 1, -1, "h1_center")
    pp_cov = add_h("A. COVERAGE", 2, pp, "h_same")
    add_h("1. Household Contents", 3, pp_cov, "h_same_i1")
    for k in range(12):
        story.append(Paragraph(f"Household contents clause {k+1}. {FILLER} {FILLER}", st["body_i1"]))
    pp_exc = add_h("B. EXCLUSIONS", 2, pp, "h_same")
    add_h("1. Motor Vehicles", 3, pp_exc, "h_same_i1")
    story.append(Paragraph(f"Exception: Motorized wheelchairs and lawn tractors used solely to service the residence premises are covered notwithstanding this exclusion. Refer to Section C below and Exhibit B for scheduled exceptions. {FILLER}", st["body_i1"]))
    add_h("2. Unscheduled Jewelry", 3, pp_exc, "h_same_i1")
    for k in range(8):
        story.append(Paragraph(f"Personal jewelry exclusion paragraph {k+1}. {FILLER} {FILLER}", st["body_i1"]))
    add_h("C. CONDITIONS", 2, pp, "h_same")
    story.append(Paragraph(f"Personal property valuation follows actual cash value as defined under Exhibit A. {FILLER}", st["body"]))

    story.append(PageBreak())
    ex_a = add_h("EXHIBIT A — COMMERCIAL ENDORSEMENTS", 1, -1, "h1_center")
    ex_1 = add_h("1. Ordinance or Law Endorsement", 2, ex_a, "h2")
    story.append(Paragraph(f"This endorsement modifies COMMERCIAL PROPERTY Section B.1. {FILLER}", st["body"]))
    add_h("1.1 Demolition Cost Coverage", 3, ex_1, "h3")
    story.append(Paragraph(f"Demolition costs are reimbursed up to the scheduled sublimit. {FILLER}", st["body"]))
    add_h("2. Valuation Schedule", 2, ex_a, "h2")
    story.append(Paragraph(f"Replacement cost applies where elected in the Declarations. {FILLER}", st["body"]))

    doc = TrackedDocTemplate(str(pdf), pagesize=letter, leftMargin=0.9 * inch, rightMargin=0.9 * inch, topMargin=0.9 * inch, bottomMargin=0.9 * inch)
    doc.build(story)
    finalize_truth(pdf, doc.recorded, doc.page)


def build_02_short_caps_siblings(out_dir: Path, st: dict[str, ParagraphStyle]) -> None:
    pdf = out_dir / "02_short_caps_siblings.pdf"
    story = [Paragraph("STANDARD TERMS AND DEFINITIONS", st["title"])]
    nid = 0

    def add_h(title: str, depth: int, parent: int, style_key: str) -> int:
        nonlocal nid
        cur = nid
        nid += 1
        story.append(make_heading(title, st[style_key], {"id": cur, "depth": depth, "parent_id": parent, "title": title}))
        return cur

    for head in ["SCOPE", "DEFINITIONS", "LOSSES", "EXCLUSIONS", "LIMITS", "CLAIMS", "GENERAL CONDITIONS", "NOTES"]:
        p = add_h(head, 1, -1, "h1")
        story.append(Paragraph(f"Provisions governing {head.lower()}. {FILLER}", st["body"]))
        add_h("Exceptions", 2, p, "h2")
        story.append(Paragraph(f"Exceptions applicable solely to {head.lower()}. {FILLER}", st["body"]))

    doc = TrackedDocTemplate(str(pdf), pagesize=letter)
    doc.build(story)
    finalize_truth(pdf, doc.recorded, doc.page)


def build_03_legal_articles_and_leadins(out_dir: Path, st: dict[str, ParagraphStyle]) -> None:
    pdf = out_dir / "03_legal_articles_and_leadins.pdf"
    story = [Paragraph("MASTER SERVICES AGREEMENT", st["title"])]
    nid = 0

    def add_h(title: str, depth: int, parent: int, style_key: str) -> int:
        nonlocal nid
        cur = nid
        nid += 1
        story.append(make_heading(title, st[style_key], {"id": cur, "depth": depth, "parent_id": parent, "title": title}))
        return cur

    for roman, art_name in [("I", "SERVICES AND DELIVERABLES"), ("II", "FEES AND PAYMENT"), ("III", "CONFIDENTIALITY")]:
        a = add_h(f"ARTICLE {roman}. {art_name}", 1, -1, "h1")
        for snum, sname in [(1, "General Obligations"), (2, "Exceptions and Remedies")]:
            s = add_h(f"Section {snum}. {sname}", 2, a, "h2")
            story.append(Paragraph(f"<b>Notice Requirement.</b> Any claim under Article {roman}, Section {snum} must be submitted in writing within thirty days. {FILLER}", st["body"]))
            for let, lname in [("A", "Primary Standard"), ("B", "Secondary Standard")]:
                add_h(f"{let}. {lname}", 3, s, "h3_indent")
                story.append(Paragraph(f"Detailed standard for {art_name} / {sname} / {lname}. {FILLER}", st["body_i1"]))

    doc = TrackedDocTemplate(str(pdf), pagesize=letter)
    doc.build(story)
    finalize_truth(pdf, doc.recorded, doc.page)


def build_04_one_level_circular(out_dir: Path, st: dict[str, ParagraphStyle]) -> None:
    pdf = out_dir / "04_one_level_circular.pdf"
    story = [Paragraph("ADMINISTRATIVE CIRCULAR NO. 2026-14", st["title"])]
    nid = 0
    for title in ["Purpose", "Effective Date", "Affected Divisions", "Reporting Procedure", "Record Retention", "Contacts"]:
        story.append(make_heading(title, st["h2"], {"id": nid, "depth": 1, "parent_id": -1, "title": title}))
        nid += 1
        story.append(Paragraph(f"Directive regarding {title.lower()}. {FILLER}", st["body"]))
    doc = TrackedDocTemplate(str(pdf), pagesize=letter)
    doc.build(story)
    finalize_truth(pdf, doc.recorded, doc.page)


def build_05_toc_and_appendix(out_dir: Path, st: dict[str, ParagraphStyle]) -> None:
    pdf = out_dir / "05_toc_and_appendix.pdf"
    story = [
        Paragraph("TECHNICAL OPERATIONS MANUAL", st["title"]),
        Paragraph("Table of Contents", st["h1"]),
        Paragraph("1. System Overview ....................................................... 2", st["toc"]),
        Paragraph("    1.1 Architecture ..................................................... 2", st["toc"]),
        Paragraph("    1.2 Power Subsystem .................................................. 3", st["toc"]),
        Paragraph("2. Maintenance Schedule .................................................. 4", st["toc"]),
        Paragraph("    2.1 Daily Checks ..................................................... 4", st["toc"]),
        Paragraph("Appendix A. Diagnostic Codes ............................................. 5", st["toc"]),
        PageBreak(),
    ]
    nid = 0

    def add_h(title: str, depth: int, parent: int, style_key: str) -> int:
        nonlocal nid
        cur = nid
        nid += 1
        story.append(make_heading(title, st[style_key], {"id": cur, "depth": depth, "parent_id": parent, "title": title}))
        return cur

    c1 = add_h("1. System Overview", 1, -1, "h1")
    story.append(Paragraph(FILLER, st["body"]))
    c11 = add_h("1.1 Architecture", 2, c1, "h2")
    story.append(Paragraph(f"See Table 1 and Section 2.1 for routine inspection intervals. {FILLER}", st["body"]))
    add_h("1.1.1 Primary Bus", 3, c11, "h3")
    story.append(Paragraph(FILLER, st["body"]))
    story.append(PageBreak())
    add_h("1.2 Power Distribution Subsystem", 2, c1, "h2")
    story.append(Paragraph(f"Refer to Appendix A, Section A.1 for fault codes. {FILLER}", st["body"]))
    story.append(PageBreak())
    c2 = add_h("2. Maintenance Schedule", 1, -1, "h1")
    story.append(Paragraph(FILLER, st["body"]))
    add_h("2.1 Daily Checks", 2, c2, "h2")
    story.append(Paragraph(FILLER, st["body"]))
    story.append(PageBreak())
    app = add_h("Appendix A. Diagnostic Codes", 1, -1, "h1")
    story.append(Paragraph(FILLER, st["body"]))
    add_h("A.1 Critical Faults", 2, app, "h2")
    story.append(Paragraph(FILLER, st["body"]))
    add_h("A.2 Warning Codes", 2, app, "h2")
    story.append(Paragraph(FILLER, st["body"]))

    doc = TrackedDocTemplate(str(pdf), pagesize=letter)
    doc.build(story)
    finalize_truth(pdf, doc.recorded, doc.page)


def build_06_multiref_conflict_and_subclauses(out_dir: Path) -> dict:
    pdf_path = out_dir / "06_multiref_conflict_and_subclauses.pdf"
    c = canvas.Canvas(str(pdf_path), pagesize=letter)
    c.setTitle("Multi-Reference Conflict and Sub-Clause Control")

    c.bookmarkPage("p1")
    c.addOutlineEntry("Exhibit A", "p1", level=0)
    c.setFont("Helvetica-Bold", 15)
    c.drawString(54, H - 64, "Exhibit A")

    c.setFont("Helvetica", 10)
    y1 = H - 96
    line1 = "See Section 1. Compare Exhibit B. Also review Section 1 of Exhibit A for limits."
    c.drawString(54, y1, line1)
    x_exb = 54 + c.stringWidth("See Section 1. Compare ", "Helvetica", 10)
    w_exb = c.stringWidth("Exhibit B", "Helvetica", 10)
    c.linkRect("", "p4", (x_exb, y1 - 2, x_exb + w_exb, y1 + 11), relative=0, thickness=0)

    x_conf = 54 + c.stringWidth("See Section 1. Compare Exhibit B. Also review ", "Helvetica", 10)
    w_conf = c.stringWidth("Section 1 of Exhibit A", "Helvetica", 10)
    c.linkRect("", "p4", (x_conf, y1 - 2, x_conf + w_conf, y1 + 11), relative=0, thickness=0)

    y2 = H - 132
    c.drawString(54, y2, "Additional terms appear in Section 1 of Exhibit A-1, Exhibit A-1, Section 1,")
    c.drawString(54, y2 - 14, "Section 3.2 of Schedule B-12, Section 1 of Exhibit A-2, § 4.2, Rule 12(b)(6),")
    c.drawString(54, y2 - 28, "and Section 2.1(a)(3).")

    c.bookmarkPage("p1_s1", fit="XYZ", top=H - 190)
    c.addOutlineEntry("Section 1. Coverage", "p1_s1", level=1)
    c.setFont("Helvetica-Bold", 12)
    c.drawString(54, H - 196, "Section 1. Coverage")
    c.setFont("Helvetica", 10)
    c.drawString(54, H - 216, "Covered property includes scheduled equipment and buildings.")

    c.bookmarkPage("p1_s21", fit="XYZ", top=H - 250)
    c.addOutlineEntry("Section 2.1. Procedures", "p1_s21", level=1)
    c.setFont("Helvetica-Bold", 12)
    c.drawString(54, H - 256, "Section 2.1. Procedures")

    c.bookmarkPage("p1_s21a", fit="XYZ", top=H - 280)
    c.addOutlineEntry("(a) Filing", "p1_s21a", level=2)
    c.setFont("Helvetica-Bold", 11)
    c.drawString(72, H - 286, "(a) Filing")

    c.bookmarkPage("p1_s21a1", fit="XYZ", top=H - 310)
    c.addOutlineEntry("(1) Notice", "p1_s21a1", level=3)
    c.setFont("Helvetica-Bold", 10.5)
    c.drawString(90, H - 316, "(1) Notice")
    c.setFont("Helvetica", 10)
    c.drawString(90, H - 332, "Written notice is due within ten days.")

    c.bookmarkPage("p1_s21a3", fit="XYZ", top=H - 355)
    c.addOutlineEntry("(3) Timing", "p1_s21a3", level=3)
    c.setFont("Helvetica-Bold", 10.5)
    c.drawString(90, H - 361, "(3) Timing")
    c.setFont("Helvetica", 10)
    c.drawString(90, H - 377, "Deadlines are computed in calendar days.")

    c.bookmarkPage("p1_s42", fit="XYZ", top=H - 410)
    c.addOutlineEntry("§ 4.2 Limitation of Liability", "p1_s42", level=1)
    c.setFont("Helvetica-Bold", 12)
    c.drawString(54, H - 416, "§ 4.2 Limitation of Liability")
    c.setFont("Helvetica", 10)
    c.drawString(54, H - 434, "Total liability shall not exceed the annual fee.")

    c.bookmarkPage("p1_r12", fit="XYZ", top=H - 465)
    c.addOutlineEntry("Rule 12. Defenses and Objections", "p1_r12", level=1)
    c.setFont("Helvetica-Bold", 12)
    c.drawString(54, H - 471, "Rule 12. Defenses and Objections")
    c.setFont("Helvetica", 10)
    c.drawString(54, H - 489, "Defenses including failure to state a claim must be asserted before pleading.")
    c.showPage()

    c.bookmarkPage("p2")
    c.addOutlineEntry("Exhibit A-1", "p2", level=0)
    c.setFont("Helvetica-Bold", 15)
    c.drawString(54, H - 64, "Exhibit A-1")
    c.bookmarkPage("p2_s1", fit="XYZ", top=H - 100)
    c.addOutlineEntry("Section 1. Exclusions", "p2_s1", level=1)
    c.setFont("Helvetica-Bold", 12)
    c.drawString(54, H - 106, "Section 1. Exclusions")
    c.setFont("Helvetica", 10)
    c.drawString(54, H - 126, "Flood and earth movement are excluded under Exhibit A-1.")
    c.showPage()

    c.bookmarkPage("p3")
    c.addOutlineEntry("Schedule B-12", "p3", level=0)
    c.setFont("Helvetica-Bold", 15)
    c.drawString(54, H - 64, "Schedule B-12")
    c.bookmarkPage("p3_s32", fit="XYZ", top=H - 100)
    c.addOutlineEntry("Section 3.2. Fees", "p3_s32", level=1)
    c.setFont("Helvetica-Bold", 12)
    c.drawString(54, H - 106, "Section 3.2. Fees")
    c.setFont("Helvetica", 10)
    c.drawString(54, H - 126, "Quarterly servicing fees are billed in arrears.")
    c.showPage()

    c.bookmarkPage("p4")
    c.addOutlineEntry("Exhibit B", "p4", level=0)
    c.setFont("Helvetica-Bold", 15)
    c.drawString(54, H - 64, "Exhibit B")
    c.bookmarkPage("p4_s1", fit="XYZ", top=H - 100)
    c.addOutlineEntry("Section 1. Alternate Terms", "p4_s1", level=1)
    c.setFont("Helvetica-Bold", 12)
    c.drawString(54, H - 106, "Section 1. Alternate Terms")
    c.setFont("Helvetica", 10)
    c.drawString(54, H - 126, "Alternate coverage endorsements apply only when scheduled.")
    c.showPage()
    c.save()

    return {
        "file": pdf_path.name,
        "checks": [
            {"mention": "Section 1", "status": "resolved", "target": "Section 1. Coverage", "page": 1, "link_conflict": False},
            {"mention": "Exhibit B", "status": "resolved", "target": "Exhibit B", "page": 4},
            {"mention": "Section 1 of Exhibit A", "status": "ambiguous", "link_conflict": True, "expected_pages": [1, 4]},
            {"mention": "Section 1 of Exhibit A-1", "status": "resolved", "target": "Section 1. Exclusions", "page": 2},
            {"mention": "Exhibit A-1, Section 1", "status": "resolved", "target": "Section 1. Exclusions", "page": 2},
            {"mention": "Section 3.2 of Schedule B-12", "status": "resolved", "target": "Section 3.2. Fees", "page": 3},
            {"mention": "Section 1 of Exhibit A-2", "status": "missing"},
            {"mention": "§ 4.2", "status": "resolved", "target": "§ 4.2 Limitation of Liability", "page": 1},
            {"mention": "Rule 12(b)(6)", "status": "resolved", "target": "Rule 12. Defenses and Objections", "page": 1, "parent_only": True, "requested_subclause": "(b)(6)"},
            {"mention": "Section 2.1(a)(3)", "status": "resolved", "target": "(3) Timing", "page": 1, "parent_only": False},
        ],
    }


def build_07_roman_arabic_folios(out_dir: Path) -> dict:
    pdf_path = out_dir / "07_roman_arabic_folios.pdf"
    c = canvas.Canvas(str(pdf_path), pagesize=letter)
    c.setTitle("Roman and Arabic Folio Control")

    pages = [
        ("i", "Foreword", "This manual describes policy terms and operating rules."),
        ("ii", "Preface", "Front matter carries lower-case Roman folios i and ii."),
        ("1", "A. COVERAGE", "Property covered under this form is listed in the declarations."),
        ("2", "B. EXCLUSIONS", "Losses caused by excluded perils are not covered."),
        ("3", "C. CONDITIONS", "See page 2 for exclusions and verify all notice deadlines."),
        ("4", "D. LIMITS", "The most we will pay is the applicable Limit of Insurance."),
    ]
    for idx, (folio, heading, body) in enumerate(pages, start=1):
        bm = f"p{idx}"
        c.bookmarkPage(bm)
        c.addOutlineEntry(heading, bm, level=0)
        c.setFont("Helvetica-Bold", 14)
        c.drawString(54, H - 72, heading)
        c.setFont("Helvetica", 10)
        c.drawString(54, H - 104, body)
        c.setFont("Helvetica", 9)
        c.drawCentredString(W / 2.0, 36, folio)
        c.showPage()
    c.save()

    return {
        "file": pdf_path.name,
        "checks": [
            {"mention_suffix": "page 2", "status": "resolved", "page": 4, "printed_folio": "2"},
        ],
    }


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--out", type=Path, required=True, help="Output directory for generated PDFs")
    args = ap.parse_args()
    if not _HAVE_REPORTLAB:
        sys.exit("controls_gen.py requires reportlab (install with: pip install reportlab)")
    args.out.mkdir(parents=True, exist_ok=True)
    st = make_styles()

    build_01_insurance_twin_exclusions(args.out, st)
    build_02_short_caps_siblings(args.out, st)
    build_03_legal_articles_and_leadins(args.out, st)
    build_04_one_level_circular(args.out, st)
    build_05_toc_and_appendix(args.out, st)
    c6 = build_06_multiref_conflict_and_subclauses(args.out)
    c7 = build_07_roman_arabic_folios(args.out)
    (args.out / "reference_controls_manifest.json").write_text(
        json.dumps({"controls": [c6, c7]}, indent=2) + "\n"
    )
    print(f"Generated 7 control PDFs in {args.out}")


if __name__ == "__main__":
    main()
