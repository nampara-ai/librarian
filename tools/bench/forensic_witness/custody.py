"""Verify lookup evidence independently of the producer's table election."""

import sys
from collections import defaultdict
from itertools import groupby, pairwise
from pathlib import Path
from statistics import median

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "forensic_instances"))
import ledger  # noqa: E402

physical = ledger.reader.physical


class Paper:
    def __init__(self, page):
        self.page = page
        self.words = page["words"]
        self.lines, self.which = ledger.bridge.geometry.row_index(page)
        self.place = {w.i: j for line in self.lines for j, w in enumerate(line)}

    def context(self, table):
        # A scale is material even if every signed digit is correct.
        ids = table["context_word_ids"]
        if any(self.words[i].get("origin") != "native" for i in ids):
            return False
        lines = [
            physical.PAGE.sub("", ledger.reader.bound(self.page, list(group))).strip()
            for _, group in groupby(ids, key=self.which.__getitem__)
        ]
        unit = [s for s in lines if physical.SCALE.search(s)]
        titles = (" | ".join(lines), " | ".join(s for s in lines if not physical.SCALE.search(s)))
        return table["title"] in titles and table["unit"] == " | ".join(unit)

    def year_row(self, table):
        years, bad = ledger.dates(table, self.page)
        if bad:
            return False
        if not years:
            # Mixed period grids keep their full path and do not acquire an annual claim.
            return True
        ids = [
            next(i for g in groups for i in g if ledger.annual([self.words[i]["text"]]) == yr)
            for groups, yr in zip(table["header_word_ids"], years, strict=True)
        ]
        if any(self.words[i].get("origin") != "native" for i in ids):
            return False
        xs, ys, heights = zip(*(ledger.point(self.words[i]) for i in ids), strict=True)
        if max(ys) - min(ys) > median(heights):
            return False
        if len(xs) > 1:
            pitch = min(b - a for a, b in pairwise(xs))
            if pitch <= 0 or any(
                abs(a - b) >= pitch / 2 for a, b in zip(xs, table["positions"], strict=True)
            ):
                return False
            if len({int(a) < int(b) for a, b in pairwise(years)}) > 1:
                return False
        if table["page"] == table["header_page"]:
            body = {
                i
                for r in table["rows"]
                for g in [r["label_word_ids"], r["ordinal_word_ids"], *r["word_ids"]]
                for i in g
            }
            if set(ids) & body or any(ledger.point(self.words[i])[1] <= max(ys) for i in body):
                return False
        return True

    def fault(self, label, ids, bounds=()):
        # A footnote alone cannot establish a baseline for an alphabetic label.
        text = [i for i in label if any(c.isalpha() for c in self.words[i]["text"])]
        digits = [
            ledger.point(self.words[i])
            for i in ids
            if any(c.isdigit() for c in self.words[i]["text"])
        ]
        if not digits:
            return "missing_digits"
        x, y, h = (median(col) for col in zip(*digits, strict=True))
        if not any(
            a < x and abs(b - y) <= max(h, c)
            for a, b, c in (ledger.point(self.words[i]) for i in text or label)
        ):
            # Some leaders occupy their own full line directly below the description.
            mark = label[-1] if label else None
            if mark is None or not text:
                return "label_body"
            top = self.which[mark]
            end = self.words[mark]
            if (
                len(end["text"]) < 6
                or set(end["text"]) != {"."}
                or top != self.which[ids[0]]
                or self.place[mark] != 0
                or self.which[text[-1]] + 1 != top
                or self.lines[top - 1][-1].i != text[-1]
                or abs(self.lines[top - 1][0].left - self.lines[top][0].left)
                > self.lines[top][0].em
                or y - self.lines[top - 1][-1].y > 2 * self.lines[top][0].em
            ):
                return "label_body"
        # A narrow figure can be centered far from its detached opening parenthesis.
        # Inspect immediate physical neighbors, preserving original numeric spelling.
        if len({self.which[i] for i in ids}) != 1:
            return "split_evidence"
        line = self.lines[self.which[ids[0]]]
        a, b = min(self.place[i] for i in ids), max(self.place[i] for i in ids)
        if [w.i for w in line[a : b + 1]] != ids:
            return "noncontiguous_amount"
        left = line[a - 1].t if a else ""
        right = line[b + 1].t if b + 1 < len(line) else ""
        if left == "(" or right == ")":
            return "omitted_parenthesis"
        # A leading or trailing minus can stand several spaces from the amount.
        # The same mark in an adjacent empty lane can denote missing data.
        # Hold a possible omission inside this cell. Never infer a replacement.
        if len(bounds) == 2:
            lo, hi = bounds
            for pos in (a - 1, b + 1):
                if 0 <= pos < len(line):
                    token = line[pos]
                    if token.t.translate(physical.NEG) == "-" and lo < token.left < token.r < hi:
                        return "omitted_minus"
        return None


def audit(doc, report, h):
    """Build from a verified layout on each import. Preserve the upstream projection."""
    result = ledger.build(doc, report, h)
    pages = {p["number"]: p for p in doc["pages"]}
    papers = {}

    def sheet(n):
        if n not in papers:
            papers[n] = Paper(pages[n])
        return papers[n]

    tables = report["tables"]
    grouped = defaultdict(list)
    for t in tables:
        grouped[t["page"]].append(t)
    issues = defaultdict(list)
    for t in tables:
        flags = issues[t["id"]]
        if not sheet(t["page"]).context(t):
            flags.append("context_text")
        if not sheet(t["header_page"]).year_row(t):
            flags.append("period_evidence")
        if t["header_page"] != t["page"]:
            previous = grouped[t["header_page"]]
            if (
                t["header_page"] != t["page"] - 1
                or not previous
                or previous[-1]["header_page"] != t["header_page"]
                or previous[-1]["header_word_ids"] != t["header_word_ids"]
                or "carried_header" not in t["review"]
            ):
                flags.append("unbound_continuation")
            elif "balanced_continuation" in t["review"]:
                proof = ledger.roll.witness([previous[-1], t], pages)
                if not proof or t.get("page_subtotal") != proof:
                    flags.append("unproved_subtotal")
            elif "bracketed_years" in t["review"]:
                following = grouped[t["page"] + 1]
                if (
                    not following
                    or [ledger.annual(g) for g in following[0]["columns"]]
                    != [ledger.annual(g) for g in t["columns"]]
                    or not sheet(t["page"] + 1).year_row(following[0])
                    or t.get("next_heading") != [t["page"] + 1, following[0]["header_word_ids"]]
                ):
                    flags.append("unbound_bracket")
        meta = result["tables"][t["id"]]
        meta["review"] = [*meta["review"], *flags]
    by_id = {t["id"]: t for t in tables}
    for row in result["rows"]:
        paper = sheet(row["page"])
        edges = by_id[row["table"]]["rows"][row["row"]].get("edges") or ()
        for cell in row["cells"]:
            cell["review"].extend(issues[row["table"]])
            j = cell["column"]
            fault = paper.fault(row["label_words"], cell["words"], edges[j : j + 2])
            if fault:
                cell["review"].append(fault)
    return result
