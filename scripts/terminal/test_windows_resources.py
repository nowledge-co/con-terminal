import unittest
from windows_resources import summarize


class ResourceTests(unittest.TestCase):
    def setUp(self):
        self.report = dict(pid=42, frequency=1000, phases=[dict(mode="scroll", start=1000, end=2000)])
        self.samples = [
            dict(pid=42, qpc=t, cpu_seconds=c, working_set_bytes=m * 2**20)
            for t, c, m in [(900, 0, 900), (1000, 2, 10), (1400, 3, 20),
                            (1800, 3.2, 30), (2000, 6, 900)]
        ]

    def test_excludes_warmup_and_next_phase(self):
        self.assertEqual(summarize(self.report, self.samples)["scroll"], {
            "samples": 3, "cpu_percent_one_core": 150, "median_working_set_mib": 20,
        })

    def test_rejects_mixed_incomplete_or_reset_samples(self):
        for change in (dict(pid=45), dict(cpu_seconds=1), dict(cpu_seconds="nan"),
                       dict(working_set_bytes=0), dict(qpc=1700), dict(qpc=1400)):
            rows = self.samples.copy()
            rows[3] = rows[3] | change
            with self.subTest(change=change), self.assertRaises(ValueError):
                summarize(self.report, rows)
