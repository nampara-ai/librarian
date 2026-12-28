#!/usr/bin/env python3
"""Checks the reading of drawn charts on charts whose data are known.

  chart_synth.py make OUT [--count N] [--seed N] [--web NODE_MODULES] [--only PROGRAM,...] [--chrome PATH] [--soffice PATH]
  chart_synth.py score OUT LAYOUT_FOLDER [--list N]

`make` invents N tables for each drawing program and draws one chart for each:
with matplotlib, with LibreOffice (from workbooks written by XlsxWriter), and
with ECharts, Vega-Lite and Plotly printed to PDF by Chrome. It writes one PDF for each
program and `truth.json`. Parse the PDFs with JSON output into LAYOUT_FOLDER.
`score` compares every value. A value is found when a chart of the page has it in
the row of its category and in the column of its series, and it differs from the
true one by at most one per cent of the length of the axis or by the rounding of
a printed label. Precision is the share of the values in the output that are
true. Needs matplotlib and XlsxWriter, and for the web charts the packages
echarts, vega, vega-lite and plotly.js-dist-min in NODE_MODULES.
"""
import argparse
import collections
import html
import json
import math
import random
import re
import subprocess
import sys
import tempfile
from pathlib import Path

PLACES = "Austria Belgium Brazil Canada Chile Denmark Egypt Finland France Germany Greece Hungary India Italy Japan Kenya Mexico Norway Peru Poland Portugal Spain Sweden Turkey Vietnam".split()
THINGS = ["Hardware", "Software", "Services", "Licences", "Wholesale", "Retail trade", "Public sector", "Energy", "Transport", "Health care", "Education", "Construction", "Agriculture", "Real estate", "Other income"]
SERIES = ["Revenue", "Operating costs", "Net profit", "Domestic", "Exports", "Imports", "Plan", "Actual", "Forecast", "North", "South", "East", "West", "Urban", "Rural", "Men", "Women"]
HEADS = ["Output by {}", "Sales by {}", "Annual growth by {}", "Employment by {}", "Consumption by {}", "Orders received by {}"]
MONTHS = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split()
KINDS = ["bar", "barh", "grouped", "groupedh", "stacked", "stackedh", "negative", "line", "lines", "area", "pie", "donut", "mixed", "years", "months", "log"]
INKS = [
    ["#1f77b4", "#ff7f0e", "#2ca02c", "#d62728", "#9467bd", "#8c564b"],
    ["#4e79a7", "#f28e2b", "#e15759", "#76b7b2", "#59a14f", "#edc948"],
    ["#003f5c", "#58508d", "#bc5090", "#ff6361", "#ffa600", "#7a9e9f"],
    ["#264653", "#2a9d8f", "#e9c46a", "#f4a261", "#e76f51", "#8ab17d"],
    ["#333333", "#777777", "#aaaaaa", "#cc3311", "#0077bb", "#ddaa33"],
]


