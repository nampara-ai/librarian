#!/usr/bin/env python3
"""Checks that a chart's zero and a chart's missing value stay apart.

  chart_zero.py make OUT [--web NODE_MODULES] [--only PROGRAM,...] [--chrome PATH] [--soffice PATH]
  chart_zero.py score OUT LAYOUT_FOLDER [--list]

`make` draws the same table again and again: two departments, five quarters,
one value that is zero, one that is missing, or both; with the value labels on
or off; as single, grouped, horizontal and stacked bars and around an axis in
the middle; with matplotlib, LibreOffice, ECharts, Vega-Lite and Plotly. The
pages of `witness` add the forms in which a zero can be seen: a short stroke on
the baseline, a printed 0, both, or neither. The pages of `decoy` have a value
missing and a 0 near its place that means something else. It writes one PDF for
each program and `truth.json` with the state of every value.

Parse the PDFs with JSON output into LAYOUT_FOLDER. `score` compares the states:
a value that is read as zero although it is missing is `invented`, a zero that
is left empty is `lost`. A zero that is neither drawn nor printed cannot be
known; its state is `silent`, and an empty cell is the right answer. This holds
for the web programs without value labels: they draw a bar of no height, but
Chrome leaves it out of the PDF. Plotly also prints no 0 in stacked bars. The
JSON must say `zero_or_missing` for the empty entries of such a series; if it
says `missing`, the value counts as `claimed`.

The case of a printed zero with a stroke on the baseline beside a missing value
comes from the raster chart suite on the branch gutenberg/raster-charts
(case_03 of tools/bench/raster_charts/generate_cases.py).

Needs what chart_synth.py needs.
"""
import argparse
import collections
import html
import json
import random
import sys
from pathlib import Path

import chart_synth as synth

QUARTERS = ["Q1", "Q2", "Q3", "Q4", "Q5"]
NAMES = ["Foundry", "Machining"]
VALUES = [[142.3, 118.7, 96.4, 168.4, 124.4], [88.3, 131.9, 74.6, 118.5, 92.5]]
FORMS = ["bar", "grouped", "groupedh", "stacked", "negative"]
STATES = ["zero", "missing", "both"]
ZERO, GONE = (0, 1), (-1, 2)  # series and category of the zero and of the missing value


def table(form, state):
    many = 1 if form in ("bar", "negative") else 2
    rows = [list(v) for v in VALUES[:many]]
    if form == "negative":
        rows[0][3] *= -1
    if state != "missing":
        rows[ZERO[0]][ZERO[1]] = 0
    if state != "zero":
        rows[GONE[0]][GONE[1]] = None
    return rows


def spec(form, state, labels, n):
    return {
        "kind": form,
        "title": "Quarterly production",
        "categories": QUARTERS,
        "series": [{"name": a, "values": b} for a, b in zip(NAMES, table(form, state))],
        "labels": labels,
        "digits": 1,
        "inks": synth.INKS[n % len(synth.INKS)],
        "grid": n % 2 == 0,
        "markers": False,
        "every": 1,
        "state": state,
    }


def states(one):
    return [["missing" if v is None else "zero" if v == 0 else "value" for v in s["values"]] for s in one["series"]]


def matplotlib_pages(specs, out):
    from matplotlib.backends.backend_pdf import PdfPages

    with PdfPages(out) as book:
        for one in specs:
            draw(book, one, "natural", "all" if one["labels"] else "none")


