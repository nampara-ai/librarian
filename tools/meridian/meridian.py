"""Meridian, an isolated local document reader for Librarian experiments."""

import argparse
import json
import os
import time
from pathlib import Path

if __package__:
    from .capture import Source, acquire, digest, edge_coverage, visible_tokens
    from .decision import continuity, investigate
    from .geometry import analyze, render_markdown
    from .optical import Reader
    from .stock_layout import import_page, load_layout
else:
    from capture import Source, acquire, digest, edge_coverage, visible_tokens
    from decision import continuity, investigate
    from geometry import analyze, render_markdown
    from optical import Reader
    from stock_layout import import_page, load_layout


def encoded(data):
    return json.dumps(data, ensure_ascii=False, allow_nan=False, separators=(",", ":"))


def save(path, data):
    tmp = path.with_suffix(path.suffix + ".partial")
    tmp.write_text(data, encoding="utf8")
    os.replace(tmp, path)


def page_numbers(spec, count):
    result = set()
    if not spec:
        return list(range(1, count + 1))
    for part in spec.split(","):
        items = list(map(int, part.split("-")))
        if len(items) > 2 or not 1 <= items[0] <= items[-1] <= count:
            raise ValueError("invalid physical page sequence")
        result.update(range(items[0], items[-1] + 1))
    return sorted(result)


def read_page(source, n, options, reader, out):
    started = time.monotonic()
    image, words, lines, reason = source.page(n, options.dpi, options.trusted_native)
    if options.stock and reason == "plain" and n in options.stock:
        imported = import_page(options.stock[n], image)
        if imported:
            words = imported
            reason = "librarian_layout"
    spotted = {}
    if options.spotter and not words and any(lo != hi for lo, hi in image.getextrema()):
        try:
            candidates, spotted = options.spotter.page(image)
            for w in candidates:
                w["box"] = list(map(round, w["box"]))
            candidates = [
                w for w in candidates if w["box"][2] > w["box"][0] and w["box"][3] > w["box"][1]
            ]
            words = visible_tokens(image, candidates, spotted)
            if words:
                reason = "detected_ctc"
        except Exception as error:  # noqa: BLE001
            spotted = {"error": type(error).__name__}
    status, words, route = acquire(image, words, reason, options.lang)
    if spotted:
        route["spotter"] = spotted
    if not words and status != "blank" and getattr(options, "rescue_detector", None):
        if __package__:
            from .rescue import rescue
        else:
            from rescue import rescue
        try:
            recovered, extra = rescue(image, options.rescue_detector)
            route["recovery"] = extra
            if recovered:
                route["initial_status"] = status
                route["needs_coverage_review"] = True
                words = recovered
                status = "uncertain"
        except Exception as e:  # noqa: BLE001
            route["recovery"] = dict(error=type(e).__name__)
    if not words and status != "blank" and getattr(options, "tile_review", False):
        if __package__:
            from .tiles import inspect
        else:
            from tiles import inspect
        try:
            candidates, log = inspect(image, options.spotter, options.committee.readers["ar"])
            route["tile_review"] = log
            if candidates:
                route["initial_status"] = status
                route["needs_coverage_review"] = True
                words = candidates
                status = "uncertain"
        except Exception as e:  # noqa: BLE001
            route["tile_review"] = dict(error=type(e).__name__)
    if reason == "detected_ctc":
        coverage, pixels = edge_coverage(image, words)
        route["edge_coverage"] = coverage
        if pixels >= 200 and coverage < 0.2:
            status = "uncertain"
            route["needs_coverage_review"] = True
    page = dict(
        number=n,
        width=image.width,
        height=image.height,
        status=status,
        route=route,
        words=words,
        events=[],
        warnings=[],
    )
    try:
        page.update(analyze(words, *image.size, lines, image))
    except Exception as e:  # noqa: BLE001
        page["warnings"].append("layout_failed_" + type(e).__name__)
        page.update(
            blocks=[
                dict(role="text", text=w["text"], box=w["box"], word_ids=[w["id"]]) for w in words
            ],
            tables=[],
            charts=[],
            anomalies=[],
            status="uncertain",
        )
    # Use a second raster scale only on flagged plots. Its word identifiers
    # belong to an independent reading and cannot own primary words.
    if source.pdf and any(a["kind"] == "incomplete_plot" for a in page["anomalies"]):
        dpi = max(36, round(options.dpi * 2 / 3))
        try:
            predict = getattr(source, "page_scale", None)
            if dpi != options.dpi and (
                predict is None or predict(n, dpi) != predict(n, options.dpi)
            ):
                other, _, _, _ = source.page(n, dpi, False)
                second_status, alternate, attempt = acquire(other, [], "chart_retry", options.lang)
                proposal = analyze(alternate, *other.size, [], other)
                # A second series has to match the unresolved primary ticks.
                targets = [
                    [words[i]["text"] for i in a["tick_word_ids"]]
                    for a in page["anomalies"]
                    if a["kind"] == "incomplete_plot"
                ]
                matches = [
                    chart
                    for chart in proposal["charts"]
                    if [p["x"] for p in chart["points"]] in targets
                ]
                page["plot_retry"] = dict(
                    dpi=dpi,
                    width=other.width,
                    height=other.height,
                    status=second_status,
                    route=attempt,
                    words=alternate,
                    charts=matches,
                )
                if matches:
                    page["warnings"].append("alternate_plot_for_review")
        except Exception as e:  # noqa: BLE001
            page["warnings"].append("retry_failed_" + type(e).__name__)
    owned = [i for b in page["blocks"] for i in b["word_ids"]]
    if sorted(owned) != list(range(len(words))):
        raise RuntimeError("word ownership violation")
    try:
        page["events"] = investigate(
            words, image, reader, options.crops, options.lang, getattr(options, "committee", None)
        )
    except Exception as e:  # noqa: BLE001
        page["warnings"].append("review_failed_" + type(e).__name__)
    if not options.no_images:
        name = f"page-{n}.png"
        image.save(out / name, compress_level=2)
        page["image"] = name
        page["image_sha256"] = digest(out / name)
    page["elapsed_ms"] = round((time.monotonic() - started) * 1000, 3)
    return page


