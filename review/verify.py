"""Check all six original kits, their text mirrors, score rows and Git trees offline."""
from pathlib import Path
import argparse
import csv
import hashlib
import json
import math
import subprocess
import sys
import zipfile

here = Path(__file__).resolve().parent
root = here.parent

def require(condition, note):
    if not condition:
        raise SystemExit("Verification failed at " + str(note))

def read(path):
    return json.loads(path.read_bytes())

def sha(data):
    return hashlib.sha256(data).hexdigest()

def git(*args):
    return subprocess.check_output(["git", "-C", str(root), *args], text=True).strip()

def audit_kits():
    import_count = 0
    for row in (here/"SHA256SUMS").read_text().splitlines():
        expected, name = row.split("  ", 1)
        require(sha((here/name).read_bytes()) == expected, name)
        import_count += 1
    indexes = sorted((here/"evidence").glob("*/CONTENTS.json"))
    require(len(indexes) == 6, "stage count")
    entries = 0
    for index in indexes:
        listing = read(index)
        name = listing["package"]
        with zipfile.ZipFile(here/"packages"/name) as archive:
            require(archive.testzip() is None, name)
            expected = {p: (n, digest) for p,n,digest in listing["members"]}
            require(len(expected) == len(archive.infolist()), name)
            for obj in archive.infolist():
                relative = obj.filename.removeprefix(Path(name).stem + "/")
                data = archive.read(obj)
                require(expected[relative] == (len(data),sha(data)), obj.filename)
                if Path(relative).suffix not in [".gz", ".bundle", ".png"]:
                    require((index.parent/relative).read_bytes() == data, obj.filename)
                entries += 1
    print(f"Checked {entries} original archive entries and {import_count} manifest hashes.")

def audit_scores():
    folder = here/"evidence/06-finish-line/checks"
    dp = read(folder/"race-nutrient.json")["paddle"]["all"]
    pb = read(folder/"race-pb.json")["recover"]
    with (folder/"nutrient-reference.csv").open() as f:
        vendor = next(csv.DictReader(f))
    require(vendor["Verified"] == "no", "vendor status")
    names = ["Tables", "Semantic_Formatting", "Content_Faithfulness"]
    with (here/"scorecard/scores.csv").open() as f:
        rows = list(csv.DictReader(f))
    require(len(rows) == 7, "score count")
    for i, metric in enumerate(["overall","nid","teds","mhs","table","text_formatting","text_content"]):
        row = rows[i]
        data = dp[metric] if i<4 else pb[metric]["full"]
        a = 100*data["librarian" if i<4 else "score"]
        b = 100*data["nutrient"] if i<4 else float(vendor[names[i-4]])
        require(int(row["scored"]) == data["n"] and a > b, metric)
        for key, value in zip(["librarian","nutrient_reference","difference_points"],[a,b,a-b]):
            require(math.isclose(float(row[key]), value, abs_tol=1e-10), metric + " " + key)
    print("All seven scorecard rows match the measurements and the pinned reference.")
    subprocess.run([sys.executable, str(folder/"guard.py")], check=True)

def audit_trees():
    mapping = read(here/"source-map.json")
    prev = mapping["base"]
    for entry in mapping["commits"]:
        commit = entry["github"]
        require(git("rev-parse", commit+"^{tree}") == entry["tree"], commit)
        require(git("rev-parse", commit+"^") == prev, commit)
        prev = commit
    print("Matched all ten published Git trees and their parents.")

if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--files-only",action="store_true",help="For source ZIPs or shallow clones without the full commit history")
    args = ap.parse_args()
    audit_kits()
    audit_scores()
    if not args.files_only:
        audit_trees()
