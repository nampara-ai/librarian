"""Independent ledger ownership scoring from coordinates and emitted record anchors."""

from collections import Counter, defaultdict

from create import PAINTS, canonical, within


def identify(cells, words):
    out = []
    for w in words:
        b = w["bbox"]
        x, y = b["x"] + b["w"] / 2, b["y"] + b["h"] / 2
        matches = [i for i, c in enumerate(cells) if within(c["box"], x, y)]
        if len(matches) > 1:
            raise ValueError("Ambiguous word center")
        out.append(matches[0] if matches else -1)
    return out


def owners(observed, anchor, sources):
    words = observed.get(tuple(anchor), {}).get("words", [])
    if any(i < 0 or i >= len(sources) for i in words):
        raise ValueError("Invalid word reference")
    return {sources[i] for i in words}


def attribution(expected, observed, sources, anchors, texts, cells):
    """A full path requires ordered text and the exact originating source cells."""
    refs = [owners(observed, a, sources) for a in anchors]
    origins = set().union(*refs)
    if origins.difference(expected):
        return "wrong"
    if len(refs) != len(expected) or not all(refs):
        return "missing"
    if refs != [{i} for i in expected]:
        return "wrong"
    if [canonical(cells[i]["text"]) for i in expected] != [canonical(v) for v in texts]:
        return "missing"
    return "exact"


def judge(target, cells, observed, sources, headers, row, figure, refs):
    c = cells[target]
    errors = set()
    if refs != {target}:
        errors.add("mixed_amount")
    if figure["decimal"] != c["decimal"] or figure.get("symbol") is not None:
        errors.add("value")
    addr = (row["row"], row["label_col"])
    label = attribution(
        [c["label"]], observed, sources, [addr], [observed.get(addr, {}).get("text", "")], cells
    )
    col = headers[figure["col"]]
    anchors = col["header_cells"]
    head = attribution(c["heads"], observed, sources, anchors, col["path"], cells)
    if not anchors:
        head = "missing"
    elif list(anchors[-1]) != list(figure["header"]):
        head = "wrong"
    if label != "exact":
        errors.add(label + "_row")
    if head != "exact":
        errors.add(head + "_header")
    if (row["row"], figure["col"]) != (c["r"], c["c"]):
        errors.add("address")
    if c["subtotal"] and row["role"] != "total":
        errors.add("total_role")
    return errors


def classify(candidates):
    if not candidates:
        return "omitted", set()
    errors = set().union(*candidates)
    if len(candidates) > 1:
        errors.add("duplicate")
    if errors.intersection(("mixed_amount", "wrong_row", "wrong_header", "duplicate")):
        return "wrong_owner", errors
    if "value" in errors:
        return "wrong_value", errors
    if errors.intersection(("missing_row", "missing_header")):
        return "incomplete", errors
    return "exact", errors


def structural_check(design, observed, sources, hits):
    """Whole nonempty printed cell, exact address, text and spans."""
    for addr, actual in observed.items():
        refs = owners(observed, addr, sources)
        if len(refs) != 1 or -1 in refs:
            continue
        i = next(iter(refs))
        c = design["cells"][i]
        if addr != (c["r"], c["c"]):
            continue
        if (actual.get("rowspan", 1), actual.get("colspan", 1)) != (c["rs"], c["cs"]):
            continue
        if canonical(actual["text"]) == canonical(c["text"]):
            hits[i] += 1