def invent(rng, kind):
    """A table with the wishes for its drawing."""
    count = {"pie": rng.randint(3, 7), "donut": rng.randint(3, 7), "years": rng.randint(12, 30), "months": rng.randint(12, 24)}.get(kind, rng.randint(3, 11))
    if kind in ("years", "line", "lines", "area", "log"):
        first = rng.randint(1985, 2010)
        names, by = [str(first + i) for i in range(count)], "year"
    elif kind == "months":
        first = rng.randint(2012, 2023)
        names, by = [f"{MONTHS[i % 12]} {first + i // 12}" for i in range(count)], "month"
    elif rng.random() < 0.3 and kind not in ("pie", "donut"):
        first = rng.randint(2014, 2022)
        names, by = [f"Q{i % 4 + 1} {first + i // 4}" for i in range(count)], "quarter"
    else:
        pool, by = rng.choice([(PLACES, "country"), (THINGS, "sector")])
        names = rng.sample(pool, count)
    many = {"grouped": rng.randint(2, 4), "groupedh": rng.randint(2, 3), "stacked": rng.randint(2, 5), "stackedh": rng.randint(2, 4), "lines": rng.randint(2, 5), "area": rng.randint(2, 4), "mixed": 2, "years": rng.randint(1, 3), "months": rng.randint(1, 3)}.get(kind, 1)
    size = 10 ** rng.uniform(0.3, 5)
    digits = 0 if size > 300 else 1 if size > 20 else 2
    series = []
    for name in rng.sample(SERIES, many):
        level, values = rng.uniform(0.35, 0.9), []
        for i in range(count):
            level = min(1.0, max(0.08, level + rng.gauss(0, 0.12)))
            value = level * size
            if kind == "negative":
                value *= rng.choice([1, 1, -0.6])
            if kind == "log":
                value = size * 10 ** (3 * (i + rng.random()) / count)
            values.append(round(value, digits))
        series.append({"name": name, "values": values})
    if kind == "mixed":
        series[1]["values"] = [round(rng.uniform(2, 40), 1) for _ in names]
    labels = rng.random() < (0.8 if kind in ("pie", "donut") else 0.35) and kind not in ("years", "months", "area", "mixed", "log") and count * many <= 24
    return {
        "kind": kind,
        "title": rng.choice(HEADS).format(by),
        "categories": names,
        "series": series,
        "labels": labels,
        "digits": digits,
        "inks": rng.choice(INKS),
        "grid": rng.random() < 0.6,
        "markers": rng.random() < 0.4,
        "every": max(1, math.ceil(count / rng.choice([6, 8, 12]))) if kind in ("years", "months") else 1,
    }


def flat(spec):
    return spec["kind"] in ("barh", "groupedh", "stackedh")


def piled(spec):
    return spec["kind"] in ("stacked", "stackedh", "area")


def matplotlib_charts(specs, out, rng):
    import matplotlib

    matplotlib.use("pdf")
    import matplotlib.pyplot as plt
    from matplotlib.backends.backend_pdf import PdfPages

    styles = ["default", "ggplot", "bmh", "fivethirtyeight", "seaborn-v0_8", "seaborn-v0_8-whitegrid", "grayscale", "Solarize_Light2"]
    with PdfPages(out) as book:
        for spec in specs:
            style = rng.choice(styles)
            with plt.style.context(style):
                plt.rcParams["pdf.fonttype"] = 42
                fig, ax = plt.subplots(figsize=(rng.uniform(5.5, 8), rng.uniform(3.2, 5)))
                draw_axes(ax, spec, rng, plain=style == "grayscale")
                fig.tight_layout()
                book.savefig(fig)
                plt.close(fig)


