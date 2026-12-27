"""Post-hoc review check. Predict from image-only OCR before scoring against labels."""
from collections import Counter
import hashlib, json, math, sys
from pathlib import Path
from review import compare, compact, sha
import shutil, legacy

HERE = Path(__file__).resolve().parent
SUITE = HERE / "legacy_corpus"


def read(p):
    return json.loads(p.read_bytes())


def save(p, value):
    with p.open("x") as f:
        json.dump(value, f, indent=2)


def fingerprint(value):
    return hashlib.sha256(compact(value).encode()).hexdigest()


def identity():
    if sha(SUITE / "lock.json") != "245917a11f0e7b0887aee21f6978a1f24a76c03de5d9936f320776322c729a48":
        raise ValueError("Wrong source benchmark")
    lock = read(SUITE / "lock.json")
    assert sha(SUITE / "manifest.json") == lock["manifest.json"]
    return dict(review=sha(HERE/"review.py"), legacy=sha(HERE/"legacy.py"), diagnose=sha(HERE/"diagnose.py"),
                manifest=lock["manifest.json"], candidate=sha(SUITE/"candidate/summary.json"),
                binary=read(SUITE/"candidate/summary.json")["binary"])


def predict(mode):
    ids = identity()
    cases = read(SUITE/"manifest.json")["cases"]
    prints = {v["image"]: k for k,v in cases.items() if v["layer"] == "absent"}
    assert len(prints) == 16
    rows = {}
    for key, meta in cases.items():
        if meta["layer"] == "absent":
            continue
        source = SUITE / "inputs" / (key+".pdf")
        pair = prints[meta["image"]]
        raster = SUITE / "inputs" / (pair+".pdf")
        assert sha(source) == meta["input"] and sha(raster) == cases[pair]["input"]
        layout = SUITE / "candidate/md" / (pair+".layout.json")
        if mode=="legacy":
            result=legacy.compare(source,read(layout),show=True)
        else:
            engine = shutil.which('tesseract') if mode=='recheck' else None
            if mode=='recheck' and not engine: raise RuntimeError("Tesseract required")
            result = compare(source, read(layout), show=True, strict=(mode=="strict"), recheck=engine)
        assert len(result["pages"]) == 1
        page = result["pages"][0]
        rows[key] = dict(layout=sha(layout), notices=page["notices"],
                         observations=[[fingerprint(o["transcript"]), o["review"], o["reason"]]
                                       for o in page["comparisons"]])
    assert len(rows) == 48
    p = HERE / (mode+"-private.json")
    save(p, rows)
    record = dict(mode=mode,identity=ids, predictions=sha(p), pages=len(rows))
    save(HERE/(mode+"-seal.json"), record)
    print("Sealed before scoring", record["predictions"], flush=True)


def interval(n, total):
    if not total:
        return None
    z, p = 1.95996398454, n / total
    numer = p + z*z/(2*total)
    margin = z * math.sqrt((p*(1-p) + z*z/(4*total))/total)
    return [max(0,(numer-margin)/(1+z*z/total)), min(1,(numer+margin)/(1+z*z/total))]


def score(mode):
    record = read(HERE/(mode+"-seal.json"))
    p = HERE/(mode+"-private.json")
    assert identity() == record["identity"] and sha(p) == record["predictions"]
    observations = read(p)
    m = read(SUITE/"manifest.json")
    assert sha(SUITE/"truth.json") == m["truth"]
    truth = read(SUITE/"truth.json")
    report = dict(seal=sha(HERE/(mode+"-seal.json")), design="post hoc paired image-only OCR", groups={})
    for layer in ("clean","stale","noisy"):
        c = Counter({k:0 for k in ["pages","flagged_pages","fields","changed","unchanged","located",
                                    "changed_alerts","unchanged_alerts","extra_alerts","unmapped_tokens",
                                    "missing_targets","all_changed_flagged_pages","notices"]})
        reasons = Counter()
        for key,row in observations.items():
            if m["cases"][key]["layer"] != layer:
                continue
            c["pages"] += 1
            c["notices"] += len(row["notices"])
            tokens = row["observations"][:]
            c["flagged_pages"] += int(any(t[1] for t in tokens))
            reasons.update(t[2] for t in tokens if t[1])
            missed = False
            for target in truth[key]:
                changed = target["bad"]
                c["fields"] += 1
                c["changed" if changed else "unchanged"] += 1
                expected = fingerprint(target["wrong" if changed else "printed"])
                hit = next((i for i,t in enumerate(tokens) if t[0] == expected), None)
                alert = False
                if hit is not None:
                    c["located"] += 1
                    alert = tokens.pop(hit)[1]
                else:
                    c["missing_targets"] += 1
                if alert:
                    c["changed_alerts" if changed else "unchanged_alerts"] += 1
                missed |= changed and not alert
            c["all_changed_flagged_pages"] += int(not missed and layer != "clean")
            c["unmapped_tokens"] += len(tokens)
            c["extra_alerts"] += sum(t[1] for t in tokens)
        total_flags = c["changed_alerts"] + c["unchanged_alerts"] + c["extra_alerts"]
        report["groups"][layer] = dict(**c, alerts=total_flags, reasons=dict(reasons),
            sensitivity=c["changed_alerts"]/c["changed"] if c["changed"] else None,
            precision=c["changed_alerts"]/total_flags if total_flags else None,
            page_flag_rate_Wilson95=interval(c["flagged_pages"], c["pages"]))
    save(HERE/(mode+"-report.json"), report)
    print(mode,[(k,v["alerts"],v["changed_alerts"])for k,v in report["groups"].items()])


if __name__ == "__main__":
    for mode in ('legacy','strict','regular','recheck'):
        {"predict":predict, "score":score}[sys.argv[1]](mode)
    if sys.argv[1]=='score':
        assert read(HERE/'legacy-report.json')['groups']==read(HERE/'strict-report.json')['groups']
