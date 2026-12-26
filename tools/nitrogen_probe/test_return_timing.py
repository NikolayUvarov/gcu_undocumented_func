"""The Android return observer must not accept a stale device or a mixed boot."""
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import return_timing as timing

BOOT = "01234567-1234-1234-1234-123456789abc"
ROWS = f"nitrogen\nV12.0.1.0.QEDMIXM\n1\n{BOOT}\n47.00 213.08\nbootloader\nreboot,bootloader\n{BOOT}\n"


def sample(rows=ROWS, elapsed=0.1, elapsed_mono=0.1):
    return timing.read_sample(lambda: rows, iter([100, 100 + elapsed]).__next__,
                              iter([100, 100 + elapsed_mono]).__next__)


class ReturnTiming(unittest.TestCase):
    def test_one_utc_send(self):
        log = "23:59:59.981 GUEST START\r\n00:00:00.125 GUEST SENT\r\n"
        self.assertEqual(timing.sent_time(log, "1970-01-02"), 86400.125)
        for bad in ("", "00:00:00.125 GUEST SENT?", log + log, "25:15:00.000 GUEST SENT"):
            with self.assertRaises(ValueError):
                timing.sent_time(bad, "1970-01-02")

    def test_identity_and_uptime(self):
        for bad in (ROWS.replace("nitrogen", "other"), ROWS.replace("QED", "OLD"), ROWS.replace(BOOT, BOOT[::-1], 1),
                    ROWS.replace("47.00", "NaN"), ROWS.replace("47.00", "0.00"), ROWS.replace("\n1\n", "\n0\n")):
            with self.assertRaises(ValueError):
                sample(bad)

    def test_slow_or_stepped_clock(self):
        for elapsed, mono in [(1, 1), (-1, 0), (0.3, 0.1)]:
            with self.assertRaises(ValueError):
                sample(ROWS, elapsed, mono)

    def test_seven_readings(self):
        b, stamp, _, _ = sample()
        self.assertAlmostEqual(stamp, 53.05)
        result = timing.measure(None, 37, b"old", lambda _: sample())
        self.assertEqual(result, dict(samples=7, low=16.05, median=16.05, high=16.05, max_rtt=0.1,
                                      firmware_reason="bootloader", android_reason="reboot,bootloader"))
        with self.assertRaises(ValueError):
            timing.measure(None, 37, b, lambda _: sample())

    def test_reasons_are_observations(self):
        reads = iter([sample()] * 6 + [sample(ROWS.replace("bootloader", "watchdog"))])
        with self.assertRaises(ValueError):
            timing.measure(None, 37, b"old", lambda _: next(reads))
        missing = ROWS.replace("reboot,bootloader", "").replace("bootloader", "")
        self.assertIsNone(timing.measure(None, 37, b"old", lambda _: sample(missing))["android_reason"])
        with self.assertRaises(ValueError):
            sample(ROWS.replace("bootloader", "a" * 97))

    def test_mixed_epochs_and_outliers(self):
        for outlier in [(b"other", 53, 0.1), (b"new", 54, 0.1), (b"new", 35, 0.1)]:
            reads = iter([(b"new", 53, 0.1, ("", ""))] * 6 + [outlier + (("", ""),)])
            with self.assertRaises(ValueError):
                timing.measure(None, 37, b"old", lambda _: next(reads))
        for sent in (60, -500):
            with self.assertRaises(ValueError):
                timing.measure(None, sent, b"old", lambda _: sample())


