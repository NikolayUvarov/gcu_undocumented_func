"""The Android return observer must not accept a stale device or a mixed boot."""
import unittest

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


if __name__ == "__main__":
    unittest.main()
