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


class Observer(unittest.TestCase):
    boot = "mind-boot-12"
    header = b"[   10.441] effector(36) EFFECTOR: BOOT ID mind-boot-12 (NATIVE CONTRACT 1.6)"
    prefix = b"nvt_ts(31) [NVT_TS] PASSIVE GPIO61 "
    window = b"WINDOW 30012 MS LOW 0 HIGH 277 OUTPUT 0 UNSTABLE 0 GAPS 0"
    end = b"END 5781 MS LOW 40 HIGH 10 OUTPUT 0 UNSTABLE 0 GAPS 1"

    def measure(self, *records):
        return otg.observer(b"\n".join(self.header if row is None else
                            b"[%5d.000] " % row[0] + self.prefix + row[1] for row in records), self.boot)

    def test_quiet_window_and_bounded_output(self):
        ring = b"\n".join((b"[    8.000] " + self.prefix + b"High (USB ROLE UNCHANGED)",
                            self.header, b"[   14.000] shell(103) user input \xff",
                            b"[   37.000] " + self.prefix + self.window))
        result = otg.observer(ring, self.boot)
        self.assertIn("8000 ms  High", result)
        self.assertIn("high samples only", result)
        self.assertIn("partial trace", result)
        self.assertNotIn("user input", result)
        self.assertIn("low samples only", self.measure(None, (37, self.window.replace(b"0 HIGH 277", b"277 HIGH 0"))))

    def test_transition_and_inconclusive_last_interval(self):
        result = self.measure(None, (37, self.window), (42, b"Low (USB ROLE UNCHANGED)"), (43, self.end))
        self.assertIn("42000 ms  Low", result)
        self.assertIn("gaps 1  inconclusive", result)
        self.assertIn("END seen", result)
        self.assertIn("mixed inputs", self.measure(None, (43, self.end[:-1] + b"0")))

    def test_output_unstable_and_empty_do_not_report_stability(self):
        for field in (b"OUTPUT", b"UNSTABLE"):
            self.assertIn("inconclusive", self.measure(None, (37, self.window.replace(field+b" 0", field+b" 1"))))
        self.assertIn("inconclusive", self.measure(None, (1207, b"END 1200000 MS LOW 0 HIGH 0 OUTPUT 0 UNSTABLE 0 GAPS 0")))

    def test_sparse_and_short_windows_do_not_qualify(self):
        for row in (self.window.replace(b"277", b"3"),
                    b"END 200 MS LOW 2 HIGH 0 OUTPUT 0 UNSTABLE 0 GAPS 0",
                    b"END 1200000 MS LOW 1 HIGH 0 OUTPUT 0 UNSTABLE 0 GAPS 2"):
            self.assertIn("inconclusive", self.measure(None, (1207, row)))

    def test_each_report_needs_a_sample_in_its_own_window(self):
        low = b"Low (USB ROLE UNCHANGED)"
        with self.assertRaisesRegex(ValueError, "absent"):
            self.measure(None, (24, low), (37, self.window))
        self.assertIn("high samples only", self.measure(None, (24, low),
                      (37, self.window.replace(b"LOW 0", b"LOW 3")), (67, self.window)))

    def test_wrong_boot_pid_or_time(self):
        trace = b"\n".join((self.header, b"[   37.000] " + self.prefix + self.window))
        for data in (trace.splitlines()[1], trace + b"\n" + self.header,
                     trace.replace(b"12 (NATIVE", b"13 (NATIVE"),
                     trace + b"\n[   49.000] " + self.header.split(b"] ")[1].replace(b"12 ", b"13 "),
                     trace + b"\n[   43.000] " + self.prefix.replace(b"31", b"32") + self.end):
            with self.assertRaises(ValueError):
                otg.observer(data, self.boot)

    def test_malformed_and_impossible_summaries(self):
        for row in (self.window[:-1], self.window.replace(b"277", b"302"),
                    self.window.replace(b"30012", b"29000"), self.window+b"1 extra",
                    self.window.replace(b"277", b"0"), self.end[:-1] + b"51"):
            with self.assertRaises(ValueError):
                self.measure(None, (37, row))

    def test_missing_summaries_and_repeated_data(self):
        level = b"High (USB ROLE UNCHANGED)"
        for rows in ((), ((11, level),), ((11, level), (12, level), (37, self.window)),
                     ((37, self.window), (43, self.end), (44, level))):
            with self.assertRaises(ValueError):
                self.measure(None, *rows)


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