class TwoClocks(unittest.TestCase):
    log = "00:01:39.000 GUEST START\n00:01:40.000 GUEST SENT\n"

    def setUp(self):
        self.ref = timing.marker(self.log, 10.0, 10.005, 100.005)
        self.calls = 0

    def query(self):
        row = ROWS.replace("47.00", f"{47 + self.calls * 0.2:.2f}")
        self.calls += 1
        return row

    def observe(self, ref=None, log=None, raw=None, wall=None, old=b"old"):
        ticks = [100.35 + i / 10 for i in range(14)]
        return timing.observe(self.query, self.log if log is None else log, self.ref if ref is None else ref,
                              old, iter(raw or ticks).__next__, iter(wall or [t + 91.4 for t in ticks]).__next__)

    def test_same_seven_transactions_for_both_clocks(self):
        report = self.observe(log=self.log + "00:01:40.999 GUEST STOP\n")
        self.assertEqual(self.calls, 7)
        self.assertEqual(report["primary"], "CLOCK_MONOTONIC_RAW")
        self.assertEqual(report["raw"]["median"], 43.395)
        self.assertEqual(report["utc"]["median"], 44.8)
        self.assertEqual(report["marker_ms"], 5)
        self.assertEqual(report["drift_s"], [1.4, 1.4])
        self.assertNotIn(BOOT, json.dumps(report))
        self.assertNotIn(self.ref["host"], json.dumps(report))

    def test_stale_or_malformed_marker(self):
        for edits in ({"host": "previous"}, {"version": 1}, {"sent": 101}, {"raw": True},
                      {"utc": None}, {"utc": float("nan")}, {"utc": 10**400}, {"raw": 10.2},
                      {"previous": 10.01}, {"previous": -1}, {"extra": 0}):
            with self.subTest(fields=list(edits)), self.assertRaises(ValueError):
                self.observe(ref=dict(self.ref, **edits))
        for log in ("", self.log * 2, self.log.replace("START", "STALE"), self.log.replace("40.", "41.")):
            with self.assertRaises(ValueError):
                self.observe(log=log)
        self.assertEqual(self.calls, 0)

    def test_midnight(self):
        ref = timing.marker("23:59:59.999 GUEST SENT\r\n", 10, 10.002, 86400.001)
        self.assertEqual(ref["sent"], 86399.999)
        for wall in (100.15, 99.9):
            with self.assertRaises(ValueError):
                timing.marker(self.log, 10, 10.005, wall)

    def test_mixed_clocks_or_same_android_boot(self):
        for options in (dict(raw=[9]), dict(raw=[100., 100.1, 100.05]), dict(wall=[191., 191.25]),
                        dict(raw=[100., 101.1]), dict(old=sample()[0])):
            self.calls = 0
            with self.assertRaises(ValueError):
                self.observe(**options)

    def test_watch_private_marker_and_no_overwrite(self):
        with tempfile.TemporaryDirectory() as folder, patch("sys.stdout", new=io.StringIO()):
            log, stamp = Path(folder) / "guest", Path(folder) / "stamp"
            timing.watch(log, stamp, iter([10., 10.001, 10.006, 10.008]).__next__, lambda: 100.005,
                         lambda _: log.write_text(self.log.replace("\n", "\r\n")))
            self.assertEqual(stamp.stat().st_mode & 0o777, 0o600)
            self.assertEqual(self.observe(ref=json.loads(stamp.read_text()))["marker_ms"], 7)
            for paths in ((log, stamp), (log, log), (stamp.with_suffix(".new"), stamp)):
                with self.assertRaises(ValueError):
                    timing.watch(*paths)

    def test_watch_timeout(self):
        with tempfile.TemporaryDirectory() as folder, patch("sys.stdout", new=io.StringIO()):
            stamp = Path(folder) / "marker"
            with self.assertRaises(ValueError):
                timing.watch(Path(folder) / "guest", stamp, iter([0., 241.]).__next__)
            self.assertFalse(stamp.exists())

    def test_cli_rejects_incomplete_or_retired_protocol_before_adb(self):
        for flags in (["--date", "2026-12-25"], ["--log", "guest"], ["--marker", "watch"],
                      ["--watch"], ["--watch", "--log", "a", "--marker", "b", "--serial", "no"]):
            with patch("sys.argv", ["observer"] + flags), patch("sys.stderr", new=io.StringIO()), \
                    patch.object(timing.os, "umask"), patch.object(timing.subprocess, "check_output") as adb:
                with self.assertRaises(SystemExit):
                    timing.main()
                adb.assert_not_called()


if __name__ == "__main__":
    unittest.main()