def draw(book, one, mark, print_, flat=False, extra=None):
    """One chart. `mark`: how a zero is drawn (natural, stroke, none). `print_`: which values are printed (all, zero, none)."""
    import matplotlib

    matplotlib.use("pdf")
    import matplotlib.pyplot as plt

    plt.rcParams["pdf.fonttype"] = 42
    flat = flat or synth.flat(one)
    piled = synth.piled(one)
    fig, ax = plt.subplots(figsize=(6.4, 4.0))
    wide = 0.7 if piled else 0.8 / len(one["series"])
    low = [0.0] * len(one["categories"])
    for i, s in enumerate(one["series"]):
        shift = 0 if piled else (i - (len(one["series"]) - 1) / 2) * wide
        for k, v in enumerate(s["values"]):
            at = k + shift
            label = s["name"] if k == 0 else None
            if v is None or v == 0 and mark == "none":
                if k == 0:
                    ax.bar([0], [float("nan")], label=label, color=one["inks"][i])
            elif v == 0 and mark == "stroke":
                ends, base = [at - wide * 0.45, at + wide * 0.45], [0, 0]
                ax.plot(*((base, ends) if flat else (ends, base)), color=one["inks"][i], linewidth=2.4, solid_capstyle="butt", zorder=4)
            else:
                (ax.barh if flat else ax.bar)([at], [v], wide * 0.95, color=one["inks"][i], label=label, **{"left" if flat else "bottom": low[k] if piled else 0})
            if v is not None and (print_ == "all" or print_ == "zero" and v == 0):
                end = low[k] + v if piled else v
                text = "0" if v == 0 else f"{v:.1f}"
                where, gap = ((end, at), (4, 0)) if flat else ((at, end), (0, 3 if v >= 0 else -9))
                ax.annotate(text, where, textcoords="offset points", xytext=gap, ha="left" if flat else "center", va="center" if flat else "bottom", fontsize=8)
            low[k] += v or 0
    ticks = range(len(one["categories"]))
    (ax.set_yticks if flat else ax.set_xticks)(ticks, one["categories"])
    if flat:
        ax.invert_yaxis()
    ax.set_title(one["title"])
    ax.grid(one["grid"], axis="x" if flat else "y")
    ax.set_axisbelow(True)
    if len(one["series"]) > 1:
        ax.legend(loc="upper right")
        (ax.set_xlim if flat else ax.set_ylim)(0, 210 if not piled else 340)
    if extra:
        extra(ax, one)
    fig.tight_layout()
    book.savefig(fig)
    plt.close(fig)


def witnesses(out):
    from matplotlib.backends.backend_pdf import PdfPages

    done = []
    with PdfPages(out) as book:
        for flat in (False, True):
            for form in ("bar", "grouped"):
                for mark in ("stroke", "natural", "none"):
                    for print_ in ("zero", "none"):
                        one = spec(form, "both", False, len(done))
                        one["case"] = f"{form}{' flat' if flat else ''}, zero drawn {mark}, printed {print_}"
                        if mark == print_ == "none":
                            one["silent"] = True
                        draw(book, one, mark, print_, flat)
                        done.append(one)
    return done


def decoys(out):
    from matplotlib.backends.backend_pdf import PdfPages

    def middle_axis(ax, one):
        ax.spines["left"].set_position(("data", 2.0))
        ax.spines["right"].set_visible(False)
        ax.spines["top"].set_visible(False)

    def data_table(ax, one):
        ax.set_xticks([])
        rows = [["\u2013" if v is None else "0" if v == 0 else f"{v:.1f}" for v in s["values"]] for s in one["series"]]
        ax.table(cellText=rows, rowLabels=NAMES[: len(rows)], colLabels=one["categories"], loc="bottom")

    def foot_mark(ax, one):
        ax.annotate("0)", (2, 0), textcoords="offset points", xytext=(0, 30), ha="center", fontsize=6)
        ax.annotate("0) not surveyed", (0, 0), xycoords="axes fraction", textcoords="offset points", xytext=(0, -34), fontsize=6)

    def far_zero(ax, one):
        ax.annotate("0 accidents", (2, 0), textcoords="offset points", xytext=(0, 45), ha="center", fontsize=8)

    done = []
    with PdfPages(out) as book:
        for name, form, state, printed, extra, names in [
            ("axis in the middle", "bar", "missing", "none", middle_axis, None),
            ("category called 0", "bar", "missing", "none", None, ["-2", "-1", "0", "1", "2"]),
            ("category called 0, values printed", "bar", "missing", "all", None, ["-2", "-1", "0", "1", "2"]),
            ("data table below", "grouped", "both", "none", data_table, None),
            ("foot mark", "bar", "missing", "none", foot_mark, None),
            ("sentence with a 0", "bar", "missing", "none", far_zero, None),
            ("zero of the neighbour, printed", "grouped", "beside", "zero", None, None),
            ("zero of the neighbour, all printed", "grouped", "beside", "all", None, None),
        ]:
            for mark in ("natural", "none") if state == "beside" else ("natural",):
                one = spec(form, "missing" if state == "beside" else state, False, len(done))
                if state == "beside":
                    one["series"][0]["values"][GONE[1]] = 0
                one["categories"] = names or one["categories"]
                one["case"] = f"{name}, zero drawn {mark}"
                draw(book, one, mark, printed, extra=extra)
                done.append(one)
    return done


