"""Synthetic receiver measurements for MOB-0045."""
import json
import math
import unittest

import poco_power as power


def record():
    samples = {}
    for cap in (2, 5):
        samples[str(cap)] = dict(pdev_half_dbm=2*cap, vdev_dbm=cap,
                                 start_dbm=cap, stats_half_dbm=2*cap, rssi_dbm=[-55 + cap]*50)
    return dict(date="2026-12-17", firmware="sample", board="unit", receiver="other",
                distance_cm=100, country="UZ", mhz=2447, samples=samples)


def compare(data):
    return power.compare(json.dumps(data).encode(), "sample", "unit")


class Power(unittest.TestCase):
    def test_signed_difference_and_closed_interval(self):
        for drop in (-3, 0, 1, 1.5, 3, 4.5, 5):
            data = record()
            data["samples"]["2"]["rssi_dbm"] = [-50-math.floor(drop)]*25 + [-50-math.ceil(drop)]*25
            self.assertEqual(compare(data), (-50, -50-drop, 1.5 <= drop <= 4.5))

    def test_median_ignores_an_outlier(self):
        data = record()
        data["samples"]["5"]["rssi_dbm"][0] = -125
        self.assertEqual(compare(data), (-50, -53, True))

    def test_wrong_bench_or_channel(self):
        for field, value in (("firmware", "unknown"), ("board", "other"), ("receiver", ""),
                             ("distance_cm", True), ("mhz", 2412), ("country", "00"), ("date", "2026-02-30")):
            with self.assertRaises(ValueError):
                compare(dict(record(), **{field: value}))

    def test_incomplete_stale_or_unusable_measurements(self):
        for key, value in (("vdev_dbm", 4), ("vdev_dbm", 5), ("pdev_half_dbm", 10), ("stats_half_dbm", 10),
                           ("start_dbm", 5), ("rssi_dbm", [-55]*49), ("rssi_dbm", [-55]*51),
                           ("rssi_dbm", [0]*50), ("rssi_dbm", [-127]*50), ("rssi_dbm", [False]*50)):
            data = record()
            data["samples"]["2"][key] = value
            with self.assertRaises(ValueError):
                compare(data)

    def test_refuse_the_old_unit_or_mixed_units(self):
        for mixed in (False, True):
            data = record()
            item = data["samples"]["5"]
            item["vdev_half_dbm"] = 10
            if not mixed:
                del item["vdev_dbm"]
            with self.assertRaisesRegex(ValueError, "obsolete vdev_half_dbm"):
                compare(data)

    def test_duplicate_missing_and_private_fields(self):
        raw = json.dumps(record()).encode()
        with self.assertRaises(ValueError):
            power.compare(b'{"mhz":2447,'+raw[1:], "sample", "unit")
        for data in (dict(record(), ssid="test"), dict(record(), samples={}), {}):
            with self.assertRaises(ValueError):
                compare(data)


if __name__ == "__main__":
    unittest.main()
