#!/usr/bin/env python3
"""Standalone hierarchy and cross-reference evaluator for Librarian outputs.

Evaluates parser `.layout.json` files (both the explicit `hierarchy` tree and the
projected `elements` levels) and Studio `.librarian/blocks.json` bundles against
ground-truth PDF bookmark trees, reporting matched and full-denominator metrics.

Usage:
    python3 review/linnaeus/hierarchy_eval.py \\
        --ref-pdf /path/to/intact.pdf \\
        --layout /path/to/output.layout.json \\
        --studio /path/to/output.librarian/blocks.json
"""
from __future__ import annotations

import argparse
import json
import re
from pathlib import Path
from typing import Any


def norm(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", "", (text or "").lower())


def token_set(text: str) -> set[str]:
    return set(re.findall(r"[a-z0-9]+", (text or "").lower()))


def title_sim(a: str, b: str) -> float:
    na, nb = norm(a), norm(b)
    if not na or not nb:
        return 0.0
    if na == nb:
        return 1.0
    if len(na) >= 4 and len(nb) >= 4 and (na in nb or nb in na):
        return 0.85 * min(len(na), len(nb)) / max(len(na), len(nb))
    ta, tb = token_set(a), token_set(b)
    if not ta or not tb:
        return 0.0
    return len(ta & tb) / len(ta | tb)


def extract_pdf_bookmarks(pdf_path: Path) -> list[dict[str, Any]]:
    """Extract pre-order bookmark tree with 1-based page numbers via pypdf."""
    from pypdf import PdfReader

    reader = PdfReader(str(pdf_path))
    out: list[dict[str, Any]] = []

    def walk(items: Any, depth: int, parent_idx: int | None) -> None:
        last_idx: int | None = None
        for item in items:
            if isinstance(item, list):
                walk(item, depth + 1, last_idx if last_idx is not None else parent_idx)
            else:
                try:
                    page = reader.get_destination_page_number(item) + 1
                except Exception:
                    page = 1
                idx = len(out)
                title = (getattr(item, "title", None) or "").strip()
                out.append(
                    {
                        "id": idx,
                        "title": title,
                        "page": page,
                        "depth": depth,
                        "parent_id": parent_idx,
                    }
                )
                last_idx = idx

    if reader.outline:
        walk(reader.outline, 1, None)

    # Unwrap a page-1 cover-title wrapper bookmark if it encloses >= 80% of all entries
    # (e.g. RFC 9110 'HTTP Semantics' or NFIP 'Dwelling Form, Standard Flood Insurance Policy').
    if len(out) >= 4:
        desc_counts: dict[int, int] = {}
        for node in out:
            cur = node["parent_id"]
            guard = 0
            while cur is not None and guard < 32:
                desc_counts[cur] = desc_counts.get(cur, 0) + 1
                cur = out[cur]["parent_id"]
                guard += 1
        wrapper = next(
            (
                n["id"]
                for n in out
                if n["depth"] == 1
                and n["page"] <= 2
                and desc_counts.get(n["id"], 0) >= 0.80 * (len(out) - 1)
            ),
            None,
        )
        if wrapper is not None:
            filtered = [n for n in out if n["id"] != wrapper]
            remap = {n["id"]: idx for idx, n in enumerate(filtered)}
            rebuilt = []
            for idx, n in enumerate(filtered):
                pid = n["parent_id"]
                if pid == wrapper:
                    pid = None
                elif pid is not None:
                    pid = remap.get(pid)
                rebuilt.append(
                    {
                        "id": idx,
                        "title": n["title"],
                        "page": n["page"],
                        "depth": max(1, n["depth"] - (1 if n["parent_id"] == wrapper or n["depth"] > 1 else 0)),
                        "parent_id": pid,
                    }
                )
            # Recompute exact depths from parent links after unwrapping.
            for n in rebuilt:
                d = 1
                cur = n["parent_id"]
                while cur is not None:
                    d += 1
                    cur = rebuilt[cur]["parent_id"]
                n["depth"] = d
            out = rebuilt

    # Compute ancestor paths and page spans.
    total_pages = len(reader.pages)
    for i, node in enumerate(out):
        path = []
        cur = node["parent_id"]
        guard = 0
        while cur is not None and guard < 32:
            path.append(out[cur]["title"])
            cur = out[cur]["parent_id"]
            guard += 1
        node["path"] = list(reversed(path))
        end_page = total_pages
        for j in range(i + 1, len(out)):
            if out[j]["depth"] <= node["depth"]:
                end_page = max(node["page"], out[j]["page"] - 1)
                break
        node["start_page"] = node["page"]
        node["end_page"] = end_page
    return out


def nodes_from_hierarchy_obj(h: dict[str, Any], total_pages: int) -> list[dict[str, Any]]:
    raw_nodes = h.get("nodes") or []
    by_id = {n["element_id"]: n for n in raw_nodes}
    out = []
    for n in raw_nodes:
        path = []
        cur_id = n.get("parent_id")
        guard = 0
        while cur_id is not None and cur_id in by_id and guard < 32:
            par = by_id[cur_id]
            if par.get("depth", 1) > 0:
                path.append(par["title"])
            cur_id = par.get("parent_id")
            guard += 1
        out.append(
            {
                "id": n["element_id"],
                "title": n["title"],
                "page": n["page"],
                "depth": n["depth"],
                "parent_title": by_id[n["parent_id"]]["title"]
                if n.get("parent_id") in by_id and by_id[n["parent_id"]].get("depth", 1) > 0
                else None,
                "path": list(reversed(path)),
                "start_page": n.get("start_page", n["page"]),
                "end_page": n.get("end_page", total_pages),
                "uncertain": n.get("uncertain", False),
                "missing_from_text": n.get("missing_from_text", False),
            }
        )
    return out


def nodes_from_level_elements(elements: list[dict[str, Any]], total_pages: int) -> list[dict[str, Any]]:
    headings = [e for e in elements if e.get("role") in ("title", "heading")]
    stack: list[tuple[int, int]] = []
    out: list[dict[str, Any]] = []
    for e in headings:
        if e.get("role") == "title":
            out.append(
                {
                    "id": e["id"],
                    "title": e["text"],
                    "page": e["page"],
                    "depth": 0,
                    "parent_title": None,
                    "path": [],
                    "start_page": e["page"],
                    "end_page": e["page"],
                }
            )
            continue
        lvl = int(e.get("level") or 1)
        while stack and stack[-1][1] >= lvl:
            stack.pop()
        par_idx = stack[-1][0] if stack else None
        path = [out[i]["title"] for i, _ in stack]
        idx = len(out)
        out.append(
            {
                "id": e["id"],
                "title": e["text"],
                "page": e["page"],
                "depth": len(stack) + 1,
                "parent_title": out[par_idx]["title"] if par_idx is not None else None,
                "path": path,
                "start_page": e["page"],
                "end_page": total_pages,
            }
        )
        stack.append((idx, lvl))
    for i, n in enumerate(out):
        if n["depth"] == 0:
            continue
        for j in range(i + 1, len(out)):
            if out[j]["depth"] > 0 and out[j]["depth"] <= n["depth"]:
                n["end_page"] = max(n["page"], out[j]["page"] - 1)
                break
    return out


def score_against_ref(ref_nodes: list[dict[str, Any]], pred_nodes: list[dict[str, Any]]) -> dict[str, Any]:
    used: set[int] = set()
    matched = 0
    parent_ok = 0
    path_ok = 0
    span_iou_sum = 0.0

    for rn in ref_nodes:
        best_j = None
        best_s = 0.0
        for j, pn in enumerate(pred_nodes):
            if j in used:
                continue
            if abs(pn["page"] - rn["page"]) > 1:
                continue
            sim = title_sim(rn["title"], pn["title"])
            if sim < 0.60:
                continue
            score = sim - 0.05 * abs(pn["page"] - rn["page"])
            if score > best_s:
                best_s = score
                best_j = j
        if best_j is None:
            continue
        used.add(best_j)
        pn = pred_nodes[best_j]
        matched += 1

        ref_par = ref_nodes[rn["parent_id"]]["title"] if rn["parent_id"] is not None else None
        pred_par = pn["parent_title"]
        p_match = (ref_par is None and pred_par is None) or (
            ref_par is not None and pred_par is not None and title_sim(ref_par, pred_par) >= 0.65
        )
        if p_match:
            parent_ok += 1

        r_path = rn["path"]
        p_path = pn["path"]
        if len(r_path) == len(p_path) and all(
            title_sim(a, b) >= 0.65 for a, b in zip(r_path, p_path)
        ):
            path_ok += 1

        ra, rb = rn["start_page"], max(rn["start_page"], rn["end_page"])
        pa, pb = pn["start_page"], max(pn["start_page"], pn["end_page"])
        inter = max(0, min(rb, pb) - max(ra, pa) + 1)
        union = max(rb, pb) - min(ra, pa) + 1
        span_iou_sum += inter / union if union > 0 else 0.0

    n_ref = len(ref_nodes)
    n_pred = len(pred_nodes)
    rec = matched / n_ref if n_ref else 0.0
    prec = matched / n_pred if n_pred else 0.0
    f1 = 2 * prec * rec / (prec + rec) if (prec + rec) else 0.0
    return {
        "ref_count": n_ref,
        "pred_count": n_pred,
        "matched": matched,
        "lost": n_ref - matched,
        "invented": n_pred - matched,
        "title_recall": round(rec, 4),
        "title_precision": round(prec, 4),
        "title_f1": round(f1, 4),
        "parent_exact": parent_ok,
        "parent_acc_matched": round(parent_ok / matched, 4) if matched else 0.0,
        "parent_acc_full": round(parent_ok / n_ref, 4) if n_ref else 0.0,
        "path_exact": path_ok,
        "path_acc_matched": round(path_ok / matched, 4) if matched else 0.0,
        "path_acc_full": round(path_ok / n_ref, 4) if n_ref else 0.0,
        "span_iou_matched": round(span_iou_sum / matched, 4) if matched else 0.0,
    }


def summarize_refs(refs: list[dict[str, Any]]) -> dict[str, int]:
    return {
        "total": len(refs),
        "resolved": sum(1 for r in refs if r.get("status") == "resolved"),
        "ambiguous": sum(1 for r in refs if r.get("status") == "ambiguous"),
        "missing": sum(1 for r in refs if r.get("status") == "missing"),
        "link_conflicts": sum(1 for r in refs if r.get("link_conflict")),
        "parent_only": sum(
            1 for r in refs if any(t.get("parent_only") for t in r.get("targets") or [])
        ),
    }


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--ref-pdf", type=Path, help="Intact PDF supplying bookmark ground truth")
    ap.add_argument("--ref-json", type=Path, help="Pre-extracted JSON bookmark ground truth")
    ap.add_argument("--layout", type=Path, help="Parser .layout.json file")
    ap.add_argument("--studio", type=Path, help="Studio .librarian/blocks.json file")
    args = ap.parse_args()

    if args.ref_json:
        ref_nodes = json.loads(args.ref_json.read_text())
    elif args.ref_pdf:
        ref_nodes = extract_pdf_bookmarks(args.ref_pdf)
    else:
        raise SystemExit("Provide --ref-pdf or --ref-json")

    report: dict[str, Any] = {"ref_count": len(ref_nodes)}
    if args.layout:
        raw = json.loads(args.layout.read_text())
        doc = raw.get("document", raw)
        pages = int((doc.get("stats") or {}).get("pages") or 1)
        if doc.get("hierarchy"):
            report["parser_hierarchy"] = score_against_ref(
                ref_nodes, nodes_from_hierarchy_obj(doc["hierarchy"], pages)
            )
        report["parser_levels"] = score_against_ref(
            ref_nodes, nodes_from_level_elements(doc.get("elements") or [], pages)
        )
        report["parser_refs"] = summarize_refs(doc.get("references") or [])
        stats = doc.get("stats") or {}
        report["accounted"] = (
            stats.get("unassigned_words", 0) == 0
            and stats.get("duplicated_words", 0) == 0
            and stats.get("chars_out", 0) + stats.get("hyphens_removed", 0) == stats.get("chars_in")
        )

    if args.studio:
        stu = json.loads(args.studio.read_text())
        pages = int((stu.get("stats") or {}).get("pages") or 1)
        if stu.get("hierarchy"):
            report["studio_hierarchy"] = score_against_ref(
                ref_nodes, nodes_from_hierarchy_obj(stu["hierarchy"], pages)
            )
        visible = [
            b
            for b in stu.get("blocks") or []
            if not b.get("removed")
            and b.get("layer") in ("content", "index", "contents", "divider")
        ]
        report["studio_levels"] = score_against_ref(
            ref_nodes, nodes_from_level_elements(visible, pages)
        )

    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