def draw_axes(ax, spec, rng, plain):
    kind, names, series = spec["kind"], spec["categories"], spec["series"]
    at = list(range(len(names)))
    ink = (lambda i: None) if plain else (lambda i: spec["inks"][i])
    ax.set_title(spec["title"])
    if kind in ("pie", "donut"):
        values = series[0]["values"]
        show = (lambda p: f"{p:.1f}%") if spec["labels"] else None
        ax.pie(values, labels=names, colors=spec["inks"] * 2, autopct=show, pctdistance=0.8, wedgeprops={"width": 0.4 if kind == "donut" else 1, "edgecolor": "white"}, startangle=rng.choice([0, 90]))
        return
    bars = kind in ("bar", "barh", "grouped", "groupedh", "stacked", "stackedh", "negative", "mixed")
    draw = ax.barh if flat(spec) else ax.bar
    if bars:
        shown = series[:1] if kind == "mixed" else series
        low = [0.0] * len(at)
        wide = 0.7 if piled(spec) else 0.8 / len(shown)
        for i, s in enumerate(shown):
            if piled(spec):
                extra = {"left" if flat(spec) else "bottom": low}
                patches = draw(at, s["values"], wide, label=s["name"], color=ink(i), **extra)
                low = [a + b for a, b in zip(low, s["values"])]
            else:
                shift = (i - (len(shown) - 1) / 2) * wide
                patches = draw([x + shift for x in at], s["values"], wide * 0.95, label=s["name"], color=ink(i))
            if spec["labels"]:
                ax.bar_label(patches, fmt=f"%.{spec['digits']}f", label_type="center" if piled(spec) else "edge", fontsize=7)
        if kind == "mixed":
            other = ax.twinx()
            other.plot(at, series[1]["values"], color=ink(1), marker="o" if spec["markers"] else None, label=series[1]["name"] + " (right axis)")
            other.set_ylim(0, 45)
            other.grid(False)
            lines = ax.get_legend_handles_labels()[0] + other.get_legend_handles_labels()[0]
            ax.legend(lines, [h.get_label() for h in lines])
    elif kind == "area":
        ax.stackplot(at, [s["values"] for s in series], labels=[s["name"] for s in series], colors=None if plain else spec["inks"])
    else:
        for i, s in enumerate(series):
            ax.plot(at, s["values"], color=ink(i), label=s["name"], marker=rng.choice("os^D") if spec["markers"] else None, linestyle=rng.choice(["-", "-", "--"]))
            if spec["labels"] and len(series) == 1:
                for x, y in zip(at, s["values"]):
                    ax.annotate(f"{y:.{spec['digits']}f}", (x, y), textcoords="offset points", xytext=(0, 5), ha="center", fontsize=7)
        if kind == "log":
            ax.set_yscale("log")
    ticks = at[:: spec["every"]]
    if flat(spec):
        ax.set_yticks(ticks, [names[i] for i in ticks])
        ax.invert_yaxis()
    else:
        turned = len(ticks) * max(len(names[i]) for i in ticks) > 60
        ax.set_xticks(ticks, [names[i] for i in ticks], rotation=rng.choice([45, 90]) if turned else 0)
    ax.grid(spec["grid"], axis="x" if flat(spec) else "y")
    if len(series) > 1 and kind != "mixed":
        ax.legend(loc=rng.choice(["best", "upper left", "lower center"]), ncols=rng.choice([1, 2]))


def office_charts(specs, out, rng, soffice):
    import xlsxwriter

    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "charts.xlsx"
        book = xlsxwriter.Workbook(str(path))
        for n, spec in enumerate(specs):
            page, data = book.add_worksheet(f"C{n}"), book.add_worksheet(f"D{n}")
            data.hide()
            rows = len(spec["categories"])
            data.write_column(1, 0, spec["categories"])
            for i, s in enumerate(spec["series"]):
                data.write(0, i + 1, s["name"])
                data.write_column(1, i + 1, s["values"])
            page.insert_chart(1, 0, office_chart(book, spec, n, rows, rng))
            page.set_landscape()
            page.fit_to_pages(1, 1)
            page.print_area(0, 0, 26, 12)
        book.close()
        subprocess.run([soffice, f"-env:UserInstallation=file://{folder}/profile", "--headless", "--convert-to", "pdf", "--outdir", folder, str(path)], check=True, capture_output=True, timeout=900)
        (Path(folder) / "charts.pdf").replace(out) if Path(folder).stat().st_dev == out.parent.stat().st_dev else out.write_bytes((Path(folder) / "charts.pdf").read_bytes())


