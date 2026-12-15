"""Recheck the original Vision transcript without changing any archived files."""

import tempfile
import unittest
from pathlib import Path

from native.desktop import check_screens

SCREENS = (
    Path(__file__).resolve().parent / "evidence/native-20261215T043137311553Z/screens"
)


class SenderLabels(unittest.TestCase):
    def test_lookalike_a_keeps_distinct_input_names(self):
        name = "19-swapped.txt"
        raw = (SCREENS / name).read_text()
        self.assertIn("select \u0410", raw)
        with tempfile.TemporaryDirectory() as temp:
            copy = Path(temp)
            for item in SCREENS.iterdir():
                if item.name != name:
                    (copy / item.name).symlink_to(item)
            for label in ("A", "\u0410", "B", "\u0412", "", "X"):
                with self.subTest(label=label):
                    (copy / name).write_text(
                        raw.replace("select \u0410", f"select {label}")
                    )
                    if label in ("A", "\u0410"):
                        self.assertEqual(len(check_screens(copy, True)), 39)
                    else:
                        with self.assertRaisesRegex(ValueError, "19-swapped.*select A"):
                            check_screens(copy, True)
