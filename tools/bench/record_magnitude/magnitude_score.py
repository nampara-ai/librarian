"""Pair signed quantity predictions against predeclared cell, label and path evidence."""

from collections import Counter, defaultdict
from decimal import Decimal, InvalidOperation


def norm(s):
    return " ".join(s.split())


def ordinary(report):
    for table in report["tables"]:
        columns = {c["col"]: c for c in table["columns"]}
        for row in table["records"]:
            texts = {c["col"]: c["text"] for c in row["cells"]}
            label_col = row.get("label_col")
            for figure in row["figures"]:
                col = figure["col"]
                yield {
                    "element": table["element"],
                    "page": table["page"],
                    "row": row["row"],
                    "col": col,
                    "label_col": label_col,
                    "label": texts.get(label_col, ""),
                    "path": columns.get(col, {}).get("path", []),
                    "raw": texts.get(col, ""),
                    "decimal": figure["decimal"],
                    "scale": 2,
                }


def assess(doc, report, experiment):
    grid = doc["grid"]
    tables = report["tables"]
    element = tables[0]["element"] if len(tables) == 1 else None
    facts = {}
    controls = {}
    for r, row in enumerate(grid):
        for c, (raw, kind, decimal) in enumerate(row):
            if kind == "quantity":
                facts[r, c] = (norm(row[0][0]), norm(grid[0][c][0]), raw, decimal)
            else:
                controls[r, c] = kind
    out = {"tables": 1, "facts": len(facts), "controls": len(controls)}
    for kind, count in Counter(controls.values()).items():
        out["controls_" + kind] = count
    for scale, count in Counter(
        len(t[-1].partition(".")[2]) for t in facts.values()
    ).items():
        out["facts_scale" + str(scale)] = count
    sets = {}
    for arm, predictions in [("figures", ordinary(report)), ("experiment", experiment)]:
        hits, exact = set(), set()
        stats = Counter()
        for p in predictions:
            label = norm(p["label"])
            path = [norm(s) for s in p["path"]]
            if p["label_col"] is None or not label or not any(path):
                stats["unlinked"] += 1
                continue
            stats["claims"] += 1
            key = p["row"], p["col"]
            where = element is not None and p["element"] == element and p["page"] == 1
            if not where:
                stats["fp_structure"] += 1
                continue
            if key not in facts:
                stats["fp_" + controls.get(key, "outside")] += 1
                continue
            want_label, want_path, raw, printed = facts[key]
            if p["label_col"] != 0 or label != want_label or path != [want_path]:
                stats["fp_link"] += 1
                continue
            try:
                value = Decimal(p["decimal"])
                equal = value.is_finite() and value == Decimal(printed)
            except (InvalidOperation, TypeError, ValueError):
                equal = False
            if not equal:
                stats["fp_value"] += 1
                continue
            if key in hits:
                stats["fp_duplicate"] += 1
            hits.add(key)
            scale = len(printed.partition(".")[2])
            if p["decimal"] == printed and p["scale"] == scale and p["raw"] == raw:
                exact.add(key)
        for name, keys in [("numeric", hits), ("strict", exact)]:
            stats[name + "_tp"] = len(keys)
            stats[name + "_fp"] = stats["claims"] - len(keys)
            stats[name + "_fn"] = len(facts) - len(keys)
            stats[name + "_perfect_tables"] = int(
                stats["claims"] == len(keys) == len(facts)
            )
            for key in keys:
                scale = len(facts[key][-1].partition(".")[2])
                stats[f"{name}_tp_scale{scale}"] += 1
            sets[name, arm] = keys
        assert (
            sum(v for k, v in stats.items() if k.startswith("fp_"))
            == stats["numeric_fp"]
        )
        out.update({arm + "_" + k: v for k, v in stats.items()})
    for name in ("numeric", "strict"):
        a, b = sets[name, "figures"], sets[name, "experiment"]
        out.update(
            {
                name + "_both": len(a & b),
                name + "_figures_only": len(a - b),
                name + "_experiment_only": len(b - a),
                name + "_neither": len(facts) - len(a | b),
            }
        )
    return out


def summarize(documents):
    buckets = defaultdict(Counter)
    for doc, result in documents:
        family = doc["family"]
        buckets[family].update(result)
        for key in ("domain", "profile", "stub"):
            buckets[f"{family}/{key}/{doc[key]}"].update(result)
    totals = {}
    for group in sorted(buckets):
        stats = buckets[group]
        for arm in ("figures", "experiment"):
            for name in ("numeric", "strict"):
                prefix = f"{arm}_{name}_"
                tp = stats[prefix + "tp"]
                claims = stats[arm + "_claims"]
                truth = stats["facts"]
                stats[prefix + "precision"] = tp / claims if claims else None
                stats[prefix + "recall"] = tp / truth if truth else None
                stats[prefix + "f1"] = (
                    2 * tp / (claims + truth) if claims + truth else None
                )
        totals[group] = dict(stats)
    return totals