def failure(n, e):
    return dict(
        number=n,
        status="failed",
        error=type(e).__name__,
        width=0,
        height=0,
        words=[],
        events=[],
        blocks=[],
        charts=[],
        tables=[],
        anomalies=[],
        warnings=[],
    )


def edition(pages, choices):
    chunks = []
    for page in pages:
        blocks = page["blocks"]
        changes = {
            ev["word_id"]: ev["proposed"]
            for ev in page["events"]
            if choices.get(f"{page['number']}.{ev['word_id']}") == "accept"
        }
        if changes:
            words = page["words"]
            page = json.loads(encoded(page))
            for block in page["blocks"]:
                ids = block["word_ids"]
                if changes.keys() & set(ids):
                    text = block["text"]
                    parts = []
                    offset = 0
                    for i in ids:
                        original = words[i]["text"]
                        pos = text.index(original, offset)
                        if text[offset:pos].strip():
                            raise ValueError("ambiguous text ownership")
                        parts.extend([text[offset:pos], changes.get(i, original)])
                        offset = pos + len(original)
                    if text[offset:].strip():
                        raise ValueError("unowned trailing text")
                    block["text"] = "".join(parts) + text[offset:]
        if page["status"] == "failed":
            chunks.append(f"[Page {page['number']} could not be read]")
        elif page["status"] == "uncertain" and not blocks:
            chunks.append(f"[Page {page['number']} needs review]")
        else:
            chunks.append(render_markdown(page))
    return "\n\n".join(chunks) + "\n"


