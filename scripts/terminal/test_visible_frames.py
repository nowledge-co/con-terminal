import importlib.util
import os
from pathlib import Path
import unittest
import tempfile

from visible_frames import percentiles, summarize


spec = importlib.util.spec_from_file_location(
    "fixture", Path(__file__).with_name("visible-frame-fixture.py")
)
fixture = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fixture)


class VisibleFrameTests(unittest.TestCase):
    def test_record_renderer_retains_only_measured_counts(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "profile"
            private = b"unrelated user data\r\n"
            frame = b"[INFO  con::perf] win_render_frame outcome=surface total_ms=2.5\r\n"
            content = private + frame * 14
            path.write_bytes(content + frame.replace(b"surface", b"rendered"))
            report = {"profile_bytes": [len(private), len(content)]}
            fixture.record_renderer(report, path, "surface")
            self.assertEqual(report, {"frame_counts": {"surface":14, "rendered":0}})

    def test_quiet_markers_alternate_without_scrolling(self):
        size = os.terminal_size((121, 34))
        first, second = (fixture.marker(i, size) for i in range(2))
        self.assertNotEqual(first, second)
        self.assertEqual(first, fixture.marker(2, size))
        self.assertIn("48;2;62;108;90m", first)
        self.assertIn("48;2;119;73;90m", second)
        self.assertEqual(first.count(" " * 120 + "\r\n"), 31)
        self.assertNotIn(" " * 121, first)

    def test_full_redraw_moves_every_row_without_wrapping(self):
        first = fixture.frame("redraw", 0, 40, 10)
        second = fixture.frame("redraw", 1, 40, 10)
        self.assertEqual(first.count("\033["), 10)
        self.assertNotEqual(first[-30:], second[-30:])
        for row in first.split("\033[")[1:]:
            self.assertEqual(len(row.split("H")[1]), 39)
        self.assertEqual(fixture.frame("sparse", 0, 40, 10).count("\033["), 2)
        scroll = fixture.frame("scroll", 0, 40, 10)
        self.assertTrue(scroll.startswith("\033[10;1H"))
        self.assertTrue(scroll.endswith("\r\n"))

    def setUp(self):
        self.report = dict(
            pid=42,
            frequency=1000,
            phases=[dict(mode="scroll", start=100, end=200, writes=6)],
        )
        self.rows = [
            dict(
                ProcessID="42",
                SwapChainAddress="a",
                TimeInQPC=str(qpc),
                MsBetweenDisplayChange=ms,
                MsUntilDisplayed=ms,
                MsGPUBusy="1.5",
            )
            for qpc, ms in [
                (90, "50"),
                (100, "16"),
                (150, "NA"),
                (180, "33"),
                (200, "99"),
            ]
        ]

    def test_ignore_other_processes_warmup_and_missing_display_times(self):
        self.rows.append(dict(ProcessID="24", SwapChainAddress="b"))
        data = summarize(self.report, self.rows)["scroll"]
        self.assertEqual(data["presents"], 3)
        self.assertEqual(data["writes_per_second"], 60)
        self.assertEqual(data["MsUntilDisplayed"], dict(n=2, p50=16, p95=33, p99=33))
        self.assertEqual(data["MsGPUBusy"]["n"], 3)

    def test_reject_partial_mixed_or_invisible_capture(self):
        for bad in (
            self.rows[:-1],
            self.rows[2:],
            self.rows + [dict(self.rows[0], SwapChainAddress="b")],
            [dict(row, MsUntilDisplayed="NA") for row in self.rows],
        ):
            with self.assertRaises(ValueError):
                summarize(self.report, bad)

    def test_writer_jitter_is_independent_of_present_count(self):
        phase = self.report["phases"][0]
        self.assertNotIn("MsBetweenWrites", summarize(self.report, self.rows)["scroll"])
        for row in self.rows:
            row.update(MsBetweenPresents="16", MsInPresentAPI="1", MsRenderPresentLatency="4")
        phase["writes_qpc"] = [101, 117, 149, 151, 166, 182]
        data = summarize(self.report, self.rows, 60)["scroll"]
        self.assertEqual(data["MsBetweenWrites"], dict(n=5, p50=16, p95=32, p99=32))
        self.assertEqual(data["long_write_intervals"], 1)
        self.assertEqual(data["gaps"]["long_present"], 0)
        for bad in ([], [99, 110, 120, 130, 140, 150], [101, 110, 120, 130, 140, 200],
                    [101, 110, 109, 130, 140, 150]):
            phase["writes_qpc"] = bad
            with self.assertRaises(ValueError):
                summarize(self.report, self.rows)

    def test_pair_intervals_on_the_same_present_only(self):
        for row, gap in zip(self.rows, ["50", "30", "33", "15", "99"]):
            row.update(MsBetweenPresents=gap, MsInPresentAPI="1", MsRenderPresentLatency="4")
        data = summarize(self.report, self.rows, 60)["scroll"]
        self.assertEqual(data["gaps"], dict(
            threshold_ms=25, paired=2, long_present=1, long_display=1, both=0
        ))
        self.assertEqual(summarize(self.report, self.rows, 120)["scroll"]["gaps"]["both"], 2)
        for hz in (0, float("nan"), float("inf")):
            with self.assertRaises(ValueError):
                summarize(self.report, self.rows, hz)

    def test_nearest_rank_excludes_na_and_rejects_invalid_samples(self):
        self.assertEqual(
            percentiles([str(i) for i in range(1, 101)] + ["NA"])["p95"], 95
        )
        for invalid in ["-1", "NaN", "inf"]:
            with self.assertRaises(ValueError):
                percentiles([invalid])