def office_chart(book, spec, n, rows, rng):
    kind = spec["kind"]
    form = {"barh": "bar", "groupedh": "bar", "stackedh": "bar", "pie": "pie", "donut": "doughnut", "area": "area"}.get(kind, "line" if kind in ("line", "lines", "years", "months", "log") else "column")
    options = {"type": form}
    if piled(spec):
        options["subtype"] = "stacked"
    chart = book.add_chart(options)
    second = None
    form_labels = {"value": True, "num_format": "0" + ("." + "0" * spec["digits"] if spec["digits"] else "")}
    for i, s in enumerate(spec["series"]):
        ink = {"color": spec["inks"][i]}
        one = {
            "name": [f"D{n}", 0, i + 1],
            "categories": [f"D{n}", 1, 0, rows, 0],
            "values": [f"D{n}", 1, i + 1, rows, i + 1],
        }
        if form in ("pie", "doughnut"):
            one["points"] = [{"fill": {"color": (spec["inks"] * 2)[k]}} for k in range(rows)]
            one["data_labels"] = {"percentage": True, "num_format": "0.0%"} if spec["labels"] else None
        elif form == "line" or kind == "mixed" and i == 1:
            one["line"] = {**ink, "width": rng.choice([1.5, 2.25])}
            if spec["markers"]:
                one["marker"] = {"type": rng.choice(["circle", "square", "diamond"]), "size": 6, "fill": ink, "border": ink}
        else:
            one["fill"] = ink
            one["gap"] = rng.choice([50, 100, 150])
        if spec["labels"] and form not in ("pie", "doughnut"):
            one["data_labels"] = dict(form_labels)
        one = {k: v for k, v in one.items() if v is not None}
        if kind == "mixed" and i == 1:
            second = book.add_chart({"type": "line"})
            second.add_series({**one, "y2_axis": True})
        else:
            chart.add_series(one)
    if second:
        chart.combine(second)
    chart.set_title({"name": spec["title"], "name_font": {"size": 14}})
    along, up = ("set_y_axis", "set_x_axis") if flat(spec) else ("set_x_axis", "set_y_axis")
    if form not in ("pie", "doughnut"):
        lines = {"visible": spec["grid"], "line": {"color": "#d9d9d9", "width": 0.75}}
        getattr(chart, along)({"label_position": "low", "interval_unit": spec["every"], "reverse": flat(spec)})
        getattr(chart, up)({"major_gridlines": lines, **({"log_base": 10} if kind == "log" else {})})
    if len(spec["series"]) == 1 and form not in ("pie", "doughnut"):
        chart.set_legend({"none": True})
    else:
        chart.set_legend({"position": rng.choice(["bottom", "right", "top"])})
    chart.set_size({"width": 720, "height": 420})
    return chart


def echarts_option(spec, rng):
    kind, names, series = spec["kind"], spec["categories"], spec["series"]
    title = {"text": spec["title"], "left": rng.choice(["left", "center"])}
    label = {"show": spec["labels"], "formatter": "{c}"}
    if kind in ("pie", "donut"):
        parts = [{"name": a, "value": b} for a, b in zip(names, series[0]["values"])]
        return {
            "title": title,
            "color": spec["inks"],
            "animation": False,
            "series": [{"type": "pie", "radius": ["35%", "65%"] if kind == "donut" else "65%", "data": parts, "label": {"formatter": "{b}: {d}%" if spec["labels"] else "{b}"}}],
        }
    lines = kind in ("line", "lines", "years", "months", "area", "log")
    out = []
    for i, s in enumerate(series):
        one = {"name": s["name"], "data": s["values"], "type": "line" if lines or kind == "mixed" and i else "bar"}
        if piled(spec):
            one["stack"] = "all"
            one["label"] = {**label, "position": "inside"}
        elif spec["labels"]:
            one["label"] = {**label, "position": "right" if flat(spec) else "top"}
        if kind == "area":
            one["areaStyle"] = {"opacity": 1}
        if one["type"] == "line":
            one["showSymbol"] = spec["markers"]
        if kind == "mixed" and i:
            one["yAxisIndex"] = 1
            one["name"] += " (right axis)"
        out.append(one)
    along = {"type": "category", "data": names, "axisLabel": {"interval": spec["every"] - 1, "rotate": 45 if len(names) / spec["every"] > 8 else 0}}
    up = {"type": "log" if kind == "log" else "value", "splitLine": {"show": spec["grid"]}}
    if flat(spec):
        along["inverse"] = True
    ups = [up, {"type": "value", "splitLine": {"show": False}}] if kind == "mixed" else up
    return {
        "title": title,
        "color": spec["inks"],
        "animation": False,
        "legend": {"show": len(series) > 1, "bottom": 0},
        "grid": {"containLabel": True, "bottom": 40},
        "xAxis": up if flat(spec) else along,
        "yAxis": along if flat(spec) else ups,
        "series": out,
    }


