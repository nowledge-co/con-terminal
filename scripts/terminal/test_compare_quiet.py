import unittest
from compare_quiet import compare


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
