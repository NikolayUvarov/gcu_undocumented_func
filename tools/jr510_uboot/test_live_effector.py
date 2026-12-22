"""POCO C40 Live profile and donor isolation (100005-MOB-0048)."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ramvol  # noqa: E402
import sd_releases  # noqa: E402


class LiveEffector(unittest.TestCase):
    config = ("# private operator note\neffector-config 1\nserver https://example.test:8443/effector\n"
              f"pin leaf:{'ab'*32}\npin spki:{'cd'*32}\naddress 192.0.2.4\nhostname old-board\ntoken none\n")

    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.work = Path(work.name)
        self.endpoint = self.work / "effector.conf"
        self.endpoint.write_text(self.config)
        self.files = dict.fromkeys(ramvol.LIVE_SERVICES, b"service")

    def test_profile(self):
        for name in ("agent_id", "token", "journal", "policy", "netpolicy.txt"):
            (self.work / name).write_text("donor")
        ramvol.live_effector(self.files, self.endpoint, self.work)
        self.assertEqual(self.files.keys() - ramvol.LIVE_SERVICES, {
            "data/mode.conf", "netpolicy.txt", "data/effector/effector.conf", "data/effector/policy"})
        endpoint = self.files["data/effector/effector.conf"].decode()
        self.assertIn("hostname mind-poco-c40-live\ntoken none\n", endpoint)
        self.assertNotIn("old-board", endpoint)
        self.assertNotIn("operator note", endpoint)
        self.assertIn(f"pin leaf:{'ab'*32}\npin spki:{'cd'*32}\n", endpoint)
        self.assertEqual(self.files["data/mode.conf"], b"maintenance\n")
        self.assertEqual(self.files["netpolicy.txt"], b"effector 192.0.2.4 tcp 8443 31536000 10000000000\n")
        self.assertEqual(self.files["data/effector/policy"],
                         b"effector-policy 1\nagent on\nlog ring\nupdate check\nmax-bytes 1048576\n")

    def test_card_reboot_is_independent_of_update_and_never_copied_from_a_donor(self):
        (self.work / "policy").write_bytes(b"effector-policy 1\nagent on\nreboot on\n")
        ramvol.live_effector(self.files, self.endpoint, self.work)
        for install in (False, True):
            for reboot in (False, True):
                with self.subTest(install=install, reboot=reboot):
                    card = self.files.copy()
                    sd_releases.configure_card(card, allow_install=install, allow_reboot=reboot)
                    expected = b"effector-policy 1\nagent on\nlog ring\n"
                    expected += (b"update apply\nmax-bytes 67108864\n" if install
                                 else b"update check\nmax-bytes 1048576\n")
                    if reboot:
                        expected += b"reboot on\n"
                    self.assertEqual(card["data/effector/policy"], expected)
                    self.assertEqual(card["data/mode.conf"], b"maintenance\nremote-update\n" if install else b"maintenance\n")
                    self.assertEqual(card["netpolicy.txt"], self.files["netpolicy.txt"])
        self.assertNotIn(b"reboot", self.files["data/effector/policy"])

    def test_donor_direct_address_is_validated_but_not_copied(self):
        self.endpoint.write_text(self.config + "direct 192.168.1.8:8080\n")
        ramvol.live_effector(self.files, self.endpoint, self.work)
        self.assertNotIn(b"direct ", self.files["data/effector/effector.conf"])
        self.assertNotIn(b"192.168.1.8", self.files["netpolicy.txt"])

    def test_invalid_endpoints(self):
        for old, new in (("https:", "http:"), ("token none", ""), ("token none", "token bad"),
                         ("192.0.2.4", "127.0.0.1"), ("192.0.2.4", "224.0.0.1"), ("ab"*32, "00"*32),
                         ("old-board", "bad\nagent on"), ("old-board", "ok\ndirect 192.0.2.4:8080"), ("operator", "z"*2048)):
            self.endpoint.write_text(self.config.replace(old, new))
            with self.subTest(case=new[:24]), self.assertRaises(ValueError):
                ramvol.live_effector(self.files, self.endpoint, self.work)
            self.assertEqual(set(self.files), ramvol.LIVE_SERVICES)

    def test_donor(self):
        for name in ("Data/effector/token", "SYSTEM\\effector\\journal", "NETPOLICY.TXT", "AUTORUN.MSH"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                ramvol.live_effector({**self.files, name: b"donor"}, self.endpoint, self.work)
        del self.files["effector_gw.elf"]
        with self.assertRaises(ValueError):
            ramvol.live_effector(self.files, self.endpoint, self.work)

    def test_trusted_host_utc_is_explicit_and_preserves_the_restart(self):
        self.assertNotIn(b"date set", ramvol.autorun(1))
        timed = ramvol.autorun(2, bench_utc=True)
        self.assertRegex(timed, rb"\ndate set 20\d\d-\d\d-\d\d \d\d:\d\d:\d\d\n")
        self.assertEqual(timed.count(b"sleep(60000)"), 2)
        self.assertTrue(timed.endswith(b"reboot -f\n"))
        ramvol.check_autorun(timed)
        stay = ramvol.autorun(0, bench_utc=True)
        self.assertIn(b"date set ", stay)
        self.assertNotIn(b"reboot", stay)

    def test_catalog_is_bounded_and_cannot_add_a_recovery_order(self):
        catalog = self.work / "catalog"
        for name in ("keys/current", "channels/stable", "timestamps/stable", "recovery/stable", "other"):
            path = catalog / name
            path.parent.mkdir(exist_ok=True, parents=True)
            path.write_bytes(b"metadata")
        files = {"data/effector/effector.conf": b"test"}
        ramvol.add_catalog(files, catalog)
        self.assertEqual(len(files), 5)
        self.assertNotIn("data/catalog/recovery/stable", files)
        self.assertIn(b"automatic none", files["update.txt"])
        with self.assertRaises(ValueError):
            ramvol.add_catalog(files, catalog)
        (catalog / "keys/current").write_bytes(bytes(65537))
        with self.assertRaises(ValueError):
            ramvol.add_catalog({"data/effector/effector.conf": b"test"}, catalog)

    def test_source(self):
        for args in ([self.work], [ramvol.ROOT, "--mode", "mbr"], [ramvol.ROOT, "--autorun", "custom"]):
            result = subprocess.run([sys.executable, ramvol.__file__, *args, "--out", self.work / "unused.img",
                                     "--effector-config", self.endpoint], capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(b"--effector-config requires", result.stderr)


if __name__ == "__main__":
    unittest.main()
