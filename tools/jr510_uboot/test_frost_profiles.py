"""100005-MOB-0069: only the selected POCO overlays supply peripheral nodes."""
from pathlib import Path
import re
import unittest

FILES = Path(__file__).resolve().parent / "files"
BOARD = FILES / "board/jlq/jr510"
BASE = FILES / "arch/arm/dts/jr510-frost.dts"


class Profiles(unittest.TestCase):
    def test_no_implicit_panel_on_an_unselected_profile(self):
        nodes = ("spi@34102000", "gpio@3450d000", "dsi@30620000", "i2c@34100000")
        for overlays, expected in [
            ((), (0, 0, 0, 0)),
            (("live-touch",), (1, 1, 1, 0)),
            (("touch",), (1, 1, 0, 0)),
            (("touch", "backlight"), (1, 1, 1, 0)),
            (("touch", "backlight", "accel"), (1, 1, 1, 1)),
        ]:
            with self.subTest(overlays=overlays):
                source = BASE.read_text() + "".join((BOARD / (name + ".dtsi")).read_text() for name in overlays)
                counts = tuple(len(re.findall(r"^\s*" + node + r"\s*\{", source, re.M)) for node in nodes)
                self.assertEqual(counts, expected)


if __name__ == "__main__":
    unittest.main()