def vega_spec(spec, rng):
    kind, names, series = spec["kind"], spec["categories"], spec["series"]
    rows = [{"c": c, "s": s["name"], "v": v} for s in series for c, v in zip(names, s["values"])]
    base = {"title": spec["title"], "width": 480, "height": 300, "data": {"values": rows}, "config": {"axis": {"grid": spec["grid"]}}}
    colour = {"field": "s", "type": "nominal", "title": None, "sort": None, "scale": {"range": spec["inks"][: max(1, len(series))]}}
    if len(series) == 1:
        colour = {"value": spec["inks"][0]}
    if kind in ("pie", "donut"):
        return {**base, "mark": {"type": "arc", "innerRadius": 70 if kind == "donut" else 0, "stroke": "white"}, "encoding": {"theta": {"field": "v", "type": "quantitative"}, "color": {"field": "c", "type": "nominal", "title": None, "sort": None, "scale": {"range": (spec["inks"] * 2)[: len(names)]}}}}
    along = {"field": "c", "type": "ordinal", "sort": None, "title": None, "axis": {"values": names[:: spec["every"]]}}
    up = {"field": "v", "type": "quantitative", "title": None}
    if kind == "log":
        up["scale"] = {"type": "log"}
    mark = {"type": "bar"}
    if kind in ("line", "lines", "years", "months", "log"):
        mark = {"type": "line", "point": spec["markers"]}
    elif kind == "area":
        mark = {"type": "area"}
    if kind == "mixed":
        spec["series"] = series[:1]
        base["data"]["values"] = [r for r in rows if r["s"] == series[0]["name"]]
        colour = {"value": spec["inks"][0]}
    layer = {"x": up if flat(spec) else along, "y": along if flat(spec) else up, "color": colour}
    if not piled(spec) and mark["type"] in ("area", "bar"):
        up["stack"] = None
    if kind in ("grouped", "groupedh"):
        layer["yOffset" if flat(spec) else "xOffset"] = {"field": "s", "sort": None}
    if spec["labels"] and not piled(spec) and mark["type"] == "bar":
        text = {"mark": {"type": "text", "align": "left" if flat(spec) else "center", "dx": 3 if flat(spec) else 0, "dy": 0 if flat(spec) else -6, "fontSize": 8}, "encoding": {**{k: v for k, v in layer.items() if k != "color"}, "text": {"field": "v", "format": f".{spec['digits']}f"}}}
        return {**base, "layer": [{"mark": mark, "encoding": layer}, text]}
    spec["labels"] = False
    return {**base, "mark": mark, "encoding": layer}


def plotly_figure(spec, rng):
    kind, names, series = spec["kind"], spec["categories"], spec["series"]
    look = {
        "title": {"text": spec["title"], "x": rng.choice([0.05, 0.5])},
        "colorway": spec["inks"],
        "width": 640,
        "height": 400,
        "showlegend": len(series) > 1 or kind in ("pie", "donut"),
        "legend": rng.choice([{}, {"orientation": "h", "y": -0.2}]),
        "font": {"size": rng.choice([10, 12])},
        **rng.choice([{}, {"plot_bgcolor": "#e5ecf6"}]),
    }
    if kind in ("pie", "donut"):
        part = {"type": "pie", "labels": names, "values": series[0]["values"], "hole": 0.4 if kind == "donut" else 0, "textinfo": "percent" if spec["labels"] else "none", "sort": rng.random() < 0.5}
        return {"data": [part], "layout": look}
    lines = kind in ("line", "lines", "years", "months", "area", "log")
    out = []
    for i, s in enumerate(series):
        ink = {"color": spec["inks"][i]}
        one = {"name": s["name"], "x": s["values"] if flat(spec) else names, "y": names if flat(spec) else s["values"]}
        if lines or kind == "mixed" and i:
            one.update(type="scatter", mode="lines+markers" if spec["markers"] else "lines", line=ink)
            if kind == "area":
                one.update(stackgroup="all", fillcolor=ink["color"])
        else:
            one.update(type="bar", marker=ink)
            if flat(spec):
                one["orientation"] = "h"
            if spec["labels"]:
                one.update(text=["" if v is None else f"{v:.{spec['digits']}f}" for v in s["values"]], textposition="inside" if piled(spec) else "outside")
        if kind == "mixed" and i:
            one["yaxis"] = "y2"
        out.append(one)
    along = {"type": "category", "tickvals": names[:: spec["every"]]}
    up = {"showgrid": spec["grid"], **({"type": "log", "dtick": 1} if kind == "log" else {})}
    if flat(spec):
        along["autorange"] = "reversed"
    look.update(xaxis=up if flat(spec) else along, yaxis=along if flat(spec) else up, barmode="stack" if piled(spec) else "group")
    if kind == "mixed":
        look["yaxis2"] = {"overlaying": "y", "side": "right", "showgrid": False, "rangemode": "tozero"}
    return {"data": out, "layout": look}


