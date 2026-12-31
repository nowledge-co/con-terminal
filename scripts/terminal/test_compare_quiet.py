import unittest
import tempfile
from pathlib import Path
from compare_quiet import compare, renderer_evidence, capture_lines


class QuietComparison(unittest.TestCase):
    def setUp(self):
        self.runs = [
            dict(pid=i + 1, size=[121, 34], dpi=144, write_to_pixel_ms=[i + 1] * 14)
            for i in range(4)
        ]

    def test_keeps_order_drift_visible(self):
        self.runs[2]["write_to_pixel_ms"][-2:] = [400, 500]
        result = compare(self.runs)
        self.assertEqual(result["A"]["run_medians_ms"], [1, 4])
        self.assertEqual(result["B"]["run_medians_ms"], [2, 3])
        self.assertEqual(result["B"]["over_100ms"], 2)
        self.assertEqual(result["B"]["p95_ms"], 400)

    def test_rejects_unpaired_or_invalid_measurements(self):
        for change in (
            dict(pid=1),
            dict(dpi=96),
            dict(size=[120, 34]),
            dict(write_to_pixel_ms=[1] * 13),
            dict(write_to_pixel_ms=[float("nan")] * 14),
        ):
            with self.subTest(change=change), self.assertRaises(ValueError):
                compare([*self.runs[:3], self.runs[3] | change])

    def test_inline_proof_cannot_silently_degrade_to_timing_only(self):
        for group, run in zip("ABBA", self.runs):
            run["frame_counts"] = dict(surface=14 if group=="B" else 0, rendered=14 if group=="A" else 0)
        self.assertEqual(compare(self.runs, "B")["B"]["frame_counts"][1]["surface"], 14)
        for direct in (None, "A"):
            with self.assertRaises(ValueError):
                compare(self.runs, direct)
        for bad in (None, {}, {"surface":1, "rendered":14}, {"surface":0, "rendered":13}):
            self.runs[0]["frame_counts"] = bad
            with self.assertRaises(ValueError):
                compare(self.runs, "B")

    def test_renderer_evidence_excludes_midrun_fallback(self):
        def frame(outcome):
            return f"[INFO  con::perf] win_render_frame outcome={outcome} total_ms=2.5"

        strips = [frame("rendered")] * 14
        direct = [frame("surface")] * 14
        mixed = strips[:2] + [frame("pending")] + direct
        self.assertEqual(renderer_evidence(direct, "surface"), {"surface": 14, "rendered": 0})
        self.assertEqual(renderer_evidence(strips, "rendered")["rendered"], 14)
        for lines, expected in [
            (direct + strips[:1], "surface"), (mixed, "rendered"),
            (strips, "surface"), (direct[1:], "surface"),
            (strips + [frame("private")], "rendered"),
        ]:
            with self.assertRaises(ValueError):
                renderer_evidence(lines, expected)

    def test_excludes_setup_and_transparent_teardown(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "run.log"
            path.write_bytes(b"setup\r\nsurface\r\nteardown")
            self.assertEqual(capture_lines(path, {"profile_bytes": [7, 16]}), ["surface"])
            for offsets in (None, [-1, 16], [16, 7], [7, 500], [True, 16]):
                with self.assertRaises(ValueError):
                    capture_lines(path, {"profile_bytes": offsets})
