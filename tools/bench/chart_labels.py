"""How far the values that the chart reader measures are off.

Charts that print their numbers know the answer. The numbers are taken out of the page, the chart is read
from its geometry alone, and the measured values are compared with the reference tables of the benchmark.
The same page is also read as it is: the printed numbers are compared with the reference, and so are the
values that the program still had to measure.

  cargo build --release -p librarian-native --example chart_scenes
  cargo build --release -p librarian-charts --example decompile
  chart_scenes --pdfium LIBPDFIUM --out SCENES PAGES/*.pdf
  python tools/bench/chart_labels.py --decompile DECOMPILE --scenes SCENES --tests PAGES [--charts]

--tests holds the NAME.test.json files with metadata.chart_tables. Only tables with data_labels_shown count.
A reference table is compared with one chart of the page; where several fit equally well, it is left out."""
import argparse, collections, json, pathlib, re, subprocess, tempfile


def norm(text):
    return re.sub(r"[\W_]+", "", (text or "").lower())


def number(text):
    text = (text or "").replace("\u2212", "-").replace("\u2013", "-").strip()
    match = re.fullmatch(r"[^\d\-+.]{0,3}([-+]?[\d,]*\.?\d+)\s*[^\d]{0,4}", text.strip("()"))
    if not match:
        return None
    try:
        value = float(match[1].replace(",", ""))
    except ValueError:
        return None
    return -value if text.startswith("(") and text.endswith(")") else value


def unit(text):
    match = re.search(r"\.(\d+)", text)
    return 10.0 ** -len(match[1]) if match else 1.0


def solve(program, files):
    out = {}
    for at in range(0, len(files), 200):
        run = subprocess.run([program, *map(str, files[at : at + 200])], capture_output=True, text=True, check=True)
        for line in filter(None, run.stdout.split("\n")):
            page = json.loads(line)
            out[pathlib.Path(page["page"]).stem] = page["charts"]
    return out


def hide(scene, charts, tables):
    """The scene without the numbers of the tables. Words of axes, names and titles stay."""
    keep = set()
    for chart in charts:
        for axis in chart.get("axes", []):
            keep |= set(axis.get("words", [])) | set((axis.get("title") or {}).get("words", []))
        labels = [chart.get("title")] + [s.get("name") for s in chart["series"]]
        labels += [x for c in chart["categories"] for x in (c["label"], c.get("group"))]
        for label in labels:
            keep |= set((label or {}).get("words", []))
    values = {abs(number(v)) for t in tables for s in t["series"] for v in s["values"] if number(v) is not None}
    known = lambda w: number(w["text"]) is not None and abs(number(w["text"])) in values
    return scene | {"words": [w for w in scene["words"] if w["id"] in keep or not known(w)]}


def pairs(chart, table):
    """Values of a chart with their references, and whether the only series was taken without a name."""
    places, out, loose = {}, [], False
    for i, category in enumerate(chart["categories"]):
        places.setdefault(norm(category["label"]["text"]), i)
    for series in table["series"]:
        own = [s for s in chart["series"] if norm((s.get("name") or {}).get("text")) == norm(series["name"])]
        if not own and len(table["series"]) == len(chart["series"]) == 1:
            own, loose = chart["series"], True
        for category, text in zip(table["categories"], series["values"]):
            i, true = places.get(norm(category)), number(text)
            if own and i is not None and true is not None and own[0]["values"][i]:
                value = own[0]["values"][i]
                out.append((value["number"], true, text, value["source"], f"{category[:18]}/{series['name'][:18]}", own[0]["kind"]))
    return out, loose


def compare(charts, truth):
    rows, unsure = [], 0
    for name, tables in truth.items():
        found = []
        for k, table in enumerate(tables):
            for c, chart in enumerate(charts.get(name, [])):
                got, loose = pairs(chart, table)
                if got:
                    # Panels with the same names: the title decides, then the place on the page.
                    own, ref = norm((chart.get("title") or {}).get("text")), norm(table.get("title"))
                    first = norm(table["series"][0]["name"])
                    title = bool(own and (ref and (own in ref or ref in own) or first == own))
                    found.append(((title, len(got), not loose, -abs(c - k)), k, c, got))
        tables_done, charts_done = set(), set()
        for key, k, c, got in sorted(found, key=lambda x: x[0], reverse=True):
            if k in tables_done or c in charts_done:
                continue
            tables_done.add(k)
            charts_done.add(c)
            twin = any(q[1] == k and q[2] != c and q[2] not in charts_done and q[0][:3] == key[:3] for q in found)
            if twin and not key[0]:
                unsure += 1
                continue
            rows += [(*g, (name, k)) for g in got]
    return rows, unsure


def off(row, share, rounding):
    return abs(row[0] - row[1]) > share * abs(row[1]) + (0.5005 * unit(row[2]) if rounding else 0)


def report(title, rows, unsure, charts):
    of = lambda some, test: f"{100 * sum(map(test, some)) / max(1, len(some)):.1f} %"
    printed = [r for r in rows if r[3] == "printed"]
    measured = [r for r in rows if r[3] == "measured"]
    print(f"{title}: {len(rows)} values compared, {unsure} tables left out because several charts fit")
    print(f"  printed {len(printed)}, different from the reference {of(printed, lambda r: off(r, 0.005, False))}")
    print(f"  measured {len(measured)} in {len({r[6] for r in measured})} charts")
    for share in (0.02, 0.05, 0.20):
        print(f"    off by more than {share:.0%} and the rounding of the label: {of(measured, lambda r: off(r, share, True))}")
    for kind in sorted({r[5] for r in measured}):
        some = [r for r in measured if r[5] == kind]
        print(f"      {kind}: {sum(off(r, 0.02, True) for r in some)} of {len(some)} off by more than 2 %")
    if charts:
        bad = collections.defaultdict(list)
        for r in rows:
            if off(r, 0.02, True):
                bad[r[6]].append(f"{r[4]} {r[0]:g} for {r[2]}")
        for (name, k), some in sorted(bad.items(), key=lambda x: -len(x[1])):
            print(f"    {name} table {k + 1}, {len(some)}:", "; ".join(some[:5]))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--decompile", required=True)
    parser.add_argument("--scenes", type=pathlib.Path, required=True)
    parser.add_argument("--tests", type=pathlib.Path, required=True)
    parser.add_argument("--charts", action="store_true", help="list the charts with differences")
    args = parser.parse_args()
    truth = {}
    for path in sorted(args.scenes.glob("*.json")):
        test = args.tests / f"{path.stem}.test.json"
        if test.exists():
            tables = json.loads(test.read_text())["metadata"].get("chart_tables", [])
            if tables := [t for t in tables if t.get("data_labels_shown")]:
                truth[path.stem] = tables
    shown = solve(args.decompile, [args.scenes / f"{n}.json" for n in truth])
    report("as it is", *compare(shown, truth), args.charts)
    with tempfile.TemporaryDirectory() as folder:
        for name, tables in truth.items():
            scene = json.loads((args.scenes / f"{name}.json").read_text())
            (pathlib.Path(folder) / f"{name}.json").write_text(json.dumps(hide(scene, shown.get(name, []), tables)))
        hidden = solve(args.decompile, [pathlib.Path(folder) / f"{n}.json" for n in truth])
    report("without the printed numbers", *compare(hidden, truth), args.charts)


if __name__ == "__main__":
    main()