def web_charts(specs, out, rng, library, modules, chrome):
    if library == "echarts":
        charts = [echarts_option(s, rng) for s in specs]
        scripts = ["echarts/dist/echarts.min.js"]
        draw = "all.forEach((o, i) => echarts.init(document.getElementById('c' + i), null, {renderer: 'svg'}).setOption(o));"
    elif library == "plotly":
        charts = [plotly_figure(s, rng) for s in specs]
        scripts = ["plotly.js-dist-min/plotly.min.js"]
        draw = "all.forEach((o, i) => Plotly.newPlot('c' + i, o.data, o.layout, {staticPlot: true}));"
    else:
        charts = [vega_spec(s, rng) for s in specs]
        scripts = ["vega/build/vega.min.js", "vega-lite/build/vega-lite.min.js"]
        draw = "all.forEach((o, i) => new vega.View(vega.parse(vegaLite.compile(o).spec), {renderer: 'svg', container: '#c' + i}).run());"
    boxes = "".join(f'<div class="p"><div id="c{i}" style="width:640px;height:400px"></div></div>' for i in range(len(specs)))
    page = "<!doctype html><meta charset='utf-8'><style>@page{size:720px 480px;margin:20px}body{margin:0}.p{page-break-after:always;height:430px;overflow:hidden}</style><body>" + boxes
    page += "".join(f"<script>{(Path(modules) / s).read_text()}</script>" for s in scripts)
    page += f"<script>const all = {json.dumps(charts)}; {draw}</script>"
    with tempfile.TemporaryDirectory() as folder:
        (Path(folder) / "page.html").write_text(page)
        subprocess.run([chrome, "--headless", "--no-sandbox", "--disable-gpu", "--disable-component-update", "--disable-background-networking", f"--user-data-dir={folder}/profile", "--virtual-time-budget=20000", "--no-pdf-header-footer", f"--print-to-pdf={out}", f"file://{folder}/page.html"], check=True, capture_output=True, timeout=900)


def make(args):
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    truth = {}
    programs = ["matplotlib", "office"] + (["echarts", "vega", "plotly"] if args.web else [])
    programs = [p for p in programs if not args.only or p in args.only.split(",")]
    for program in programs:
        rng = random.Random(f"{args.seed}-{program}")
        specs = [invent(rng, KINDS[i % len(KINDS)]) for i in range(args.count)]
        path = (out / f"{program}.pdf").resolve()
        if program == "matplotlib":
            matplotlib_charts(specs, path, rng)
        elif program == "office":
            office_charts(specs, path, rng, args.soffice)
        else:
            web_charts(specs, path, rng, program, args.web, args.chrome)
        truth[program] = specs
        print(program, len(specs), "charts")
    (out / "truth.json").write_text(json.dumps(truth))


def plain(text):
    return re.sub(r"[^\w]+", " ", text or "").strip().lower()


