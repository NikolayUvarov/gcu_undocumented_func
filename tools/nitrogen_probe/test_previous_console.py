"""Synthetic archives only. No device or Android report is needed."""
import io
import json
import unittest
from unittest.mock import patch
import zipfile

import previous_console as console


ATTACH = b"[    1] ramoops: attached 0x400000@0xb0000000, ecc: 0/0\n"
BODY = b"Linux version 4.4.192-perf-g6859189\n" + ATTACH + b"reboot: Restarting system with command 'bootloader'\n"
HEADER = b"------ LAST KMSG (/proc/last_kmsg) ------\n"
PRIVATE = b"private text\n" + ATTACH.replace(b"0/0", b"1/2")
RESERVE = b"[    0] ramoops: msm_reserve_ramoops_memory addr=b0000000,size=400000\n"
SPLIT = b"[    0] ramoops: msm_reserve_ramoops_memory record_size=0,ftrace_size=0\n"
BANNER = b"<6>[    0.000000] Linux version 4.4.192-perf-g6859189 (private)\n"
REBOOT = b"<0>[ 103.09000] reboot: Restarting system with command 'bootloader'\n"
SEQUENCE = BANNER + RESERVE + SPLIT + ATTACH + REBOOT


def archive(entries):
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name, data in entries:
            z.writestr(name, data)
    out.seek(0)
    return out


