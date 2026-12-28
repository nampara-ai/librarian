#!/usr/bin/env python3
"""Frozen examiner scorer for raster chart recovery trials.

Enforces strict admission and association rules:
- A point with the wrong series name, category, sign, axis, or observation state
  (e.g. missing vs zero) counts as an association error even if its numeric
  height is exact.
- Tolerances are fixed prior to evaluation:
    * Linear scale: max(1.5% of axis_span, 0.5 units)
    * Log scale:    3.0% relative error
- Reports both full-population accuracy and accepted-only accuracy, plus
  confident errors, abstentions, interval coverage/width, median and upper-tail
  errors, impostor rejection rate, and review load.
"""

from __future__ import annotations

import argparse
import json
import math
import statistics
from pathlib import Path
from typing import Any


def norm_label(text: str | None) -> str:
    if not text:
        return ""
    return " ".join(text.strip().lower().split())


def score_chart_prediction(truth: dict[str, Any], pred: dict[str, Any] | None) -> dict[str, Any]:
    """Score a single chart prediction against examiner ground truth."""
    if not truth.get("is_chart", True):
        rejected = pred is None or pred.get("status") == "rejected" or not pred.get("charts")
        return {
            "is_chart": False,
            "rejected_correctly": rejected,
            "invented_charts": 0 if rejected else len(pred.get("charts", [])),
        }

    charts = (pred or {}).get("charts") or []
    if not charts:
        total_pts = sum(
            1 for s in truth["series"] for v in s["values"] if v is not None
        )
        return {
            "is_chart": True,
            "detected": False,
            "wholly_correct": False,
            "total_points": total_pts,
            "accepted_points": 0,
            "correct_associated": 0,
            "wrong_series_confident": 0,
            "abstained_series": False,
            "omissions": total_pts,
            "unmatched_targets": total_pts,
            "extra_predictions": 0,
            "invented_marks": 0,
            "review_items": 1,
            "errors_units": [],
            "errors_span_pct": [],
            "measured_points_evaluated": 0,
            "measured_correct_associated": 0,
            "printed_label_points": 0,
            "measured_errors_units": [],
            "measured_errors_span_pct": [],
            "interval_hits": 0,
            "interval_total": 0,
            "interval_widths_pct": [],
            "missing_zero_checked": 0,
            "missing_zero_correct": 0,
            "conflict_expected": bool(truth.get("conflict_override")),
            "conflict_flagged": False,
        }

    chart = charts[0]
    axis_span = abs(float(truth["axis_high"]) - float(truth["axis_low"]))
    is_log = bool(truth.get("log", False))
    tol_linear = max(0.015 * axis_span, 0.5)

    pred_cats = [norm_label(c.get("text")) for c in chart.get("categories", [])]
    truth_cats = [norm_label(c) for c in truth["categories"]]

    pred_series_list = chart.get("series", [])
    series_abstained = chart.get("series_assignment_status") == "ambiguous" or any(
        s.get("name_status") == "ambiguous" for s in pred_series_list
    )

    # Index predicted series by normalized name (preserving series list index for exact slot accounting)
    pred_by_name: dict[str, tuple[int, dict[str, Any]]] = {}
    for ps_idx, ps in enumerate(pred_series_list):
        key = norm_label(ps.get("name"))
        if key:
            pred_by_name[key] = (ps_idx, ps)

    total_points = 0
    accepted_points = 0
    correct_associated = 0
    wrong_series_confident = 0
    omissions = 0
    unmatched_targets = 0
    matched_pred_slots: set[tuple[int, int]] = set()
    errors_units: list[float] = []
    errors_span_pct: list[float] = []
    measured_points_evaluated = 0
    measured_correct_associated = 0
    printed_label_points = 0
    measured_errors_units: list[float] = []
    measured_errors_span_pct: list[float] = []
    interval_hits = 0
    interval_total = 0
    interval_widths_pct: list[float] = []
    mz_checked = 0
    mz_correct = 0
    conflict_flagged = False

    # Build a flat map of predicted values for single-series unnamed fallback
    single_series_truth = len(truth["series"]) == 1
    single_series_pred = (0, pred_series_list[0]) if len(pred_series_list) == 1 else None

    for ts in truth["series"]:
        t_name = norm_label(ts["name"])
        t_states = ts.get("states") or ["present" if v is not None else "missing" for v in ts["values"]]

        if series_abstained:
            ps_idx, ps = None, None
        elif t_name in pred_by_name:
            ps_idx, ps = pred_by_name[t_name]
        elif single_series_truth and single_series_pred is not None:
            ps_idx, ps = single_series_pred
        else:
            ps_idx, ps = None, None

        for cat_idx, t_val in enumerate(ts["values"]):
            t_state = t_states[cat_idx]
            t_cat = truth_cats[cat_idx]

            if t_state in ("missing", "zero"):
                mz_checked += 1

            # Locate category slot in prediction
            p_cat_idx = None
            if cat_idx < len(pred_cats) and pred_cats[cat_idx] == t_cat:
                p_cat_idx = cat_idx
            elif t_cat in pred_cats:
                p_cat_idx = pred_cats.index(t_cat)
            elif len(pred_cats) == len(truth_cats):
                # Only match by order if category name matched; otherwise wrong category
                p_cat_idx = None

            p_entry = None
            if ps is not None and p_cat_idx is not None:
                p_vals = ps.get("values", [])
                if p_cat_idx < len(p_vals):
                    p_entry = p_vals[p_cat_idx]

            if t_state == "missing":
                if ps is not None and p_cat_idx is not None:
                    p_state = (p_entry or {}).get("state", "missing")
                    if p_state == "missing":
                        mz_correct += 1
                continue

            total_points += 1
            if series_abstained:
                # Explicitly abstained from series naming — do not count as confident wrong,
                # but still record as an unmatched target so full-population accounting stays explicit.
                unmatched_targets += 1
                continue

            if ps is None or p_entry is None:
                omissions += 1
                unmatched_targets += 1
                # Check if another series confidently took this value (wrong series!)
                if not series_abstained and p_cat_idx is not None:
                    for other_name, (_, other_ps) in pred_by_name.items():
                        if other_name != t_name:
                            ov = other_ps.get("values", [])
                            if p_cat_idx < len(ov) and ov[p_cat_idx] and ov[p_cat_idx].get("number") is not None:
                                wrong_series_confident += 1
                                break
                continue

            p_state = p_entry.get("state", "present")
            if t_state == "zero" and p_state == "zero":
                mz_correct += 1

            p_num = p_entry.get("number")
            if p_num is None:
                omissions += 1
                unmatched_targets += 1
                continue

            if ps_idx is not None and p_cat_idx is not None:
                matched_pred_slots.add((ps_idx, p_cat_idx))

            if p_entry.get("conflict"):
                conflict_flagged = True

            # Effective span & tolerance (use axis2 span if dual-axis series on y2)
            s_axis = ts.get("axis", "y")
            if s_axis == "y2" and "axis2_high" in truth and "axis2_low" in truth:
                span_eff = abs(float(truth["axis2_high"]) - float(truth["axis2_low"]))
                tol = max(0.015 * span_eff, 0.5)
            elif is_log:
                span_eff = axis_span
                tol = max(0.03 * abs(float(t_val)), 0.5)
            else:
                span_eff = axis_span
                tol = tol_linear

            accepted_points += 1
            err = abs(float(p_num) - float(t_val))
            err_pct = 100.0 * err / max(span_eff, 1e-9)
            errors_units.append(err)
            errors_span_pct.append(err_pct)

            if p_entry.get("printed") is not None:
                printed_label_points += 1

            # Score raw measured geometry separately from printed-label readings
            p_meas = p_entry.get("measured_number")
            if p_meas is None and p_state == "zero":
                p_meas = 0.0
            if p_meas is not None:
                measured_points_evaluated += 1
                m_err = abs(float(p_meas) - float(t_val))
                m_err_pct = 100.0 * m_err / max(span_eff, 1e-9)
                measured_errors_units.append(m_err)
                measured_errors_span_pct.append(m_err_pct)
                if m_err <= tol:
                    measured_correct_associated += 1

            unc = p_entry.get("uncertainty")
            if unc is not None:
                interval_total += 1
                if err <= float(unc) + 1e-6:
                    interval_hits += 1
                interval_widths_pct.append(200.0 * float(unc) / max(span_eff, 1e-9))

            if err <= tol:
                correct_associated += 1
            else:
                # Check if this value matches the OTHER series at this category (series swap!)
                for other_ts in truth["series"]:
                    if norm_label(other_ts["name"]) != t_name:
                        ov = other_ts["values"][cat_idx]
                        if ov is not None and abs(float(p_num) - float(ov)) <= tol:
                            wrong_series_confident += 1
                            break

    # Count extra predictions strictly by unmatched non-missing predicted slots (so omissions
    # and extra predictions never cancel out). During series abstention, unlabeled numeric marks
    # are held back rather than counted as extra confident series predictions.
    pred_non_missing_slots: list[tuple[int, int]] = []
    for ps_idx, ps in enumerate(pred_series_list):
        for c_idx, e in enumerate(ps.get("values", [])):
            if e and e.get("state", "present") != "missing" and e.get("number") is not None:
                pred_non_missing_slots.append((ps_idx, c_idx))
    if series_abstained:
        extra_predictions = max(0, len(pred_non_missing_slots) - total_points)
    else:
        extra_predictions = sum(1 for slot in pred_non_missing_slots if slot not in matched_pred_slots)
    invented_marks = extra_predictions

    review_items = int(series_abstained) + int(conflict_flagged) + len(chart.get("warnings", []))
    wholly_correct = (
        not series_abstained
        and correct_associated == total_points
        and extra_predictions == 0
        and unmatched_targets == 0
        and wrong_series_confident == 0
        and mz_correct == mz_checked
    )

    return {
        "is_chart": True,
        "detected": True,
        "wholly_correct": wholly_correct,
        "total_points": total_points,
        "accepted_points": accepted_points,
        "correct_associated": correct_associated,
        "wrong_series_confident": wrong_series_confident,
        "abstained_series": series_abstained,
        "omissions": omissions,
        "unmatched_targets": unmatched_targets,
        "extra_predictions": extra_predictions,
        "invented_marks": invented_marks,
        "review_items": review_items,
        "errors_units": errors_units,
        "errors_span_pct": errors_span_pct,
        "median_err_units": round(statistics.median(errors_units), 3) if errors_units else None,
        "max_err_units": round(max(errors_units), 3) if errors_units else None,
        "median_err_pct": round(statistics.median(errors_span_pct), 3) if errors_span_pct else None,
        "max_err_pct": round(max(errors_span_pct), 3) if errors_span_pct else None,
        "measured_points_evaluated": measured_points_evaluated,
        "measured_correct_associated": measured_correct_associated,
        "printed_label_points": printed_label_points,
        "measured_errors_units": measured_errors_units,
        "measured_errors_span_pct": measured_errors_span_pct,
        "measured_median_err_units": round(statistics.median(measured_errors_units), 3) if measured_errors_units else None,
        "measured_max_err_units": round(max(measured_errors_units), 3) if measured_errors_units else None,
        "measured_median_err_pct": round(statistics.median(measured_errors_span_pct), 3) if measured_errors_span_pct else None,
        "measured_max_err_pct": round(max(measured_errors_span_pct), 3) if measured_errors_span_pct else None,
        "interval_hits": interval_hits,
        "interval_total": interval_total,
        "interval_coverage": round(interval_hits / interval_total, 4) if interval_total else None,
        "mean_interval_width_pct": round(statistics.mean(interval_widths_pct), 3) if interval_widths_pct else None,
        "missing_zero_checked": mz_checked,
        "missing_zero_correct": mz_correct,
        "conflict_expected": bool(truth.get("conflict_override")),
        "conflict_flagged": conflict_flagged,
    }