def number(text):
    text = text.replace("\u2212", "-").replace("\u2013", "-").replace("\u00a0", "").replace(" ", "")
    found = re.search(r"-?[\d,.]*\d", text)
    if not found:
        return None
    value = found.group().replace(",", "")
    try:
        return float(value) * (-1 if text.startswith("(") and "-" not in value else 1)
    except ValueError:
        return None


def cells(charts):
    """Every value of the charts of a page with its row and column names."""
    for chart in charts:
        title = plain((chart.get("title") or {}).get("text"))
        for s in chart["series"]:
            name = plain((s.get("name") or {}).get("text"))
            for category, value in zip(chart["categories"], s["values"]):
                if value and number(value["text"]) is not None:
                    group = plain((category.get("group") or {}).get("text"))
                    label = plain(category["label"]["text"])
                    yield {label, plain(group + " " + label), plain(label + " " + group)}, name, title, number(value["text"])


def compare(spec, charts):
    """Found values, found places whatever the value, true values, values in the output, true ones among them."""
    values = [v for s in spec["series"] for v in s["values"]]
    whole = sum(spec["series"][0]["values"])
    share = spec["kind"] in ("pie", "donut")
    span = max(max(values), 0) - min(min(values), 0) if spec["kind"] != "log" else 0
    have = list(cells(charts))
    used, found, placed = set(), 0, 0
    for s in spec["series"]:
        name = plain(s["name"])
        for category, value in zip(spec["categories"], s["values"]):
            seen = False
            for i, (rows, column, title, got) in enumerate(have):
                if plain(category) not in rows or not (name in column or len(spec["series"]) == 1):
                    continue
                want = [value] + ([100 * value / whole] if share else [])
                slack = [max(0.01 * span, 0.02 * abs(value) if spec["kind"] == "log" else 0, 0.51 * 10 ** -spec["digits"])] + ([0.6] if share else [])
                seen = True
                if any(abs(got - w) <= d for w, d in zip(want, slack)):
                    found += 1
                    used.add(i)
                    break
            placed += seen
    return found, placed, len(values), len(have), len(used)


def score(args):
    truth = json.loads((Path(args.out) / "truth.json").read_text())
    total, misses = collections.defaultdict(lambda: [0] * 6), []
    for program, specs in truth.items():
        path = next(iter(Path(args.layout).rglob(f"{program}*.layout.json")), None)
        if path is None:
            print(program, "has no output")
            continue
        pages = collections.defaultdict(list)
        for element in json.loads(path.read_text())["document"]["elements"]:
            if element.get("chart"):
                pages[element["page"]].append(element["chart"])
        for n, spec in enumerate(specs):
            row = compare(spec, pages.get(n + 1, []))
            for key in (program, "  " + spec["kind"], "all"):
                for i, v in enumerate((*row, 1)):
                    total[key][i] += v
            misses.append((row[0] / row[2], program, n + 1, spec["kind"], row))
    print(f"{'':14s}{'charts':>7s}{'values':>8s}{'recall':>8s}{'placed':>8s}{'precision':>10s}")
    order = [k for k in truth] + ["  " + k for k in KINDS] + ["all"]
    for key in order:
        found, placed, true, given, right, charts = total[key]
        if charts:
            print(f"{key:14s}{charts:7d}{true:8d}{100 * found / true:8.1f}{100 * placed / true:8.1f}{100 * right / max(1, given):10.1f}")
    for row in sorted(misses)[: args.list]:
        print(*row)


def main():
    parser = argparse.ArgumentParser(description=html.unescape(__doc__), formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    one = commands.add_parser("make")
    one.add_argument("out")
    one.add_argument("--count", type=int, default=96)
    one.add_argument("--seed", type=int, default=1)
    one.add_argument("--web")
    one.add_argument("--only")
    one.add_argument("--chrome", default="google-chrome")
    one.add_argument("--soffice", default="soffice")
    two = commands.add_parser("score")
    two.add_argument("out")
    two.add_argument("layout")
    two.add_argument("--list", type=int, default=0)
    args = parser.parse_args()
    make(args) if args.command == "make" else score(args)


if __name__ == "__main__":
    sys.exit(main())