def make(args):
    out = Path(args.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    truth = {}
    specs = [spec(f, s, on, i) for i, (f, s, on) in enumerate((f, s, on) for f in FORMS for on in (False, True) for s in STATES)]
    for program in ["matplotlib", "office", "witness", "decoy"] + (["echarts", "vega", "plotly"] if args.web else []):
        if args.only and program not in args.only.split(","):
            continue
        path, rng, own = out / f"{program}.pdf", random.Random(program), json.loads(json.dumps(specs))
        if program == "matplotlib":
            matplotlib_pages(own, path)
        elif program == "witness":
            own = witnesses(path)
        elif program == "decoy":
            own = decoys(path)
        elif program == "office":
            synth.office_charts(own, path, rng, args.soffice)
        else:
            synth.web_charts(own, path, rng, program, args.web, args.chrome)
        for one in own:
            # Chrome leaves a rectangle without height out of the PDF.
            printed = one["labels"] and (program, one["kind"]) != ("plotly", "stacked")
            if program in ("echarts", "vega", "plotly") and not printed:
                one["silent"] = True
            one["states"] = [[("silent" if s == "zero" and one.get("silent") else s) for s in row] for row in states(one)]
        truth[program] = own
        print(program, len(own), "charts")
    (out / "truth.json").write_text(json.dumps(truth, indent=1))


def read(charts, name, category, single):
    """What the output says about one value, and about the empty entries of its series."""
    empty = None
    for chart in charts:
        for s in chart["series"]:
            if not (single or synth.plain(name) in synth.plain((s.get("name") or {}).get("text"))):
                continue
            empty = s.get("empty")
            for row, value in zip(chart["categories"], s["values"]):
                if row["label"]["text"].replace("\u2212", "-").strip() == category and value:
                    return synth.number(value["text"]), empty
    return None, empty


def score(args):
    truth = json.loads((Path(args.out) / "truth.json").read_text())
    total = collections.defaultdict(collections.Counter)
    for program, specs in truth.items():
        path = next(iter(Path(args.layout).rglob(f"{program}*.layout.json")), None)
        pages = collections.defaultdict(list)
        for element in json.loads(path.read_text())["document"]["elements"] if path else []:
            if element.get("chart"):
                pages[element["page"]].append(element["chart"])
        for n, one in enumerate(specs):
            charts, faults = pages.get(n + 1, []), []
            for s, row in zip(one["series"], one["states"]):
                for category, value, state in zip(one["categories"], s["values"], row):
                    got, empty = read(charts, s["name"], category, len(one["series"]) == 1)
                    if state == "value":
                        kind = "value right" if got is not None and abs(got - value) < 3.5 else "value empty" if got is None else "value wrong"
                    elif state == "zero":
                        kind = "zero read" if got is not None and abs(got) < 1.5 else "zero LOST" if got is None else "zero wrong"
                    elif got is not None:
                        kind = f"{state} INVENTED"
                    else:
                        kind = "silent CLAIMED" if state == "silent" and empty == "missing" else f"{state} empty"
                    total[program][kind] += 1
                    if kind.split()[1] not in ("right", "read", "empty") or kind == "value empty":
                        faults.append(f"{s['name']} {category}: {kind} ({value} read as {got})")
            if args.list and faults:
                print(program, n + 1, one.get("case") or f"{one['kind']} {one['state']} {'labels' if one['labels'] else 'no labels'}", "| no chart" if not charts else "|", "; ".join(faults[:3]))
    for program, counts in total.items():
        print(f"{program:12s}", ", ".join(f"{k} {v}" for k, v in sorted(counts.items())))


def main():
    parser = argparse.ArgumentParser(description=html.unescape(__doc__), formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    one = commands.add_parser("make")
    one.add_argument("out")
    one.add_argument("--web")
    one.add_argument("--only")
    one.add_argument("--chrome", default="google-chrome")
    one.add_argument("--soffice", default="soffice")
    two = commands.add_parser("score")
    two.add_argument("out")
    two.add_argument("layout")
    two.add_argument("--list", action="store_true")
    args = parser.parse_args()
    make(args) if args.command == "make" else score(args)


if __name__ == "__main__":
    sys.exit(main())
