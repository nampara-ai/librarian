#!/usr/bin/env python3
"""Versioned examiner scorer (v2) for raster chart recovery trials.

Supersedes v1 (`score_charts.py`, preserved untouched for historical comparison)
with six strict corrections:
1. Checks series `axis` ownership (`wrong_axis_points`, `abstained_axis`).
2. Rejects sign inversions (`sign_errors`) even when `|pred - truth|` falls
   inside linear tolerance.
3. Enforces pure 3.0% relative tolerance on log scales (no `+0.5` additive floor).
4. Allows single-series unnamed fallback only when the prediction is genuinely
   unnamed (`single_unnamed` / generic placeholder), rejecting explicit wrong
   names such as `Costs` for `Sales`.
5. Never fabricates `measured_number = 0.0` for label-only zeros, and requires
   both reported (`number`) and evaluated raw geometry (`measured_number`)
   accuracy for `wholly_correct` (while reporting `wholly_correct_reported` and
   `wholly_correct_measured` separately).
6. Separates `demonstrable_swaps`, `unreadable_series_name_points`,
   `absent_series_points`, `wrong_axis_points`, `sign_errors`, `value_errors`,
   and `unassigned_marks` instead of collapsing distinct failures into a single
   `wrong_series_confident` counter.
"""

from __future__ import annotations

import argparse
import json
import math
import statistics
from pathlib import Path
from typing import Any


GENERIC_UNNAMED = {"", "series 1", "series_1", "unnamed", "default"}


def norm_label(text: str | None) -> str:
    if not text:
        return ""
    return " ".join(text.strip().lower().split())


def opposite_sign(a: float, b: float) -> bool:
    return a != 0.0 and b != 0.0 and ((a > 0.0) != (b > 0.0))


def point_tolerance(
    truth: dict[str, Any],
    ts: dict[str, Any],
    t_val: float,
) -> tuple[float, float, bool]:
    """Return `(tol, span_eff, is_log)` for a truth observation."""
    is_log = bool(truth.get("log", False))
    s_axis = norm_label(ts.get("axis") or "y")
    if s_axis == "y2" and "axis2_high" in truth and "axis2_low" in truth:
        span_eff = abs(float(truth["axis2_high"]) - float(truth["axis2_low"]))
        return max(0.015 * span_eff, 0.5), span_eff, False
    axis_span = abs(float(truth["axis_high"]) - float(truth["axis_low"]))
    if is_log:
        tol = 0.03 * abs(float(t_val)) if t_val != 0.0 else 1e-9
        return tol, axis_span, True
    return max(0.015 * axis_span, 0.5), axis_span, False


def expected_truth_axis(truth: dict[str, Any], ts: dict[str, Any], chart_kind: str) -> str:
    explicit = norm_label(ts.get("axis"))
    if explicit:
        return explicit
    t_kind = norm_label(truth.get("kind"))
    if t_kind == "horizontal_bar" or norm_label(truth.get("orientation")) == "horizontal":
        return "x"
    # Older single-axis horizontal-bar truth fixtures omitted `kind` and `axis`;
    # when there is no secondary axis and the recovered chart is horizontal_bar,
    # its single primary value axis is `x`.
    has_y2 = "axis2_high" in truth or any(
        norm_label(s.get("axis")) == "y2" for s in truth.get("series", [])
    )
    if not has_y2 and len(truth.get("series", [])) == 1 and chart_kind == "horizontal_bar":
        return "x"
    return "y"


