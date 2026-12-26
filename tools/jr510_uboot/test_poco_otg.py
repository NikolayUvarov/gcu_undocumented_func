"""POCO USB role observations on synthetic inputs (100005-MOB-0074)."""
import unittest

import poco_otg as otg


def trace():
    tags = []
    for i, tag in enumerate(otg.STAGES):
        if i:
            tags.append("change")
        tags.extend([tag] * (12 if i == 8 else 5))
    lines = [otg.START]
    for second, tag in zip(range(60, 0, -1), tags):
        bits = {"empty": "101", "change": "110"}.get(tag, "000")
        lines.append(f"{tag} USB {second:02}  ID up/open/up {bits}  PON 00  08 00  0A 00")
    return lines + [otg.END]


class Passive(unittest.TestCase):
    def reject(self, lines):
        with self.assertRaises(ValueError):
            otg.monitor("\n".join(lines))

    def test_candidate_tracks_both_orientations_and_returns(self):
        self.assertIn("56,50,44,38,32,26,20,14,8", otg.monitor("\n".join(trace())))

    def test_incomplete_or_mixed_runs(self):
        lines = trace()
        self.reject(lines[1:])
        self.reject(lines + lines)
        self.reject(lines[:-1])
        self.reject(lines[:4] + lines[5:])
        lines[6] = lines[5]
        self.reject(lines)

    def test_power_even_during_a_change(self):
        for key, value in (("PON", "01"), ("PON", "ff"), ("08", "e0"), ("08", "08"), ("0A", "80")):
            lines = trace()
            lines[6] = lines[6].replace(key + " 00", key + " " + value)
            self.reject(lines)

    def test_stuck_or_unstable_id(self):
        for bits in ("111", "101", "100", "001"):
            lines = trace()
            lines[8] = lines[8].replace("000", bits)
            self.reject(lines)

    def test_wrong_orientation_or_short_interval(self):
        for stage in ("mouse-a", "empty", "change"):
            lines = trace()
            lines[7] = lines[7].replace("a USB", stage + " USB")
            self.reject(lines)
        lines = trace()
        lines[5] = lines[5].replace("empty", "change")
        self.reject(lines)

    def test_no_gaps_within_a_settled_interval(self):
        lines = trace()
        lines[57] = lines[57].replace("empty", "change")
        self.reject(lines)


class Routing(unittest.TestCase):
    def setUp(self):
        self.props = {
            otg.ID: {"compatible": "jlq,extcon-usb-gpio", "phandle": "34", "id-gpio": "30 3d 0"},
            otg.PINS: {"phandle": "30"},
            otg.PHY: {"compatible": "jlq,jlq-usb-phy", "usb-dev-extcons": "4-006b 4-003b"},
            otg.MANAGER: {"compatible": "jlq,charger-manager", "usb-dev-extcons": "4-006b 4-003b"},
        }

    def get(self, node, key, fmt="s"):
        properties = self.props[node]
        return properties[key] if key else "\n".join(properties)

    def test_selection(self):
        self.assertEqual(otg.selection("6,14,17"), (6, 14, 17))
        for indices in ("6,14", "14,6,17", "6,14,14", "6,14,17,17", "06,14,17", "6,14,17\n", "6,14,0"):
            with self.assertRaises(ValueError):
                otg.selection(indices)

    def test_both_consumers(self):
        self.assertIn("no ID consumer", otg.route(self.get))
        for node in (otg.PHY, otg.MANAGER):
            del self.props[node]["usb-dev-extcons"]
            self.props[node]["extcon"] = "32 34"
        self.assertIn("references GPIO61", otg.route(self.get))
        self.props[otg.MANAGER]["extcon"] = "34 32"
        with self.assertRaises(ValueError):
            otg.route(self.get)

    def test_ambiguous_merged_tree(self):
        for node, key, value in ((otg.MANAGER, "extcon", "32 34"), (otg.PHY, "usb-id-extcons", "34"),
                                 (otg.ID, "id-gpio", "33 3d 0"), (otg.ID, "status", "disabled")):
            old = self.props[node].copy()
            self.props[node][key] = value
            with self.assertRaises(ValueError):
                otg.route(self.get)
            self.props[node] = old

    def test_mixed_consumers(self):
        del self.props[otg.PHY]["usb-dev-extcons"]
        self.props[otg.PHY]["extcon"] = "32 34"
        with self.assertRaises(ValueError):
            otg.route(self.get)


if __name__ == "__main__":
    unittest.main()
