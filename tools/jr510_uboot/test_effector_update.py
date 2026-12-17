"""100005-MOB-0081 offline checks, no handset or server."""
from pathlib import Path
from tempfile import TemporaryDirectory
import hashlib
import unittest
from unittest.mock import Mock

import effector_update as ota

OLD = b"""[INIT] JR510 NODES: SD HOST 10
[INIT] REMOTE UPDATE ON WITH THE TEST KEYS
[UPDATER] SLOT B, VERSION 30; THE NEWER RECORD: SLOT B CONFIRMED, FLOOR 1"""
NEW = b"""[INIT] JR510 NODES: SD HOST 10
[INIT] REMOTE UPDATE ON
[INIT] LAUNCH: MANIFEST 1111111111111111 KEY x VERIFIED, 63 IMAGES CHECKED; SLOT A ON TRIAL
[UPDATER] SLOT A ON TRIAL, VERSION 31; THE NEWER RECORD: SLOT A NOT CONFIRMED, FLOOR 1
[INIT] TRIAL BOOT CONFIRMED: THE EFFECTOR SERVER ACCEPTED THE AGENT'S HEARTBEAT
[UPDATER] RECORD MIND/BOOT0 SEQUENCE 71: SLOT A, FALLBACK B, 0 TRIES, CONFIRMED, FLOOR 1
[UPDATER] SLOT A CONFIRMED ON THE DISK: INIT CONFIRMED THE TRIAL BOOT"""


class Update(unittest.TestCase):
    def test_two_confirmed_boot_forms(self):
        self.assertEqual(ota.current(OLD, 31), "B")
        self.assertEqual(ota.current(NEW, 32), "A")
        for log in (OLD.replace(b"ON", b"OFF"), OLD.replace(b"B CONFIRMED", b"A CONFIRMED"),
                    NEW.split(b"[UPDATER] SLOT A CONFIRMED")[0], OLD.replace(b"JR510", b"other")):
            with self.assertRaises(ValueError):
                ota.current(log, 32)
        with self.assertRaises(ValueError):
            ota.current(OLD, 30)

    def test_ring_evidence(self):
        ota.check_boot(NEW, "A", 31, "1"*16, "B")
        for word in (b"1111", b"VERSION 31", b"FALLBACK B", b"0 TRIES", b"SERVER ACCEPTED", b"SEQUENCE"):
            with self.assertRaises(ValueError):
                ota.check_boot(NEW.replace(word, b"?"), "A", 31, "1"*16, "B")

    def test_wrong_upload_never_requests_update(self):
        client = Mock(agent="poco")
        client.ring.return_value = OLD
        client.call.return_value = dict(sha256="bad", size=4)
        with self.assertRaises(ValueError):
            ota.submit(client, b"test", 31, "B", "a"*64)
        self.assertEqual(client.call.call_count, 1)
        self.assertTrue(client.call.call_args.args[0].startswith("files?"))

    def test_bind_and_resume(self):
        client = Mock(agent="poco")
        client.ring.return_value = NEW
        op = dict(id="o", agent_id="poco", kind="update_agent", parameters=dict(size=4, version=31, sha256="a"*64))
        client.wait.return_value = dict(op, result=dict(exit_code=0, stdout="updated 31, slot A confirmed"))
        ota.confirm(client, op, 31, "B", "a"*64, "1"*16, 4)
        client.call.assert_not_called()
        for change in (dict(kind="exec"), dict(agent_id="other"), dict(parameters=dict(op["parameters"], version=32))):
            with self.assertRaises(ValueError):
                ota.confirm(client, dict(op, **change), 31, "B", "a"*64, "1"*16, 4)
        client.wait.return_value["result"]["stdout"] = "fell back"
        with self.assertRaises(ValueError):
            ota.confirm(client, op, 31, "B", "a"*64, "1"*16, 4)

    def test_no_redirect(self):
        with self.assertRaises(ValueError):
            ota.NoRedirect().redirect_request(None, None, 302, "", {}, "https://example.com/")

    def test_signed_arm64_release(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            vol = root / "arm"
            (vol / "EFI/BOOT").mkdir(parents=True)
            (vol / "EFI/BOOT/BOOTAA64.EFI").write_bytes(b"MZ")
            for name in ("kernel", "init", "updater", "usb_serial", "netstack", "effector", "effector_gw"):
                (vol / (name+".elf")).write_bytes(b"usb-net " + name.encode())
            r = ota.release
            text = r.sm.sign_volume(vol, r.sm.TEST_SEED, ("c"*40, "test", "d"*64), version=7)
            stage = r.stage(7, root/"stage", {"aarch64": vol})
            r.publish(stage, root/"server")
            r.bundle(root/"server", root/"bundle")
            raw = (root/"bundle").read_bytes()
            self.assertEqual(ota.verify(raw, 7), hashlib.sha256(text).hexdigest()[:16])
            for content, version in ((raw, 8), (raw+b"extra", 7), (raw.replace(b"usb-net init", b"xsb-net init"), 7)):
                with self.assertRaises((ValueError, ota.zipfile.BadZipFile)):
                    ota.verify(content, version)


if __name__ == "__main__":
    unittest.main()