def apply_review(directory, decisions):
    src = directory / "document.json"
    doc = json.loads(src.read_text())
    data = json.loads(decisions.read_text())
    if data["document_sha256"] != digest(src):
        raise ValueError("decisions belong to another reading")
    valid = {
        f"{p['number']}.{e['word_id']}"
        for p in doc["pages"]
        for e in p["events"]
        if e["action"] == "suggest"
        and all(
            b["role"] in ("text", "heading") for b in p["blocks"] if e["word_id"] in b["word_ids"]
        )
    }
    for k, v in data["choices"].items():
        if k not in valid or v not in ("accept", "keep"):
            raise ValueError("invalid decision")
    touched = {int(k.split(".")[0]) for k in data["choices"]}
    for p in doc["pages"]:
        if p["number"] in touched:
            filename = f"page-{p['number']}.png"
            if p.get("image") != filename or digest(directory / filename) != p.get("image_sha256"):
                raise ValueError("print changed after extraction")
    text = edition(doc["pages"], data["choices"])
    target = directory / ("edition-" + digest(decisions)[:16])
    target.mkdir()
    save(target / "review.json", encoded(data))
    save(target / "reading.md", text)
    print(target / "reading.md")


def run(opt):
    if opt.layout and not opt.trusted_native:
        raise ValueError("stock layout import requires explicitly trusted input")
    opt.stock = load_layout(opt.layout, opt.input) if opt.layout else {}
    opt.rescue_detector = None
    if getattr(opt, "rescue_empty", False) and not getattr(opt, "spot", None):
        raise ValueError("Supply --spot ENGINES with --rescue-empty")
    opt.spotter = None
    spot = getattr(opt, "spot", None)
    spot_pins = {}
    if spot:
        if __package__:
            from .spot import Spotter
        else:
            from spot import Spotter
        spot_pins = {key: digest(spot / key / "inference.onnx") for key in ("det", "rec")}
        opt.spotter = Spotter(spot / "det", spot / "rec")
        if getattr(opt, "rescue_empty", False):
            import copy

            opt.rescue_detector = copy.copy(opt.spotter)
            opt.rescue_detector.edge = 1344
    opt.committee = None
    verifier = None
    engines = getattr(opt, "verify_words", None)
    if engines:
        if __package__:
            from .word import Committee
        else:
            from word import Committee
        policy = getattr(opt, "policy", None)
        route = getattr(opt, "route", None)
        refinement = getattr(opt, "refinement", None)
        config = (engines, policy, getattr(opt, "extras", None), getattr(opt, "sequence", None))
        if (route or refinement) and not all(config):
            raise ValueError("Set --policy, --extras and --sequence for a four-reader policy")
        if route:
            if __package__:
                from .adaptive import Adaptive
            else:
                from adaptive import Adaptive
            opt.committee = Adaptive(*config, route)
        elif refinement:
            if __package__:
                from .detail import Refined
            else:
                from detail import Refined
            opt.committee = Refined(*config, refinement)
        else:
            opt.committee = Committee(*config)
        verifier = dict(
            policy_sha256=digest(policy) if policy else None,
            route_sha256=digest(route) if route else None,
            refinement_sha256=digest(refinement) if refinement else None,
            models=opt.committee.pins,
            experts=opt.committee.experts,
        )
    elif any(
        getattr(opt, k, None) for k in ["policy", "extras", "sequence", "route", "refinement"]
    ):
        raise ValueError("Set --verify-words to the local engines path")
    if getattr(opt, "tile_review", False) and (
        opt.rescue_detector is None or opt.committee is None or "ar" not in opt.committee.readers
    ):
        raise ValueError(
            "Tile review needs --spot, --rescue-empty and an AR word verification policy"
        )
    out = opt.out
    out.mkdir(parents=True, exist_ok=False)
    file_sha = digest(opt.input)
    model = (
        dict(weights=digest(opt.model / "parameters.npz"), library=digest(opt.model / "optical.so"))
        if opt.model
        else None
    )
    reader = Reader(opt.model) if model else None
    doc = dict(
        schema="meridian.1",
        source_sha256=file_sha,
        stock_layout_sha256=digest(opt.layout) if opt.layout else None,
        model=model,
        verification=verifier,
        spotter_sha256=spot_pins,
        rescue_empty=opt.rescue_detector is not None,
        tile_review=getattr(opt, "tile_review", False),
        dpi=opt.dpi,
        trusted_native=opt.trusted_native,
        language=opt.lang,
        crop_limit=opt.crops,
        pages=[],
    )
    try:
        source = Source(opt.input)
    except Exception as e:  # noqa: BLE001
        doc.update(status="open_failed", error=type(e).__name__)
        save(out / "document.json", encoded(doc))
        return 2
    try:
        numbers = page_numbers(opt.pages, source.count)
        doc.update(page_count=source.count, requested=numbers)
        for n in numbers:
            try:
                page = read_page(source, n, opt, reader, out)
            except Exception as e:  # noqa: BLE001
                page = failure(n, e)
            save(out / f"page-{n}.json", encoded(page))
            doc["pages"].append(page)
            print(n, page["status"], len(page["words"]), len(page["events"]), flush=True)
    finally:
        source.close()
    if digest(opt.input) != file_sha:
        raise ValueError("input changed while reading")
    doc["continuity"] = continuity(doc["pages"])
    doc["status"] = (
        "complete" if all(p["status"] in ("read", "blank") for p in doc["pages"]) else "partial"
    )
    save(out / "document.json", encoded(doc))
    save(out / "reading.md", edition(doc["pages"], {}))
    if not opt.no_images:
        if __package__:
            from .review import render
        else:
            from review import render
        save(out / "review.html", render(doc, digest(out / "document.json")))
    return 0 if doc["status"] == "complete" else 1