class PreviousConsole(unittest.TestCase):
    def test_standalone_wins_without_opening_other_entries(self):
        for name in ("FS/sys/fs/pstore/console-ramoops-0", "FS/sys/fs/pstore/console-ramoops",
                     "FS/proc/last_kmsg", "LAST KMSG.txt", "console-ramoops-1"):
            with self.subTest(name=name):
                data = archive([("bugreport-a.txt", HEADER + PRIVATE), (name, BODY), ("FS/app/private", PRIVATE)])
                opened = []
                original = zipfile.ZipFile.open

                def record(z, member):
                    opened.append(member.filename)
                    return original(z, member)

                with patch.object(zipfile.ZipFile, "open", record):
                    result = console.inspect(data)
                self.assertEqual(opened, [name])
                self.assertTrue(result["expected_layout"])
                self.assertTrue(result["stock_build_seen"])
                self.assertEqual(result["lines_after_bootloader_restart"], 0)
                self.assertEqual(result["bytes"], len(BODY))
                self.assertEqual(result["source"], "standalone")

    def test_inline_stops_at_next_header(self):
        data = archive([("bugreport-a.txt", PRIVATE + HEADER + BODY + b"------ NEXT ------\n" + PRIVATE)])
        result = console.inspect(data)
        self.assertEqual(result["source"], "inline")
        self.assertEqual(result["bytes"], len(BODY))
        self.assertTrue(result["expected_layout"])

    def test_do_not_infer_layout_or_boot_from_a_filename(self):
        result = console.inspect(archive([("last_kmsg", b""), ("bugreport-main.txt", HEADER + BODY)]))
        self.assertFalse(result["expected_layout"])
        self.assertIsNone(result["lines_after_bootloader_restart"])
        self.assertEqual(result["bytes"], 0)

    def test_mismatch_multiple_or_denied(self):
        for data in (PRIVATE, ATTACH * 2, BODY + b"Permission denied", ATTACH.replace(b"400000", b"200000"),
                     ATTACH.replace(b"b0000000", b"a0000000"), b"other: attached 0x400000@0xb0000000, ecc: 0/0\n"):
            result = console.inspect(archive([("last_kmsg", data)]))
            self.assertFalse(result["expected_layout"])
            self.assertNotIn("private", json.dumps(result))

    def test_reject_missing_or_ambiguous_console(self):
        for entries in ([("last_kmsg", BODY), ("console-ramoops", BODY)], [("FS/app/last_kmsg", BODY)],
                        [("bugreport-a.txt", PRIVATE)], [("bugreport-a.txt", BODY), ("bugreport-b.txt", BODY)]):
            with self.assertRaises(console.Refused):
                console.inspect(archive(entries))

    def test_bound_both_forms(self):
        with patch.object(console, "MAX_CONSOLE", len(BODY) - 1):
            for member in (("last_kmsg", BODY), ("bugreport-inline.txt", HEADER + BODY)):
                with self.assertRaises(console.Refused):
                    console.inspect(archive([member]))

    def test_later_restart_cancels_bootloader_marker(self):
        result = console.inspect(archive([("last_kmsg", BODY + b"Restarting system\n")]))
        self.assertEqual(result["restarts"], 2)
        self.assertIsNone(result["lines_after_bootloader_restart"])

    def test_stock_sequence_needs_one_boot_in_order(self):
        for filename, contents in (("last_kmsg", SEQUENCE), ("bugreport-1.txt", HEADER + SEQUENCE)):
            result = console.inspect(archive([(filename, contents)]))
            self.assertTrue(result["stock_sequence"])
            self.assertEqual(result["kernel_banners"], 1)
            self.assertEqual(result["uptime_regressions"], 0)
            self.assertNotIn("private", json.dumps(result))
        for payload in (RESERVE + SPLIT + BODY, BANNER + ATTACH + REBOOT, BANNER + RESERVE + SPLIT + ATTACH,
                        SEQUENCE.replace(BANNER, b"4.4.192-perf-g6859189\n"),
                        SEQUENCE.replace(b"g6859189", b"g6859189-other"),
                        SEQUENCE.replace(b"command 'bootloader'", b"command 'not-bootloader'"),
                        SEQUENCE + b"Permission denied\n"):
            result = console.summarize(payload.splitlines(True))
            self.assertFalse(result["stock_sequence"])

    def test_no_agreement_across_a_restart_or_second_kernel(self):
        for split in (BANNER, BANNER.replace(b"4.4.192", b"4.9.1"), REBOOT, b"Restarting system\n"):
            payload = BANNER + RESERVE + SPLIT + split + ATTACH + REBOOT
            result = console.inspect(archive([("console-ramoops", payload)]))
            self.assertTrue(result["expected_layout"])
            self.assertFalse(result["reservation_agrees"])
            self.assertFalse(result["stock_sequence"])
            self.assertIsNone(result["lines_after_bootloader_restart"])
        result = console.summarize((BANNER + RESERVE + SPLIT + REBOOT + ATTACH).splitlines(True))
        self.assertFalse(result["reservation_agrees"])

    def test_uptime_regression_uses_the_same_units_for_different_precision(self):
        for pair in (b"<4>[0.9] A\n[  0.899999999] B\n", b"[ 71.00] A\n<0>[0] B\n"):
            data = BANNER + RESERVE + SPLIT + pair + ATTACH + REBOOT
            result = console.summarize(data.splitlines(True))
            self.assertEqual(result["uptime_regressions"], 1)
            self.assertFalse(result["reservation_agrees"])
            self.assertFalse(result["stock_sequence"])
        equal = b"<7>[  0.09] A\n[0.090000000] B\n"
        data = BANNER + RESERVE + SPLIT + equal + ATTACH + REBOOT
        self.assertTrue(console.summarize(data.splitlines(True))["stock_sequence"])

    def test_check_reservation_only_in_the_previous_console(self):
        payload = RESERVE + SPLIT + BODY
        for name, data in (("console-ramoops", payload), ("bugreport-device.txt", HEADER + payload)):
            result = console.inspect(archive([(name, data)]))
            self.assertTrue(result["reservation_agrees"])
            self.assertEqual(result["reservation_lines"], 2)
            self.assertNotIn("b0000000", json.dumps(result))
        data = archive([("bugreport-main.txt", RESERVE + SPLIT + HEADER + BODY)])
        result = console.inspect(data)
        self.assertEqual(result["reservation_lines"], 0)
        self.assertTrue(result["expected_layout"])
        self.assertFalse(result["reservation_agrees"])

    def test_require_unique_ordered_reservation_and_attachment(self):
        for early in (SPLIT, RESERVE, SPLIT + RESERVE, RESERVE * 2 + SPLIT, RESERVE + SPLIT * 2,
                      RESERVE.replace(b"b0000000", b"a0000000") + SPLIT,
                      RESERVE.replace(b"400000", b"4000000") + SPLIT,
                      RESERVE + SPLIT.replace(b"=0", b"=10"), RESERVE + SPLIT + PRIVATE):
            self.assertFalse(console.summarize((early + BODY).splitlines(True))["reservation_agrees"])
        for stream in (BODY + RESERVE + SPLIT, RESERVE + SPLIT + BODY + b"Permission denied\n"):
            self.assertFalse(console.summarize(stream.splitlines(True))["reservation_agrees"])


if __name__ == "__main__":
    unittest.main()
