"""Small invariants for selector replay, neighbor isolation and aligned Colab folds."""

import hashlib
import json
import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile

if __package__:
    from .colab_audit import audit
    from .pilot_audit import compare
    from .ranker import distinct, select, stem_consensus
    from .run import BUNDLE, load, read_colab
else:
    from colab_audit import audit
    from pilot_audit import compare
    from ranker import distinct, select, stem_consensus
    from run import BUNDLE, load, read_colab


class Dictionary:
    rank = {}
    vocab = set()

    def known(self, text):
        return False

    def cosine(self, left, right):
        return 0.0


def row(uid, text, box):
    return dict(
        id=uid, source="same-photo", box=box, views=[[text, 0.7]] * 2 + [["", 0]] * 4, chosen=0
    )


def record(*texts):
    return dict(beam=[[t, 0.63] for t in texts], greedy=[texts[0], 0.63], contrast=[texts[0], 0.63])


class TestSelection(unittest.TestCase):
    def test_prior_and_disjoint_neighbor(self):
        first = row("a", "Q.", [0, 0, 15, 10])
        second = row("b", "Q", [20, 0, 35, 10])
        rows = [first, second]
        e = {"a": record("Q.", "Q"), "b": record("Q")}
        language = Dictionary()
        got = select(rows, e, language)
        self.assertEqual(got["a"]["selected"], "Q")
        self.assertEqual(got, select(rows[::-1], e, language))
        second["source"] = "another"
        self.assertEqual(select(rows, e, language)["a"]["selected"], "Q.")
        second["source"] = "same-photo"
        second["box"] = [1, 1, 14, 9]
        self.assertEqual(select(rows, e, language)["a"]["selected"], "Q.")
        self.assertTrue(distinct([0, 0, 10, 10], [9, 0, 19, 10]))

    def test_colab_comparison_checks_notebook_and_beam(self):
        r = row("a", "Q", [0, 0, 15, 10])
        evidence = {"a": record("Q", "O")}
        decisions = select([r], evidence, Dictionary())
        pairs = [dict(id="a", reference="O", baseline="Q", selected="O")]

        def check():
            return audit([r], evidence, decisions, pairs, {"a": "O"})

        report = check()
        self.assertEqual(report["available"], 1)
        self.assertTrue(report["comparisons"]["disagreement"]["regression_free"])
        self.assertFalse(report["regression_free"])
        decisions["a"]["selected"] = "O"
        self.assertTrue(check()["regression_free"])
        decisions["a"]["selected"] = "A"
        with self.assertRaises(ValueError):
            check()

    def test_unavailable_or_malformed(self):
        r = row("a", "T", [0, 0, 12, 12])
        with self.assertRaises(ValueError):
            select([r], {}, Dictionary())
        with self.assertRaises(ValueError):
            select([r, r], {"a": record("T")}, Dictionary())
        with self.assertRaises(ValueError):
            load('{"a":1,"a":2}')
        e = record("T", "7")
        e["beam"][0][1] = float("nan")
        with self.assertRaises(ValueError):
            select([r], {"a": e}, Dictionary())

    def test_stroke_requires_unique_center(self):
        self.assertEqual(
            stem_consensus("Ci", [("Ci", 0.8), ("C", 0.6), ("Cl", 0.55), ("Cll", 0.5)]), "cl"
        )
        self.assertIsNone(stem_consensus("Ci", [("Ci", 0.8), ("Cl", 0.6)]))

    def test_folded_win_cannot_hide_damage(self):
        outcome = compare(
            {"a": "Good", "b": "fine"}, {"a": "bad", "b": "Fine"}, {"a": "Good", "b": "Fine"}
        )
        self.assertEqual(outcome["folded"]["wins"], 1)
        self.assertFalse(outcome["regression_free"])
        outcome = compare({"a": "xZ"}, {"a": "y"}, {"a": "x"})
        self.assertTrue(outcome["regression_free"])
        outcome = compare({"a": "zzz"}, {"a": "y"}, {"a": "x"})
        self.assertFalse(outcome["regression_free"])

    def test_colab_reads_fold_evidence_without_transfer(self):
        config = dict(dataset_sha256=BUNDLE, settings=dict(epochs=1))
        signature = hashlib.sha256(json.dumps(config, sort_keys=True).encode()).hexdigest()[:16]
        rows = [{"id": str(i), "fold": i} for i in range(5)]

        def assemble(path, wrong=False):
            parts = {"config.json": config, "locked.json": {"policy": {"epoch": 1}}}
            for i in range(5):
                scope = f"fold-{i + 1}"
                obs = {str(i): record("Ray", "Rav")}
                parts[scope + ".json"] = dict(run=f"{signature}/{scope}", history=[obs, obs])
            with ZipFile(path, "w") as z:
                hashes = []
                for name, x in parts.items():
                    data = json.dumps(x).encode()
                    digest = hashlib.sha256(data).hexdigest()
                    z.writestr(name, data)
                    hashes.append(f"{digest}  {name}\n")
                z.writestr("SHA256SUMS", "!" * int(wrong) + "".join(hashes))

        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp) / "probe.zip"
            assemble(p)
            e, epoch = read_colab(p, rows, None)
            self.assertEqual(epoch, 1)
            self.assertEqual(set(e), {str(i) for i in range(5)})
            with self.assertRaises(ValueError):
                read_colab(p, rows[1:], 1)
            assemble(p, True)
            with self.assertRaises(ValueError):
                read_colab(p, rows, 1)


if __name__ == "__main__":
    unittest.main()