def evaluate(design, words, tables):
    cells = design["cells"]
    amounts = {i for i, c in enumerate(cells) if "decimal" in c}
    positive = bool(design["tables"])
    count = Counter(
        pages=1,
        exact=0,
        incomplete=0,
        wrong_owner=0,
        wrong_value=0,
        omitted=0,
        emitted_figures=0,
        untraced_figures=0,
        targets=len(amounts),
        expected_tables=len(design["tables"]),
        emitted_tables=len(tables),
        control_pages=int(not positive),
        control_pages_with_tables=int(not positive and bool(tables)),
    )
    sources = identify(cells, words)
    hits = Counter()
    candidates = defaultdict(list)
    memberships = defaultdict(set)
    for k, t in enumerate(tables):
        if t["page"] != 1:
            raise ValueError("Expected one page")
        observed = {(c["row"], c["col"]): c for r in t["records"] for c in r["cells"]}
        structural_check(design, observed, sources, hits)
        source_ids = set().union(*(owners(observed, a, sources) for a in observed))
        table_ids = {cells[i]["t"] for i in source_ids if i >= 0}
        count["merged_tables"] += int(len(table_ids) > 1)
        count["unmatched_tables"] += int(not table_ids)
        for i in table_ids:
            memberships[i].add(k)
        headers = {col["col"]: col for col in t["columns"]}
        for row in t["records"]:
            for figure in row["figures"]:
                count["emitted_figures"] += 1
                refs = set().union(
                    *(owners(observed, (row["row"], col), sources) for col in figure["parts"])
                )
                ids = refs.intersection(amounts)
                count["untraced_figures"] += int(not ids)
                for i in ids:
                    candidates[i].append(
                        judge(i, cells, observed, sources, headers, row, figure, refs)
                    )
    count["absent_tables"] += len(design["tables"]) - len(memberships)
    count["split_tables"] += sum(len(m) > 1 for m in memberships.values())
    for i, c in enumerate(cells):
        if canonical(c["text"]):
            count["printed_cells"] += 1
            count["exact_cells"] += int(hits[i] == 1)
            if c["cs"] > 1 or c["rs"] > 1:
                count["span_cells"] += 1
                count["exact_span_cells"] += int(hits[i] == 1)
    outcomes = {}
    for i in sorted(amounts):
        c = cells[i]
        status, errors = classify(candidates[i])
        outcomes[i] = status
        count[status] += 1
        count["exact_at_address"] += int(status == "exact" and "address" not in errors)
        for e in errors:
            count["flag_" + e] += 1
        for group, active in (
            ("negative", c["decimal"].startswith("-")),
            ("wrapped", "\n" in cells[c["label"]]["text"]),
            ("totals", c["subtotal"]),
        ):
            if active:
                count[group + "_targets"] += 1
                count[group + "_exact"] += int(status == "exact")
                if group == "totals":
                    count["totals_exact_with_role"] += int(
                        status == "exact" and "total_role" not in errors
                    )
    if positive:
        count["fully_exact_pages"] += int(
            count["exact"] == count["targets"]
            and not count["untraced_figures"]
            and not count["split_tables"]
            and not count["merged_tables"]
            and not count["absent_tables"]
            and not count["unmatched_tables"]
        )
    return count, outcomes


def aggregate(pages):
    total = Counter()
    cases = defaultdict(Counter)
    paints = defaultdict(Counter)
    groups = defaultdict(Counter)
    for case, paint, counts, outcomes in pages.values():
        total.update(counts)
        cases[case].update(counts)
        paints[paint].update(counts)
        for i, status in outcomes.items():
            groups[(case, i)][status] += 1
    across = Counter()
    for counts in groups.values():
        if counts.total() != len(PAINTS):
            raise ValueError("Incomplete paired design")
        n = counts["exact"]
        across[
            "stable_exact" if n == len(PAINTS) else "never_exact" if n == 0 else "sometimes_exact"
        ] += 1
        if counts["wrong_owner"]:
            across["ever_wrong_owner"] += 1
    scores = [v["exact"] / v["targets"] for v in cases.values() if v["targets"]]
    return {
        "all": total,
        "by_design": cases,
        "by_paint": paints,
        "across_paints": across,
        "macro_design_exact": sum(scores) / len(scores),
    }


def compare(left, right):
    transitions = Counter()
    designs = defaultdict(Counter)
    if left.keys() != right.keys():
        raise ValueError("Different source manifests")
    degraded = Counter()
    for p, (case, paint, c1, a) in left.items():
        case2, paint2, c2, b = right[p]
        for metric in (
            "control_pages_with_tables",
            "untraced_figures",
            "unmatched_tables",
            "split_tables",
            "merged_tables",
            "absent_tables",
        ):
            degraded[metric] += int(c2[metric] > c1[metric])
        if (case, paint) != (case2, paint2) or a.keys() != b.keys():
            raise ValueError("Different targets")
        for i, status in a.items():
            transitions[status + "_to_" + b[i]] += 1
            designs[case]["gained_exact"] += int(status != "exact" and b[i] == "exact")
            designs[case]["lost_exact"] += int(status == "exact" and b[i] != "exact")
    gains = sum(v["gained_exact"] for v in designs.values())
    losses = sum(v["lost_exact"] for v in designs.values())
    new_errors = sum(
        transitions[a + "_to_" + b]
        for a in ("omitted", "incomplete", "wrong_owner", "wrong_value", "exact")
        for b in ("wrong_owner", "wrong_value")
        if a != b
    )
    clean = gains > 0 and losses == 0 and new_errors == 0 and degraded.total() == 0
    return {
        "transitions": transitions,
        "exact_changes": designs,
        "pages_worse": degraded,
        "new_error_statuses": new_errors,
        "gained_exact": gains,
        "lost_exact": losses,
        "clean_gain": clean,
    }
