"""Control the conditions under which an expensive read can be skipped."""

import unittest
from unittest.mock import Mock

from PIL import Image

try:
    if __package__:
        from .adaptive import NAMES, dispatch
        from .decision import decision
        from .patch_empty import recover
        from .refine import variants
    else:
        from adaptive import NAMES, dispatch
        from decision import decision
        from patch_empty import recover
        from refine import variants
    AVAILABLE = True
except ModuleNotFoundError as e:
    if e.name not in ("rapidfuzz", "onnxruntime", "cv2"):
        raise
    AVAILABLE = False


@unittest.skipUnless(AVAILABLE, "optional optical stack unavailable")
class RouteTests(unittest.TestCase):
    def test_budget(self):
        source = {k: dict(text="61", confidence=0.995) for k in NAMES}
        policy = {"cutoff": 0.02}
        fetch = Mock(side_effect=source.__getitem__)
        name, stage, seen = dispatch(fetch, policy)
        self.assertEqual((name, stage, fetch.call_count), ("ctc", "pair", 2))
        self.assertEqual(set(seen), {"ctc", "small"})
        source["small"].update(text="6l")
        self.assertEqual(dispatch(source.__getitem__, policy)[:2], ("ar", "ar_confirmed"))
        source["ar"].update(error=True)
        name, stage, seen = dispatch(source.__getitem__, policy)
        self.assertEqual((name, stage, len(seen)), (None, "full", 4))
        for r in source.values():
            r.update(text="")
        self.assertIsNone(dispatch(source.__getitem__, policy)[0])

    def test_agreement_cannot_bypass_context(self):
        ev = dict(proposed="61", context="identifier", changes=1)
        reads = dict(
            second="61", optical=[dict(text="61")], verification=dict(text="61", needs_review=False)
        )
        self.assertEqual(decision(ev, reads)[0], "preserve")
        ev.update(context="measured")
        self.assertEqual(decision(ev, reads)[0], "suggest")
        reads["verification"]["needs_review"] = True
        self.assertEqual(decision(ev, reads)[0], "review")

    def test_skip_healthy_reading(self):
        for row in [
            dict(words=[], prediction="61"),
            dict(words=[dict(text="line")], prediction=""),
        ]:
            self.assertIs(recover(row, None, None), row)

    def test_zero_ink(self):
        im = Image.new("RGBA", (18, 8), (0, 0, 0, 0))
        for v in variants(im):
            self.assertEqual(v.getextrema(), ((255, 255),) * 3)


if __name__ == "__main__":
    unittest.main()
