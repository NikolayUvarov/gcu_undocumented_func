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

    def test_reboot_series_and_unstable_relay_limit(self):
        for duration, code, expected in [(60, 0, 8), (59, 0, 5), (120, 1, 5), (0, 0, 5)]:
            with self.subTest(duration=duration, code=code):
                now, opened = [0], []

                def run(cmd, timeout):
                    opened.append(cmd[-1])
                    self.assertIsNone(timeout)
                    now[0] += duration
                    return SimpleNamespace(returncode=code)

                def probe(root, serial):
                    self.assertEqual(serial, "bench")
                    return f"ttyACM{len(opened)}" if len(opened) < 8 else None

                result = sd_relay.supervise("bench", "relay", None, probe=probe, run=run,
                    sleep=lambda t: now.__setitem__(0, now[0] + t), clock=lambda: now[0])
                self.assertEqual(opened, [f"/dev/ttyACM{i}" for i in range(expected)])
                self.assertEqual(result, 0 if expected == 8 else 1)

    def test_a_stable_session_resets_only_the_retry_budget(self):
        now, calls = [0], []
        durations = iter([1, 1, 1, 1, 60, 1, 1, 1, 1, 1])

        def run(cmd, timeout):
            self.assertEqual(timeout, 300 - now[0])
            calls.append(timeout)
            now[0] += next(durations)
            return SimpleNamespace(returncode=0)

        result = sd_relay.supervise("bench", "relay", 300, probe=lambda *_: "ttyACM2", run=run,
            sleep=lambda t: now.__setitem__(0, now[0] + t), clock=lambda: now[0])
        self.assertEqual(result, 1)
        self.assertEqual(len(calls), 10)

    def test_reattach_only_original_shared_device(self):
        from unittest.mock import Mock
        import json
        import subprocess
        device = dict(BusId="1-2", InstanceId=r"USB\VID_31EF&PID_4EE0\AB12",
                      PersistedGuid="bound", ClientIPAddress=None, StubInstanceId=None)

        def state(devices):
            return Mock(return_value=SimpleNamespace(stdout=json.dumps({"Devices": devices}).encode()))

        run = state([device])
        self.assertTrue(sd_relay.reattach("1-2", "ab12", run))
        self.assertEqual(run.call_args.args[0], ["usbipd.exe", "attach", "--wsl", "--busid", "1-2"])
        for devices in ([], [device, device], [dict(device, BusId="3-4")], [dict(device, InstanceId="other")],
                        [dict(device, PersistedGuid=None)], [dict(device, ClientIPAddress="other")],
                        [dict(device, StubInstanceId="attached")], [{}]):
            run = state(devices)
            self.assertFalse(sd_relay.reattach("1-2", "ab12", run))
            self.assertEqual(run.call_count, 1)
        with self.assertRaises(ValueError):
            sd_relay.reattach("all", "ab12", state([device]))
        self.assertFalse(sd_relay.reattach("1-2", "ab12", Mock(side_effect=subprocess.TimeoutExpired("test", 1))))

    def test_reboot_longer_than_fifteen_seconds(self):
        from unittest.mock import patch
        elapsed = [0]
        opened = []
        def probe(root, serial):
            return {0: "ttyACM0", 55: "ttyACM1"}.get(elapsed[0])
        def run(cmd, timeout):
            opened.append(cmd[-1])
            return SimpleNamespace(returncode=0)
        with patch.object(sd_relay, "reattach", return_value=False) as attach:
            result = sd_relay.supervise("ab12", "relay", 240, busid="1-2", probe=probe, run=run,
                                        sleep=lambda t: elapsed.__setitem__(0, elapsed[0] + t), clock=lambda: elapsed[0])
            attach.assert_called_with("1-2", "ab12")
        self.assertEqual(result, 0)
        self.assertEqual(opened, ["/dev/ttyACM0", "/dev/ttyACM1"])


if __name__ == "__main__":
    unittest.main()
