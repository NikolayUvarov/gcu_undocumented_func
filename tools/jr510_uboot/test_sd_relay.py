"""Offline checks for USB relay selection and restart."""
from pathlib import Path
from types import SimpleNamespace
import tempfile
import unittest
import sd_relay


class Relay(unittest.TestCase):
    def test_identity(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for n in range(2):
                usb = root / f"ttyACM{n}"
                (usb / "device").mkdir(parents=True)
                for field, value in zip(("idVendor", "idProduct", "product", "serial"),
                                        ("31ef", "4ee0", "MIND Core link", f"bench{n}")):
                    (usb / field).write_text(value + "\n")
            self.assertIsNone(sd_relay.match(root, "other"))
            self.assertEqual(sd_relay.match(root, "bench1"), "ttyACM1")
            with self.assertRaises(ValueError):
                sd_relay.match(root, "")
            (usb / "serial").write_text("bench0")
            with self.assertRaises(ValueError):
                sd_relay.match(root, "bench0")
            (usb / "product").write_text("fastboot")
            self.assertEqual(sd_relay.match(root, "bench0"), "ttyACM0")

    def test_attached_session_ends_on_detach(self):
        clock = [0]
        calls = []

        def run(cmd, timeout):
            calls.append(timeout)
            clock[0] += 4000
            return SimpleNamespace(returncode=0)

        result = sd_relay.supervise("bench", "relay", None, probe=lambda *_: "ttyACM3" if not calls else None,
                                    run=run, sleep=lambda t: clock.__setitem__(0, clock[0] + t), clock=lambda: clock[0])
        self.assertEqual(result, 0)
        self.assertEqual(calls, [None])

    def test_reopen_with_new_port_and_stop(self):
        ports = iter([None, "ttyACM1", None, "ttyACM3"])
        calls = []
        elapsed = [0]

        def run(cmd, timeout):
            calls.append(cmd)
            return SimpleNamespace(returncode=1)

        def sleep(t):
            elapsed[0] += t

        def check(probe):
            return sd_relay.supervise("bench", "relay", 200, probe=probe, run=run, sleep=sleep, clock=lambda: elapsed[0])

        self.assertEqual(check(lambda *_: next(ports, None)), 0)
        self.assertEqual(calls, [["relay", "/dev/ttyACM1"], ["relay", "/dev/ttyACM3"]])
        calls.clear()
        self.assertEqual(check(lambda *_: "ttyACM2"), 1)
        self.assertEqual(len(calls), 5)
        self.assertEqual(check(lambda *_: None), 1)