def score_chart_prediction(truth: dict[str, Any], pred: dict[str, Any] | None) -> dict[str, Any]:
    """Score a single chart prediction against examiner ground truth under v2 rules."""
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
            "wholly_correct_reported": False,
            "wholly_correct_measured": False,
            "total_points": total_pts,
            "accepted_points": 0,
            "correct_associated": 0,
            "demonstrable_swaps": 0,
            "unreadable_series_name_points": 0,
            "unreadable_series_value_hits": 0,
            "unreadable_series_value_misses": 0,
            "absent_series_points": total_pts,
            "wrong_axis_points": 0,
            "sign_errors": 0,
            "value_errors": 0,
            "unassigned_marks": 0,
            "abstained_series": False,
            "abstained_axis": False,
            "omissions": total_pts,
            "unmatched_targets": total_pts,
            "extra_predictions": 0,
            "invented_marks": 0,
            "review_items": 1,
            "errors_units": [],
            "errors_span_pct": [],
            "measured_points_evaluated": 0,
            "measured_correct_associated": 0,
            "label_only_zeros": 0,
            "measured_zeros": 0,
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
            "point_dispositions": [],
        }

    chart = charts[0]
    chart_kind = norm_label(chart.get("kind"))
    pred_cats = [norm_label(c.get("text")) for c in chart.get("categories", [])]
    truth_cats = [norm_label(c) for c in truth["categories"]]
    truth_series_names = {norm_label(ts["name"]) for ts in truth["series"]}

    pred_series_list = chart.get("series", [])
    series_abstained = chart.get("series_assignment_status") == "ambiguous" or any(
        s.get("name_status") == "ambiguous" for s in pred_series_list
    )
    axis_abstained = chart.get("axis_assignment_status") == "ambiguous" or any(
        norm_label(s.get("axis")) == "ambiguous" for s in pred_series_list
    )

    pred_by_name: dict[str, tuple[int, dict[str, Any]]] = {}
    unknown_pred_series: list[tuple[int, dict[str, Any]]] = []
    for ps_idx, ps in enumerate(pred_series_list):
        key = norm_label(ps.get("name"))
        if key:
            pred_by_name[key] = (ps_idx, ps)
        if key not in truth_series_names:
            unknown_pred_series.append((ps_idx, ps))

    single_series_truth = len(truth["series"]) == 1
    single_series_unnamed_fallback: tuple[int, dict[str, Any]] | None = None
    if single_series_truth and len(pred_series_list) == 1:
        ps0 = pred_series_list[0]
        p_name = norm_label(ps0.get("name"))
        p_status = norm_label(ps0.get("name_status"))
        if p_status == "single_unnamed" or p_name in GENERIC_UNNAMED:
            single_series_unnamed_fallback = (0, ps0)

    total_points = 0
    accepted_points = 0
    correct_associated = 0
    demonstrable_swaps = 0
    unreadable_series_name_points = 0
    unreadable_series_value_hits = 0
    unreadable_series_value_misses = 0
    absent_series_points = 0
    wrong_axis_points = 0
    sign_errors = 0
    value_errors = 0
    omissions = 0
    unmatched_targets = 0
    matched_pred_slots: set[tuple[int, int]] = set()
    used_unknown_for_diag: set[tuple[int, int]] = set()

    errors_units: list[float] = []
    errors_span_pct: list[float] = []
    measured_points_evaluated = 0
    measured_correct_associated = 0
    label_only_zeros = 0
    measured_zeros = 0
    printed_label_points = 0
    measured_errors_units: list[float] = []
    measured_errors_span_pct: list[float] = []
    interval_hits = 0
    interval_total = 0
    interval_widths_pct: list[float] = []
    mz_checked = 0
    mz_correct = 0
    conflict_flagged = False
    point_dispositions: list[dict[str, Any]] = []

    for ts in truth["series"]:
        t_name = norm_label(ts["name"])
        t_axis = expected_truth_axis(truth, ts, chart_kind)
        t_states = ts.get("states") or [
            "present" if v is not None else "missing" for v in ts["values"]
        ]

        if series_abstained:
            ps_idx, ps = None, None
        elif t_name in pred_by_name:
            ps_idx, ps = pred_by_name[t_name]
        elif single_series_unnamed_fallback is not None:
            ps_idx, ps = single_series_unnamed_fallback
        else:
            ps_idx, ps = None, None

        for cat_idx, t_val in enumerate(ts["values"]):
            t_state = t_states[cat_idx]
            t_cat = truth_cats[cat_idx]

            if t_state in ("missing", "zero"):
                mz_checked += 1

            p_cat_idx = None
            if cat_idx < len(pred_cats) and pred_cats[cat_idx] == t_cat:
                p_cat_idx = cat_idx
            elif t_cat in pred_cats:
                p_cat_idx = pred_cats.index(t_cat)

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
            if series_abstained or axis_abstained:
                unmatched_targets += 1
                point_dispositions.append(
                    {
                        "series": ts["name"],
                        "category": truth["categories"][cat_idx],
                        "truth": t_val,
                        "disposition": "abstained_axis" if axis_abstained else "abstained_series",
                    }
                )
                continue

            tol, span_eff, is_log = point_tolerance(truth, ts, float(t_val))

            # Unmatched series name (either absent series OR OCR-mangled/unknown series name)
            if ps is None:
                omissions += 1
                unmatched_targets += 1
                if unknown_pred_series:
                    unreadable_series_name_points += 1
                    # Inspect whether an unmatched unknown-name predicted series holds this truth value
                    best_diag = None
                    if p_cat_idx is not None:
                        for ups_idx, ups in unknown_pred_series:
                            uvals = ups.get("values", [])
                            if p_cat_idx < len(uvals) and uvals[p_cat_idx]:
                                unum = uvals[p_cat_idx].get("number")
                                if unum is not None:
                                    uerr = abs(float(unum) - float(t_val))
                                    cand = (uerr, ups_idx, ups.get("name"), float(unum))
                                    if best_diag is None or cand[0] < best_diag[0]:
                                        best_diag = cand
                    if (
                        best_diag is not None
                        and best_diag[0] <= tol
                        and not opposite_sign(best_diag[3], float(t_val))
                        and (best_diag[1], p_cat_idx) not in used_unknown_for_diag
                    ):
                        used_unknown_for_diag.add((best_diag[1], p_cat_idx))
                        unreadable_series_value_hits += 1
                        disp = "unreadable_series_name_value_hit"
                    else:
                        unreadable_series_value_misses += 1
                        disp = "unreadable_series_name_value_miss"
                    point_dispositions.append(
                        {
                            "series": ts["name"],
                            "category": truth["categories"][cat_idx],
                            "truth": t_val,
                            "nearest_unknown_series": best_diag[2] if best_diag else None,
                            "nearest_unknown_value": best_diag[3] if best_diag else None,
                            "disposition": disp,
                        }
                    )
                else:
                    absent_series_points += 1
                    point_dispositions.append(
                        {
                            "series": ts["name"],
                            "category": truth["categories"][cat_idx],
                            "truth": t_val,
                            "disposition": "absent_series",
                        }
                    )
                continue

            # Series matched by name, check category & observation presence
            if p_entry is None or p_entry.get("number") is None:
                omissions += 1
                unmatched_targets += 1
                # Check if another truth-named predicted series stole this mark while wrong on its own value
                swapped_by = None
                if p_cat_idx is not None:
                    for other_ts in truth["series"]:
                        oname = norm_label(other_ts["name"])
                        if oname == t_name or oname not in pred_by_name:
                            continue
                        _, ops = pred_by_name[oname]
                        ovals = ops.get("values", [])
                        if p_cat_idx < len(ovals) and ovals[p_cat_idx]:
                            onum = ovals[p_cat_idx].get("number")
                            otval = other_ts["values"][cat_idx]
                            if onum is not None:
                                matches_us = abs(float(onum) - float(t_val)) <= tol and not opposite_sign(float(onum), float(t_val))
                                matches_other = otval is not None and abs(float(onum) - float(otval)) <= tol
                                if matches_us and not matches_other:
                                    swapped_by = other_ts["name"]
                                    break
                if swapped_by is not None:
                    demonstrable_swaps += 1
                point_dispositions.append(
                    {
                        "series": ts["name"],
                        "category": truth["categories"][cat_idx],
                        "truth": t_val,
                        "disposition": "demonstrable_swap_omitted" if swapped_by else "omission",
                        "swapped_with": swapped_by,
                    }
                )
                continue

            if ps_idx is not None and p_cat_idx is not None:
                matched_pred_slots.add((ps_idx, p_cat_idx))

            p_state = p_entry.get("state", "present")
            if t_state == "zero" and p_state == "zero":
                mz_correct += 1

            p_num = float(p_entry["number"])
            p_axis = norm_label(ps.get("axis") or "y")
            axis_ok = p_axis == t_axis

            if p_entry.get("conflict"):
                conflict_flagged = True

            accepted_points += 1
            err = abs(p_num - float(t_val))
            if is_log and t_val != 0.0:
                err_pct = 100.0 * err / abs(float(t_val))
            else:
                err_pct = 100.0 * err / max(span_eff, 1e-9)
            errors_units.append(err)
            errors_span_pct.append(err_pct)

            if p_entry.get("printed") is not None:
                printed_label_points += 1

            # Score raw measured geometry strictly — NEVER fabricate 0.0 when None!
            p_meas = p_entry.get("measured_number")
            if p_state == "zero":
                if p_meas is None:
                    label_only_zeros += 1
                else:
                    measured_zeros += 1
            if p_meas is not None:
                measured_points_evaluated += 1
                m_val = float(p_meas)
                m_err = abs(m_val - float(t_val))
                if is_log and t_val != 0.0:
                    m_err_pct = 100.0 * m_err / abs(float(t_val))
                else:
                    m_err_pct = 100.0 * m_err / max(span_eff, 1e-9)
                measured_errors_units.append(m_err)
                measured_errors_span_pct.append(m_err_pct)
                if axis_ok and not opposite_sign(m_val, float(t_val)) and m_err <= tol:
                    measured_correct_associated += 1

            unc = p_entry.get("uncertainty")
            if unc is not None:
                interval_total += 1
                if err <= float(unc) + 1e-6:
                    interval_hits += 1
                interval_widths_pct.append(200.0 * float(unc) / max(span_eff, 1e-9))

            sign_bad = opposite_sign(p_num, float(t_val))
            if not axis_ok:
                wrong_axis_points += 1
                disp = "wrong_axis"
            elif sign_bad:
                sign_errors += 1
                disp = "sign_error"
            elif err <= tol:
                correct_associated += 1
                disp = "correct"
            else:
                # Check if this predicted number matches a DIFFERENT truth series at this category
                swapped_target = None
                for other_ts in truth["series"]:
                    if norm_label(other_ts["name"]) != t_name:
                        ov = other_ts["values"][cat_idx]
                        if ov is not None:
                            otol, _, _ = point_tolerance(truth, other_ts, float(ov))
                            if abs(p_num - float(ov)) <= otol and not opposite_sign(p_num, float(ov)):
                                swapped_target = other_ts["name"]
                                break
                if swapped_target is not None:
                    demonstrable_swaps += 1
                    disp = "demonstrable_swap"
                else:
                    value_errors += 1
                    disp = "value_error"

            point_dispositions.append(
                {
                    "series": ts["name"],
                    "category": truth["categories"][cat_idx],
                    "truth": t_val,
                    "predicted": p_num,
                    "measured": p_meas,
                    "axis": p_axis,
                    "expected_axis": t_axis,
                    "disposition": disp,
                }
            )

    # Count unassigned marks strictly by unmatched non-missing predicted slots.
    pred_non_missing_slots: list[tuple[int, int]] = []
    for ps_idx, ps in enumerate(pred_series_list):
        for c_idx, e in enumerate(ps.get("values", [])):
            if e and e.get("state", "present") != "missing" and e.get("number") is not None:
                pred_non_missing_slots.append((ps_idx, c_idx))

    if series_abstained or axis_abstained:
        unassigned_marks = max(0, len(pred_non_missing_slots) - total_points)
    else:
        unassigned_marks = sum(
            1 for slot in pred_non_missing_slots if slot not in matched_pred_slots
        )
    extra_predictions = unassigned_marks
    invented_marks = extra_predictions

    review_items = (
        int(series_abstained)
        + int(axis_abstained)
        + int(conflict_flagged)
        + len(chart.get("warnings", []))
    )

    wholly_correct_reported = (
        not series_abstained
        and not axis_abstained
        and correct_associated == total_points
        and wrong_axis_points == 0
        and sign_errors == 0
        and demonstrable_swaps == 0
        and unreadable_series_name_points == 0
        and absent_series_points == 0
        and unassigned_marks == 0
        and unmatched_targets == 0
        and mz_correct == mz_checked
    )
    wholly_correct_measured = (
        not series_abstained
        and not axis_abstained
        and wrong_axis_points == 0
        and measured_correct_associated == measured_points_evaluated
        and (measured_points_evaluated + label_only_zeros) == total_points
    )
    wholly_correct = wholly_correct_reported and wholly_correct_measured

    return {
        "is_chart": True,
        "detected": True,
        "wholly_correct": wholly_correct,
        "wholly_correct_reported": wholly_correct_reported,
        "wholly_correct_measured": wholly_correct_measured,
        "total_points": total_points,
        "accepted_points": accepted_points,
        "correct_associated": correct_associated,
        "demonstrable_swaps": demonstrable_swaps,
        "unreadable_series_name_points": unreadable_series_name_points,
        "unreadable_series_value_hits": unreadable_series_value_hits,
        "unreadable_series_value_misses": unreadable_series_value_misses,
        "absent_series_points": absent_series_points,
        "wrong_axis_points": wrong_axis_points,
        "sign_errors": sign_errors,
        "value_errors": value_errors,
        "unassigned_marks": unassigned_marks,
        "abstained_series": series_abstained,
        "abstained_axis": axis_abstained,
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
        "label_only_zeros": label_only_zeros,
        "measured_zeros": measured_zeros,
        "printed_label_points": printed_label_points,
        "measured_errors_units": measured_errors_units,
        "measured_errors_span_pct": measured_errors_span_pct,
        "measured_median_err_units": round(statistics.median(measured_errors_units), 3)
        if measured_errors_units
        else None,
        "measured_max_err_units": round(max(measured_errors_units), 3)
        if measured_errors_units
        else None,
        "measured_median_err_pct": round(statistics.median(measured_errors_span_pct), 3)
        if measured_errors_span_pct
        else None,
        "measured_max_err_pct": round(max(measured_errors_span_pct), 3)
        if measured_errors_span_pct
        else None,
        "interval_hits": interval_hits,
        "interval_total": interval_total,
        "interval_coverage": round(interval_hits / interval_total, 4) if interval_total else None,
        "mean_interval_width_pct": round(statistics.mean(interval_widths_pct), 3)
        if interval_widths_pct
        else None,
        "missing_zero_checked": mz_checked,
        "missing_zero_correct": mz_correct,
        "conflict_expected": bool(truth.get("conflict_override")),
        "conflict_flagged": conflict_flagged,
        "point_dispositions": point_dispositions,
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
        "charts_wholly_correct_reported": sum(1 for r in chart_rows if r["wholly_correct_reported"]),
        "charts_wholly_correct_measured": sum(1 for r in chart_rows if r["wholly_correct_measured"]),
        "charts_abstained_series": sum(1 for r in chart_rows if r["abstained_series"]),
        "charts_abstained_axis": sum(1 for r in chart_rows if r["abstained_axis"]),
        "points_total": total_pts,
        "points_accepted": accepted_pts,
        "points_correct_associated": correct_pts,
        "full_population_acc": round(correct_pts / total_pts, 4) if total_pts else None,
        "accepted_only_acc": round(correct_pts / accepted_pts, 4) if accepted_pts else None,
        "demonstrable_swaps": sum(r["demonstrable_swaps"] for r in chart_rows),
        "unreadable_series_name_points": sum(r["unreadable_series_name_points"] for r in chart_rows),
        "unreadable_series_value_hits": sum(r["unreadable_series_value_hits"] for r in chart_rows),
        "unreadable_series_value_misses": sum(r["unreadable_series_value_misses"] for r in chart_rows),
        "absent_series_points": sum(r["absent_series_points"] for r in chart_rows),
        "wrong_axis_points": sum(r["wrong_axis_points"] for r in chart_rows),
        "sign_errors": sum(r["sign_errors"] for r in chart_rows),
        "value_errors": sum(r["value_errors"] for r in chart_rows),
        "unassigned_marks": sum(r["unassigned_marks"] for r in chart_rows),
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
        "label_only_zeros": sum(r["label_only_zeros"] for r in chart_rows),
        "measured_zeros": sum(r["measured_zeros"] for r in chart_rows),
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
        "schema": "gutenberg.score.v2",
        "summary": {g: summarize_group(rows) for g, rows in by_group.items()},
        "details": details,
    }
    text = json.dumps(report, indent=2)
    if args.out:
        args.out.write_text(text, encoding="utf-8")
    print(text)


if __name__ == "__main__":
    main()