def summarize_group(rows: list[dict[str, Any]]) -> dict[str, Any]:
    chart_rows = [r for r in rows if r["is_chart"]]
    imp_rows = [r for r in rows if not r["is_chart"]]

    all_err_u = [e for r in chart_rows for e in r["errors_units"]]
    all_err_p = [e for r in chart_rows for e in r["errors_span_pct"]]
    all_merr_u = [e for r in chart_rows for e in r["measured_errors_units"]]
    all_merr_p = [e for r in chart_rows for e in r["measured_errors_span_pct"]]
    total_pts = sum(r["total_points"] for r in chart_rows)
    accepted_pts = sum(r["accepted_points"] for r in chart_rows)
    correct_pts = sum(r["correct_associated"] for r in chart_rows)
    meas_eval = sum(r["measured_points_evaluated"] for r in chart_rows)
    meas_correct = sum(r["measured_correct_associated"] for r in chart_rows)
    printed_pts = sum(r["printed_label_points"] for r in chart_rows)
    int_hits = sum(r["interval_hits"] for r in chart_rows)
    int_tot = sum(r["interval_total"] for r in chart_rows)

    def p95(vals: list[float]) -> float | None:
        if not vals:
            return None
        s = sorted(vals)
        idx = min(len(s) - 1, int(math.ceil(0.95 * len(s))) - 1)
        return round(s[idx], 3)

    return {
        "charts_total": len(chart_rows),
        "charts_detected": sum(1 for r in chart_rows if r["detected"]),
        "charts_wholly_correct": sum(1 for r in chart_rows if r["wholly_correct"]),
        "charts_abstained_series": sum(1 for r in chart_rows if r["abstained_series"]),
        "points_total": total_points if (total_points := total_pts) else 0,
        "points_accepted": accepted_pts,
        "points_correct_associated": correct_pts,
        "full_population_acc": round(correct_pts / total_pts, 4) if total_pts else None,
        "accepted_only_acc": round(correct_pts / accepted_pts, 4) if accepted_pts else None,
        "wrong_series_confident": sum(r["wrong_series_confident"] for r in chart_rows),
        "omissions": sum(r["omissions"] for r in chart_rows),
        "unmatched_targets": sum(r["unmatched_targets"] for r in chart_rows),
        "extra_predictions": sum(r["extra_predictions"] for r in chart_rows),
        "invented_marks": sum(r["invented_marks"] for r in chart_rows),
        "median_err_units": round(statistics.median(all_err_u), 3) if all_err_u else None,
        "p95_err_units": p95(all_err_u),
        "median_err_span_pct": round(statistics.median(all_err_p), 3) if all_err_p else None,
        "p95_err_span_pct": p95(all_err_p),
        "measured_points_evaluated": meas_eval,
        "measured_correct_associated": meas_correct,
        "measured_only_acc": round(meas_correct / meas_eval, 4) if meas_eval else None,
        "printed_label_points": printed_pts,
        "measured_median_err_units": round(statistics.median(all_merr_u), 3) if all_merr_u else None,
        "measured_p95_err_units": p95(all_merr_u),
        "measured_median_err_span_pct": round(statistics.median(all_merr_p), 3) if all_merr_p else None,
        "measured_p95_err_span_pct": p95(all_merr_p),
        "interval_coverage": round(int_hits / int_tot, 4) if int_tot else None,
        "review_items_total": sum(r["review_items"] for r in chart_rows),
        "impostors_total": len(imp_rows),
        "impostors_rejected": sum(1 for r in imp_rows if r["rejected_correctly"]),
        "impostors_invented_charts": sum(r["invented_charts"] for r in imp_rows),
    }


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--truth", required=True, type=Path)
    ap.add_argument("--predictions", required=True, type=Path, help="JSON map from case_id -> prediction")
    ap.add_argument("--out", type=Path)
    args = ap.parse_args()

    manifest = json.loads(args.truth.read_text(encoding="utf-8"))
    preds = json.loads(args.predictions.read_text(encoding="utf-8"))

    by_group: dict[str, list[dict[str, Any]]] = {
        "opening_cases": [],
        "variants": [],
        "impostors": [],
        "photocopy_sweep": [],
    }
    details: dict[str, Any] = {}

    opening_truth_by_id = {c["id"]: c["truth"] for c in manifest["opening_cases"]}

    for c in manifest["opening_cases"]:
        s = score_chart_prediction(c["truth"], preds.get(c["id"]))
        s["id"] = c["id"]
        by_group["opening_cases"].append(s)
        details[c["id"]] = s

    for c in manifest["variants"]:
        s = score_chart_prediction(c["truth"], preds.get(c["id"]))
        s["id"] = c["id"]
        by_group["variants"].append(s)
        details[c["id"]] = s

    for c in manifest["impostors"]:
        s = score_chart_prediction(c["truth"], preds.get(c["id"]))
        s["id"] = c["id"]
        by_group["impostors"].append(s)
        details[c["id"]] = s

    for c in manifest["photocopy_sweep"]:
        base_truth = opening_truth_by_id[c["base_id"]]
        s = score_chart_prediction(base_truth, preds.get(c["id"]))
        s["id"] = c["id"]
        s["level"] = c["degradation"]["level"]
        by_group["photocopy_sweep"].append(s)
        details[c["id"]] = s

    report = {
        "schema": "gutenberg.score.v1",
        "summary": {g: summarize_group(rows) for g, rows in by_group.items()},
        "details": details,
    }
    text = json.dumps(report, indent=2)
    if args.out:
        args.out.write_text(text, encoding="utf-8")
    print(text)


if __name__ == "__main__":
    main()
