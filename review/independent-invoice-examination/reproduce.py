#!/usr/bin/env python3
"""Independent reproduction and controlled-experiment harness for Librarian's
experimental electronic invoice reader (branch claude/sleepy-galileo-wvmojh,
commit 88d77a90afdce11dde00d88adce8de16fc4ac456).

Downloads the publicly disclosed municipal invoice PDF into a temporary
directory outside Git, verifies cryptographic digests, runs the compiled
`librarian` binary on the unmodified document and on controlled PDF/XML
variations, and prints a redacted structural summary of measured outcomes.

Requirements:
  - Python 3.10+
  - `qpdf` and `fix-qdf` (poppler/qpdf tools)
  - `pdfdetach` (optional; falls back to direct QDF stream extraction)
  - Compiled `librarian` binary at revision 88d77a90afdce11dde00d88adce8de16fc4ac456
  - PDFium shared library (`libpdfium.so` / `libpdfium.dylib` / `pdfium.dll`)
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
import tempfile
import urllib.request
from pathlib import Path
from typing import Callable

SOURCE_URL = (
    "https://madada.fr/request/services_meteorologiques_pour_la_3/"
    "response/17836/attach/11/2025%20juillet%20FACTURE.pdf"
)
EXPECTED_PDF_SHA256 = (
    "2289750c2a9ffadc9d388a17fcb71288cf4cda528693292400559dd146df98aa"
)
EXPECTED_AF0_LOGBACK_SHA256 = (
    "98a95562cec2d4d289e58fe7ab45c046f643082243c11fbc9ed776099e367c46"
)
EXPECTED_AF1_FACTURX_SHA256 = (
    "30dd76b55e41997e5d32de12009e60257dab385007022fc2ccc8aed625d101ed"
)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def ensure_pdf(pdf_arg: Path | None, workdir: Path) -> Path:
    if pdf_arg is not None:
        pdf_path = pdf_arg.resolve()
    else:
        pdf_path = workdir / "invoice.pdf"
        urllib.request.urlretrieve(SOURCE_URL, pdf_path)
    digest = sha256_bytes(pdf_path.read_bytes())
    if digest != EXPECTED_PDF_SHA256:
        raise RuntimeError(
            f"PDF SHA-256 mismatch: got {digest}, expected {EXPECTED_PDF_SHA256}"
        )
    return pdf_path


def extract_qdf_objects(qdf: bytes) -> dict[int, bytes]:
    return {
        int(m.group(1)): m.group(2)
        for m in re.finditer(rb"\n(\d+) 0 obj\n(.*?)\nendobj", qdf, re.S)
    }


def extract_stream(obj_body: bytes) -> bytes:
    # QDF writes `stream\n<bytes>\nendstream` or `\r\n`.
    m = re.search(rb"stream\r?\n(.*?)\r?\nendstream", obj_body, re.S)
    if not m:
        raise RuntimeError("No stream found in PDF object")
    return m.group(1)


def inspect_embedded_streams(qdf: bytes) -> dict[str, object]:
    objs = extract_qdf_objects(qdf)
    af0_len = int(objs[22].strip())
    af1_len = int(objs[24].strip())

    def exact_stream(obj_num: int, length: int) -> bytes:
        body = objs[obj_num]
        start = body.index(b"stream\n") + len(b"stream\n")
        return body[start : start + length]

    af0_bytes = exact_stream(21, af0_len)
    af1_bytes = exact_stream(23, af1_len)
    af0_hash = sha256_bytes(af0_bytes)
    af1_hash = sha256_bytes(af1_bytes)
    if af0_hash != EXPECTED_AF0_LOGBACK_SHA256:
        raise RuntimeError(f"/AF[0] SHA-256 mismatch: {af0_hash}")
    if af1_hash != EXPECTED_AF1_FACTURX_SHA256:
        raise RuntimeError(f"/AF[1] SHA-256 mismatch: {af1_hash}")

    return {
        "af_catalog_entries": 2,
        "embedded_files_entries": 1,
        "af0_bytes": af0_len,
        "af0_sha256": af0_hash,
        "af0_root_tag": re.search(rb"<(\w+)[\s>]", af0_bytes).group(1).decode(),
        "af1_bytes": af1_len,
        "af1_sha256": af1_hash,
        "af1_root_tag": re.search(rb"<([\w:]+)[\s>]", af1_bytes.split(b"?>", 1)[1])
        .group(1)
        .decode(),
        "facturx_xml": af1_bytes,
    }


def build_variant(base_qdf: bytes, workdir: Path, name: str, fn: Callable[[bytes], bytes]) -> Path:
    modified = fn(base_qdf)
    if modified == base_qdf:
        raise RuntimeError(f"Variant {name!r} transform produced no byte change")
    raw_qdf = workdir / f"{name}.qdf"
    raw_qdf.write_bytes(modified)
    fixed_pdf = workdir / f"{name}.pdf"
    fixed_pdf.write_bytes(subprocess.check_output(["fix-qdf", str(raw_qdf)]))
    return fixed_pdf


def run_librarian(
    librarian_bin: Path,
    pdfium_lib: Path,
    source_path: Path,
    out_dir: Path,
    extra_args: list[str] | None = None,
) -> tuple[int, str, str, dict]:
    out_dir.mkdir(parents=True, exist_ok=True)
    cmd = [
        str(librarian_bin),
        "--json",
        "parse",
        str(source_path),
        "-o",
        str(out_dir),
        "--words",
        "--replace",
    ]
    if source_path.suffix.lower() == ".pdf":
        cmd.extend(["--pdfium", str(pdfium_lib)])
    if extra_args:
        cmd.extend(extra_args)
    res = subprocess.run(cmd, capture_output=True, text=True)
    if res.returncode != 0:
        raise RuntimeError(
            f"librarian failed ({res.returncode}): {res.stderr}\nstdout: {res.stdout}"
        )
    layout_path = out_dir / f"{source_path.stem}.layout.json"
    return res.returncode, res.stdout.strip(), res.stderr.strip(), json.loads(layout_path.read_text())


def words_in_bbox(words: list[dict], bbox: dict | None, tol: float = 0.5) -> list[dict]:
    if not bbox:
        return []
    x0, y0 = bbox["x"], bbox["y"]
    x1, y1 = x0 + bbox["w"], y0 + bbox["h"]
    return [
        w
        for w in words
        if w["bbox"]["x"] + w["bbox"]["w"] >= x0 - tol
        and w["bbox"]["x"] <= x1 + tol
        and w["bbox"]["y"] + w["bbox"]["h"] >= y0 - tol
        and w["bbox"]["y"] <= y1 + tol
    ]


def extract_mcid_block(qdf: bytes, mcid: int) -> bytes:
    pat = re.compile(
        rf"/P\s*<</MCID\s+{mcid}>>\s*BDC(.*?)EMC".encode("latin1"), re.S
    )
    m = pat.search(qdf)
    if not m:
        raise RuntimeError(f"MCID {mcid} not found in QDF")
    return m.group(0)


def extract_tm_tj(block: bytes) -> tuple[bytes, bytes, bytes]:
    m = re.search(
        rb"(1 0 0 1 ([\d.\-]+) ([\d.\-]+) Tm\r?\n0 g\r?\n0 G\r?\n)(\[.*?\] TJ)",
        block,
        re.S,
    )
    if not m:
        raise RuntimeError(f"Tm/TJ pattern not found in block: {block[:120]!r}")
    return m.group(0), m.group(1), m.group(4)


def replace_first_xml_tag(qdf: bytes, parent_tag: str, leaf_tag: str, new_val: str) -> bytes:
    pat = re.compile(
        rf"(<[\w:]*{parent_tag}>.*?<[\w:]*{leaf_tag}>)([^<]+)(</[\w:]*{leaf_tag}>)".encode(),
        re.S,
    )
    out, count = pat.subn(rb"\g<1>" + new_val.encode() + rb"\g<3>", qdf, count=1)
    if count != 1:
        raise RuntimeError(f"Expected 1 replacement for {parent_tag}/{leaf_tag}, got {count}")
    return out


def summarize_case(
    name: str, layout: dict, show_raw: bool = False
) -> dict[str, object]:
    doc = layout["document"]
    inv = doc.get("invoice")
    words = layout["pages"][0]["words"] if layout.get("pages") else []
    routing = doc.get("routing", [])
    tables = [e for e in doc.get("elements", []) if e.get("role") == "table"]

    def y_of(field: dict | None) -> float | None:
        if field and field.get("bbox"):
            return round(field["bbox"]["y"], 2)
        return None

    def redacted_diffs(diffs: list[str] | None) -> list[str]:
        if not diffs:
            return []
        if show_raw:
            return diffs
        out = []
        for d in diffs:
            # Redact invoice-specific tokens while preserving finding structure
            if inv and inv.get("number", {}).get("value"):
                d = d.replace(inv["number"]["value"], "<INVOICE_NUMBER>")
            for k in ("net", "tax", "gross", "payable"):
                v = inv.get("totals", {}).get(k, {}).get("value") if inv else None
                if v and v not in ("380", "381", "1900"):
                    d = re.sub(rf"\b{re.escape(v)}\b", f"<XML_{k.upper()}>", d)
            d = re.sub(
                r"\b(?!380,00\b|381,00\b)\d[\d\s\u00a0]*,\d{2}\b",
                "<PRINTED_AMOUNT>",
                d,
            )
            d = re.sub(
                r"\b(?!380\b|381\b|1900\b)\d+\.\d{2}\b",
                "<COMPUTED_AMOUNT>",
                d,
            )
            out.append(d)
        return out

    result: dict[str, object] = {
        "case": name,
        "routing_tier": routing[0]["tier"] if routing else None,
        "routing_reason_count": len(routing[0]["reasons"]) if routing else 0,
        "has_invoice": inv is not None,
    }
    if inv is not None:
        totals = inv.get("totals", {})
        issued_words = words_in_bbox(words, inv.get("issued", {}).get("bbox"))
        result.update(
            {
                "differences_count": len(inv.get("differences") or []),
                "differences": redacted_diffs(inv.get("differences")),
                "number_grounded": inv.get("number", {}).get("page") is not None,
                "issued_grounded": inv.get("issued", {}).get("page") is not None,
                "issued_y": y_of(inv.get("issued")),
                "issued_word_count": len(issued_words),
                "due_grounded": inv.get("due", {}).get("page") is not None,
                "seller_name_grounded": inv.get("seller", {}).get("name", {}).get("page") is not None,
                "buyer_name_grounded": inv.get("buyer", {}).get("name", {}).get("page") is not None,
                "totals_y": {
                    k: y_of(totals.get(k)) for k in ("net", "tax", "gross", "payable")
                },
            }
        )
        if show_raw:
            result["issued_words_raw"] = " ".join(w["text"] for w in issued_words)
    if len(tables) >= 2:
        t2 = tables[1]
        row0_headers = [c.get("header", False) for c in t2["cells"] if c["row"] == 0]
        row1_last = [c for c in t2["cells"] if c["row"] == 1 and c["col"] == t2["cols"] - 1]
        result["table2"] = {
            "rows": t2["rows"],
            "cols": t2["cols"],
            "row0_all_header": all(row0_headers) and bool(row0_headers),
            "row1_amount_rowspan": row1_last[0].get("rowspan", 1) if row1_last else None,
            "amounts_summary": layout["summary"]["amounts"],
        }
    return result


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Reproduce independent examination of Librarian invoice reader."
    )
    parser.add_argument("--librarian", type=Path, required=True, help="Path to compiled librarian binary")
    parser.add_argument("--pdfium", type=Path, required=True, help="Path to libpdfium shared library")
    parser.add_argument("--pdf", type=Path, default=None, help="Optional local copy of the source PDF")
    parser.add_argument("--show-raw", action="store_true", help="Include raw invoice strings in stdout (never commit output)")
    parser.add_argument("--json", action="store_true", help="Emit JSON report")
    args = parser.parse_args()

    with tempfile.TemporaryDirectory(prefix="librarian_invoice_exam_") as tmp:
        workdir = Path(tmp)
        pdf_path = ensure_pdf(args.pdf, workdir)
        qdf_path = workdir / "base.qdf"
        subprocess.run(
            ["qpdf", "--qdf", "--object-streams=disable", str(pdf_path), str(qdf_path)],
            check=True,
        )
        base_qdf = qdf_path.read_bytes()
        embed_info = inspect_embedded_streams(base_qdf)

        # Save detached Factur-X XML for standalone test
        xml_path = workdir / "factur-x.xml"
        xml_path.write_bytes(embed_info["facturx_xml"])

        # Extract dynamic blocks from base QDF without hardcoding sensitive strings
        b_net = extract_mcid_block(base_qdf, 28)   # Total net HT cell
        b_tax = extract_mcid_block(base_qdf, 30)   # TVA 20% cell
        b_ttc = extract_mcid_block(base_qdf, 33)   # Total TTC cell
        b_unit = extract_mcid_block(base_qdf, 23)  # Line 1 Unit Price HT cell
        b_per = extract_mcid_block(base_qdf, 15)   # Service period block

        net_full, net_tm, net_tj = extract_tm_tj(b_net)
        tax_full, tax_tm, tax_tj = extract_tm_tj(b_tax)
        ttc_full, ttc_tm, ttc_tj = extract_tm_tj(b_ttc)

        # Extract y coordinates from Tm operators for swapping/positioning
        tax_y = re.search(rb"1 0 0 1 [\d.\-]+ ([\d.\-]+) Tm", tax_tm).group(1)
        ttc_y = re.search(rb"1 0 0 1 [\d.\-]+ ([\d.\-]+) Tm", ttc_tm).group(1)
        net_y = re.search(rb"1 0 0 1 [\d.\-]+ ([\d.\-]+) Tm", net_tm).group(1)
        tax_x = re.search(rb"1 0 0 1 ([\d.\-]+) [\d.\-]+ Tm", tax_tm).group(1)
        ttc_x = re.search(rb"1 0 0 1 ([\d.\-]+) [\d.\-]+ Tm", ttc_tm).group(1)

        # Build Font /F7 CID hex helper dynamically from ToUnicode (obj 96):
        # <0003>=' ', <000f>=',', <0013>='0', <0014>='1', <0016>='3', <0018>='5', <001b>='8', <00bc>='€'
        f7_380 = b"[<0016001b>-4<0013000f00130013>-4<000300bc>] TJ"
        f7_381 = b"[<0016001b>-4<0014000f00130013>-4<000300bc>] TJ"
        f7_8500_int = b"[<001b0003001800130013000300bc>] TJ"
        # Replace first thousands digit+hundreds digit in TTC to a distinct amount using existing glyphs
        ttc_tampered_tj = ttc_tj.replace(b"001b0013", b"0018001b", 1)

        results = []

        # 0. Baseline runs
        _, _, _, lay_default = run_librarian(
            args.librarian, args.pdfium, pdf_path, workdir / "out_0_default", ["--ocr=off"]
        )
        results.append(summarize_case("0_baseline_ocr_off", lay_default, args.show_raw))

        _, out_auto, _, lay_auto = run_librarian(
            args.librarian, args.pdfium, pdf_path, workdir / "out_0_auto"
        )
        auto_meta = json.loads(out_auto.splitlines()[0])
        s_auto = summarize_case("0_baseline_ocr_auto", lay_auto, args.show_raw)
        s_auto["cli_status"] = auto_meta["status"]
        s_auto["unread_pages"] = auto_meta["unread_pages"]
        results.append(s_auto)

        _, out_att, _, lay_att = run_librarian(
            args.librarian, args.pdfium, pdf_path, workdir / "out_0_att", ["--ocr=off", "--attachments"]
        )
        att_meta = json.loads(out_att.splitlines()[0])
        s_att = summarize_case("0_baseline_attachments", lay_att, args.show_raw)
        s_att["extracted_attachments"] = att_meta["attachments"]
        results.append(s_att)

        _, _, _, lay_xml = run_librarian(
            args.librarian, args.pdfium, xml_path, workdir / "out_0_xml"
        )
        results.append(summarize_case("0_standalone_xml", lay_xml, args.show_raw))

        # Controlled Experiments
        variants: list[tuple[str, Callable[[bytes], bytes]]] = [
            # 1A: Change ONLY service period start day '7' -> '8'
            (
                "1a_period_day_shifted",
                lambda b: b.replace(b_per, b_per.replace(b"( 7 ", b"( 8 ", 1), 1),
            ),
            # 1B: Change XML IssueDateTime to far future 20991231
            (
                "1b_xml_issue_date_2099",
                lambda b: replace_first_xml_tag(b, "IssueDateTime", "DateTimeString", "20991231"),
            ),
            # 2A: Replace both Seller and Buyer names in XML with unrelated entities
            (
                "2a_unrelated_parties",
                lambda b: replace_first_xml_tag(
                    replace_first_xml_tag(b, "SellerTradeParty", "Name", "UNRELATED SELLER SAS"),
                    "BuyerTradeParty",
                    "Name",
                    "UNRELATED BUYER CITY",
                ),
            ),
            # 3A: Swap printed VAT and Grand Total cells on the page
            (
                "3a_swap_tax_and_gross",
                lambda b: b.replace(
                    tax_full,
                    tax_tm.replace(tax_x, ttc_x, 1) + ttc_tj,
                    1,
                ).replace(
                    ttc_full,
                    ttc_tm.replace(ttc_x, tax_x, 1) + tax_tj,
                    1,
                ),
            ),
            # 4A: Tamper Total net HT to 380,00 € (collides with ExchangedDocument/TypeCode=380)
            (
                "4a_tamper_net_to_380_typecode",
                lambda b: b.replace(
                    net_full,
                    net_tm.replace(
                        re.search(rb"1 0 0 1 ([\d.\-]+) ", net_tm).group(1), tax_x, 1
                    )
                    + f7_380,
                    1,
                ),
            ),
            # 4B: Control — Tamper Total net HT to 381,00 € (not present in XML)
            (
                "4b_tamper_net_to_381_control",
                lambda b: b.replace(
                    net_full,
                    net_tm.replace(
                        re.search(rb"1 0 0 1 ([\d.\-]+) ", net_tm).group(1), tax_x, 1
                    )
                    + f7_381,
                    1,
                ),
            ),
            # 4C: Tamper Total net HT to integer amount without decimals (8 500 €)
            (
                "4c_tamper_net_no_decimals",
                lambda b: b.replace(
                    net_full,
                    net_tm.replace(
                        re.search(rb"1 0 0 1 ([\d.\-]+) ", net_tm).group(1), tax_x, 1
                    )
                    + f7_8500_int,
                    1,
                ),
            ),
            # 4D: Tamper Total net HT to 381,00 € shifted left by 3.0 pt (> BESIDE=1.5 pt)
            (
                "4d_tamper_net_381_shifted_3pt",
                lambda b: b.replace(
                    net_full,
                    net_tm.replace(
                        re.search(rb"1 0 0 1 ([\d.\-]+) ", net_tm).group(1),
                        f"{float(tax_x) - 3.0:.2f}".encode(),
                        1,
                    )
                    + f7_381,
                    1,
                ),
            ),
            # 4E: Tamper Line 1 Unit Price HT (first glyph <0014> -> <001b>) under MINIMUM profile
            (
                "4e_tamper_unit_price_minimum",
                lambda b: b.replace(b_unit, b_unit.replace(b"<00140003>", b"<001b0003>", 1), 1),
            ),
            # 5A: Tighten thousands-separator gap in Table 2 by 150/1000 em (~1.5 pt)
            (
                "5a_tighten_thousands_gap",
                lambda b: b.replace(
                    net_tj, net_tj.replace(b"<00140003", b"<0014>150<0003><", 1), 1
                ).replace(
                    ttc_tj, ttc_tj.replace(b"<00140003", b"<0014>150<0003><", 1), 1
                ),
            ),
            # 6A: Remove /Names entry so Factur-X is linked ONLY via /Catalog /AF
            ("6a_af_only_no_embeddedfiles", lambda b: b.replace(b"/Names 7 0 R\n", b"", 1)),
            # 6B: List both /AF[0] (3 0 R) and /AF[1] (4 0 R) in /Names /EmbeddedFiles
            (
                "6b_both_xmls_in_embeddedfiles",
                lambda b: b.replace(
                    b"  /Names [\n    (factur-x.xml)\n    4 0 R\n  ]",
                    b"  /Names [\n    (af0-logback.xml)\n    3 0 R\n    (factur-x.xml)\n    4 0 R\n  ]",
                    1,
                ),
            ),
            # 7A: Positive control — tamper visible Grand Total (no other occurrence on page)
            ("7a_control_tamper_gross", lambda b: b.replace(ttc_tj, ttc_tampered_tj, 1)),
            # 7B: Positive control — introduce XML sum mismatch (GrandTotal + DuePayable = 1900)
            (
                "7b_control_xml_sum_mismatch",
                lambda b: replace_first_xml_tag(
                    replace_first_xml_tag(
                        b,
                        "SpecifiedTradeSettlementHeaderMonetarySummation",
                        "GrandTotalAmount",
                        "1900",
                    ),
                    "SpecifiedTradeSettlementHeaderMonetarySummation",
                    "DuePayableAmount",
                    "1900",
                ),
            ),
            # 7C: Positive control — tamper invoice number in XML
            (
                "7c_control_xml_bad_number",
                lambda b: replace_first_xml_tag(b, "ExchangedDocument", "ID", "INVALID-INV-999"),
            ),
        ]

        for name, transform in variants:
            vpdf = build_variant(base_qdf, workdir, name, transform)
            _, _, _, lay = run_librarian(
                args.librarian, args.pdfium, vpdf, workdir / f"out_{name}", ["--ocr=off"]
            )
            results.append(summarize_case(name, lay, args.show_raw))

        # Automated verification of key experimental claims
        by_name = {r["case"]: r for r in results}
        checks = {
            "baseline_no_diffs": by_name["0_baseline_ocr_off"]["differences_count"] == 0,
            "baseline_issued_falsely_at_service_period_y": by_name["0_baseline_ocr_off"]["issued_y"] == 263.32,
            "baseline_table2_split_to_4_cols": by_name["0_baseline_ocr_off"]["table2"]["cols"] == 4,
            "baseline_table2_row1_rowspan_2": by_name["0_baseline_ocr_off"]["table2"]["row1_amount_rowspan"] == 2,
            "1a_issued_ungrounded_when_period_changes": not by_name["1a_period_day_shifted"]["issued_grounded"]
            and by_name["1a_period_day_shifted"]["differences_count"] == 0,
            "1b_xml_2099_issue_date_unreported": by_name["1b_xml_issue_date_2099"]["differences_count"] == 0,
            "2a_unrelated_parties_unreported": by_name["2a_unrelated_parties"]["differences_count"] == 0,
            "3a_swapped_tax_and_gross_unreported": (
                by_name["3a_swap_tax_and_gross"]["differences_count"] == 0
                and by_name["3a_swap_tax_and_gross"]["totals_y"]["tax"] > by_name["3a_swap_tax_and_gross"]["totals_y"]["gross"]
            ),
            "4a_typecode_380_tamper_missed": by_name["4a_tamper_net_to_380_typecode"]["differences_count"] == 0,
            "4b_control_381_tamper_caught": by_name["4b_tamper_net_to_381_control"]["differences_count"] == 1,
            "4c_integer_tamper_missed": by_name["4c_tamper_net_no_decimals"]["differences_count"] == 0,
            "4d_3pt_shift_tamper_missed": by_name["4d_tamper_net_381_shifted_3pt"]["differences_count"] == 0,
            "4e_unit_price_tamper_missed": by_name["4e_tamper_unit_price_minimum"]["differences_count"] == 0,
            "5a_tighter_gap_restores_3_cols": by_name["5a_tighten_thousands_gap"]["table2"]["cols"] == 3,
            "6a_af_only_invoice_missed": not by_name["6a_af_only_no_embeddedfiles"]["has_invoice"],
            "6b_both_embedded_skips_logback_and_flags_unread": (
                by_name["6b_both_xmls_in_embeddedfiles"]["has_invoice"]
                and by_name["6b_both_xmls_in_embeddedfiles"]["routing_reason_count"] == 2
            ),
            "7a_control_tamper_gross_caught": by_name["7a_control_tamper_gross"]["differences_count"] == 3,
            "7b_control_xml_sum_caught": by_name["7b_control_xml_sum_mismatch"]["differences_count"] == 4,
            "7c_control_xml_number_caught": by_name["7c_control_xml_bad_number"]["differences_count"] == 1,
        }

        payload = {
            "source_url": SOURCE_URL,
            "pdf_sha256": EXPECTED_PDF_SHA256,
            "embedded": {k: v for k, v in embed_info.items() if k != "facturx_xml"},
            "checks": checks,
            "all_checks_passed": all(checks.values()),
            "cases": results,
        }

        if args.json:
            print(json.dumps(payload, indent=2, ensure_ascii=False))
        else:
            print(f"PDF SHA-256 verified: {EXPECTED_PDF_SHA256}")
            print(
                f"Embedded streams verified: /AF[0]={embed_info['af0_root_tag']} "
                f"({embed_info['af0_bytes']} B), /AF[1]=/Names/EmbeddedFiles="
                f"{embed_info['af1_root_tag']} ({embed_info['af1_bytes']} B)"
            )
            print("\n=== Controlled Verification Checks ===")
            for k, v in checks.items():
                print(f"  [{'PASS' if v else 'FAIL'}] {k}")
            print(f"\nOverall: {'ALL PASSED' if payload['all_checks_passed'] else 'FAILED'}")

        return 0 if payload["all_checks_passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