def main():
    p = argparse.ArgumentParser(description=__doc__)
    commands = p.add_subparsers(dest="cmd", required=True)
    r = commands.add_parser("read")
    r.add_argument("input", type=Path)
    r.add_argument("out", type=Path)
    r.add_argument(
        "--layout", type=Path, help="trusted Librarian v2 word export for the same source"
    )
    r.add_argument(
        "--spot",
        type=Path,
        help="trusted engines folder with det and rec for optional text spotting",
    )
    r.add_argument(
        "--verify-words",
        type=Path,
        help="engines folder for visible-crop checks on numeric anomalies",
    )
    r.add_argument("--policy", type=Path, help="frozen word policy")
    r.add_argument("--extras", type=Path, help="trusted supplemental Paddle model directory")
    r.add_argument("--sequence", type=Path, help="trusted local OpenOCRv2 model directory")
    method = r.add_mutually_exclusive_group()
    method.add_argument(
        "--route", type=Path, help="calibrated early-exit rule for the four-reader policy"
    )
    method.add_argument(
        "--refinement", type=Path, help="decision weights for adaptive visual rereads"
    )
    r.add_argument(
        "--rescue-empty",
        action="store_true",
        help="retry visible empty pages at a higher detector resolution for review",
    )
    r.add_argument(
        "--tile-review",
        action="store_true",
        help="inspect unresolved page tiles with the configured local AR reader",
    )
    r.add_argument("--pages", help="one-based physical page list such as 1,3-7")
    r.add_argument("--dpi", type=int, default=216)
    r.add_argument("--crops", type=int, default=8)
    r.add_argument("--lang", default="eng")
    r.add_argument("--model", type=Path, help="trusted, locally built optical model directory")
    r.add_argument(
        "--trusted-native",
        action="store_true",
        help="only for PDFs already known to be free of sensitive or hidden text",
    )
    r.add_argument("--no-images", action="store_true")
    a = commands.add_parser("apply")
    a.add_argument("directory", type=Path)
    a.add_argument("decisions", type=Path)
    opt = p.parse_args()
    if opt.cmd == "apply":
        return apply_review(opt.directory, opt.decisions)
    if not 36 <= opt.dpi <= 600 or not 0 <= opt.crops <= 128:
        p.error("DPI must be 36..600 and crops 0..128")
    return run(opt)


if __name__ == "__main__":
    raise SystemExit(main())
