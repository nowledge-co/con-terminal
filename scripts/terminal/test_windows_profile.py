import json
import unittest

from windows_profile import summarize


def event(text):
    return "[2026-12-28T11:45:01Z INFO  con::perf] " + text + "\n"


class ProfileTests(unittest.TestCase):
    def test_keep_only_known_timing_fields_and_categories(self):
        result = summarize([
            "INFO con::perf] win_renderer draw_ms=90\n",
            event("win_renderer total_ms=NaN source=private"),
            event("win_renderer draw_ms=0.125 total_ms=1 source=private outcome=private file=private"),
            event("win_renderer outcome=pending source=waiting_in_flight backlog=true draw_ms=0.75"),
            event("win_render_frame generation=123456 total_ms=1.75 snapshot_ms=0.03"),
            event("private total_ms=9999"),
        ])
        self.assertNotIn("private", json.dumps(result))
        self.assertNotIn("123456", json.dumps(result))
        self.assertEqual(result["timings_ms"]["win_renderer.draw_ms"]["p95"], 0.75)
        self.assertEqual(result["renderer_sources"], {"waiting_in_flight": 1})
        self.assertEqual(result["renderer_backlog_events"], 1)
        self.assertEqual(result["events"]["win_renderer"], 2)

    def test_pending_is_not_a_new_image(self):
        read = event("conpty_read bytes=10 since_prev_ms=16.667")
        result = summarize([
            read, read, event("win_sync_render outcome=rendered total_ms=2.5"),
            read, event("win_sync_render outcome=pending total_ms=1.0"), read,
        ], limit=5)
        self.assertTrue(result["truncated"])
        self.assertEqual(result["trailing_reads_without_image"], 2)
        self.assertEqual(result["events"]["conpty_read"], 3)

    def test_coalesced_output_counts_stages_independently(self):
        result = summarize([
            event("conpty_output ingest_ms=1.25"),
            event("conpty_output ingest_ms=0.25"),
            event("win_output_wake queue_ms=8.0"),
            event("win_render_start dispatch_ms=10.0"),
        ])
        timings = result["timings_ms"]
        self.assertEqual(timings["conpty_output.ingest_ms"]["n"], 2)
        self.assertEqual(timings["win_output_wake.queue_ms"]["n"], 1)
        self.assertEqual(timings["win_render_start.dispatch_ms"]["p95"], 10.0)

    def test_direct_texture_is_an_image_without_strip_assembly(self):
        result = summarize([
            event("conpty_read since_prev_ms=16"),
            event("win_render_frame outcome=surface total_ms=1.0"),
            event("conpty_read since_prev_ms=17"),
            event("win_render_frame outcome=pending total_ms=0.2"),
            event("win_renderer outcome=surface total_ms=0.1"),
        ])
        self.assertEqual(result["outcomes"]["win_render_frame"], {"surface": 1, "pending": 1})
        self.assertNotIn("win_renderer", result["outcomes"])
        self.assertEqual(result["trailing_reads_without_image"], 1)

    def test_reject_unrelated_log(self):
        with self.assertRaisesRegex(ValueError, "No usable"):
            summarize([event("win_renderer total_ms=-0.5"), "unrelated"])
