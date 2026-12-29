import base64
import io
import os
import re
import unittest
from unittest.mock import patch

import kitty_graphics as fixture


class GraphicsTests(unittest.TestCase):
    def test_stages(self):
        initial, replace, delete = [data for _, _, data in fixture.stages(50)]
        parts = re.findall(r"\x1b_G[^;]+;([A-Za-z0-9+/=]+)\x1b", initial)
        self.assertEqual(
            base64.b64decode(parts[0] + parts[1]), bytes.fromhex("ff000000ff00")
        )
        self.assertEqual(parts[2], parts[0] + parts[1])
        self.assertIn("x=1,y=0,w=1,h=1", initial)
        self.assertEqual(base64.b64decode(parts[3]), bytes.fromhex("ff000080"))
        self.assertIn("i=52,p=1", replace)
        self.assertIn("AAD//w==", replace)
        self.assertEqual(delete, "\x1b_Ga=d,d=I,i=51,q=2\x1b\\")

    @patch("sys.stdout", new_callable=io.StringIO)
    @patch("builtins.input", side_effect=KeyboardInterrupt)
    @patch("secrets.randbelow", return_value=49)
    def test_interrupt_restores_screen_and_deletes_only_fixture_images(
        self, _, read, output
    ):
        with self.assertRaises(KeyboardInterrupt):
            fixture.observe("windows")
        self.assertEqual(
            re.findall("a=d,([^\x1b]+)", output.getvalue()),
            [f"d=I,i={n},q=2" for n in (50, 51, 52)],
        )
        self.assertTrue(output.getvalue().endswith("\033[?1049l"))

    @patch("sys.stdout", new_callable=io.StringIO)
    @patch("builtins.input", side_effect=["ignored input", "y", "n", "s"])
    @patch("os.get_terminal_size", return_value=os.terminal_size((80, 24)))
    def test_only_structured_observations_are_kept(self, *_):
        self.assertEqual(
            fixture.observe("wslg"),
            {
                "host": "wslg",
                "observations": {
                    key: {"columns": 80, "rows": 24, "result": result}
                    for key, result in zip(
                        ("initial", "replace", "delete"), ("pass", "fail", "skipped")
                    )
                },
            },
        )
