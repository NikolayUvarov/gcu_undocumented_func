"""Exercise the offline POCO 62 release check without a board or firmware."""
import hashlib
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import verify_touch_slot as trial
import sign_manifest as sm


class TouchRelease(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.volume = Path(tmp.name)
        self.commit = "ba" * 20
        env = patch.dict(os.environ, {"MIND_KEYS": "", "MIND_ROOT_KEYS": ""})
        env.start()
        self.addCleanup(env.stop)
        self.files = ["init.elf", *sorted(trial.OMITTED), "sunxi_ths.elf", "nvt_ts.elf", "jr510_accel.elf", "unred.elf", "msgd.elf", "a733_npu.elf", "aic8800.elf", "wcn_wifi.elf"] + [f"fixture_{i}.elf" for i in range(58)]
        expected = hashlib.sha256("\n".join(self.files).encode()).hexdigest()
        pin = patch.object(trial, "ORDER", expected)
        pin.start()
        self.addCleanup(pin.stop)
        order = "".join(self.files).encode()
        self.loader = self.volume / trial.LOADER
        self.loader.parent.mkdir(parents=True)
        self.loader.write_bytes(b"MZ".ljust(60, b"\0") + (64).to_bytes(4, "little") + b"PE\0\0d\xaa" + order)
        arm = b"\x7fELF\x02\x01".ljust(18, b"\0") + b"\xb7\0"
        for name in (set(self.files) - trial.OMITTED) | {"kernel.elf"}:
            extra = self.commit[:12].encode() + b" data/firmware/novatek station24" if name == "init.elf" else b""
            if name == "wcn_wifi.elf":
                extra = b"W8: WLANFM 1.1 READY"
            (self.volume / name).write_bytes(arm + extra)
        self.sign()
        abi = f"pub const BOOT_IMAGES: usize = 73;\npub const BOOT_HANDOFF_VERSION: u32 = 62;\npub const ABI_VERSION: u32 = 57;\npub const BOOT_FILES: [&str; 73] = {self.files};"
        self.abi = abi.replace("'", '"')

    def sign(self):
        sm.sign_volume(self.volume, seed=sm.TEST_SEED, inputs=(self.commit, "test", "1" * 64))

    def check(self, **kwargs):
        with patch.object(trial.subprocess, "check_output", return_value=self.abi):
            return trial.check(self.volume, self.commit, **kwargs)

    def test_only_abi_57_for_this_loader_table(self):
        current = self.abi
        for value in (47, 48, 49, 56, 58):
            self.abi = current.replace("ABI_VERSION: u32 = 57;", f"ABI_VERSION: u32 = {value};")
            with self.assertRaisesRegex(ValueError, "expected ABI_VERSION 57"):
                self.check()

    def test_earlier_panel_table_and_missing_thermal_service(self):
        current = self.abi
        for key, value, old in (("BOOT_HANDOFF_VERSION: u32", 62, 59), ("BOOT_HANDOFF_VERSION: u32", 62, 61), ("BOOT_IMAGES: usize", 73, 71)):
            self.abi = current.replace(f"{key} = {value};", f"{key} = {old};")
            with self.assertRaisesRegex(ValueError, "expected BOOT_"):
                self.check()
        self.abi = current
        (self.volume / "sunxi_ths.elf").unlink()
        self.sign()
        with self.assertRaisesRegex(ValueError, "missing signed files.*sunxi_ths"):
            self.check()

    def test_station_needs_matching_radio_and_no_bench(self):
        init = self.volume / "init.elf"
        radio = self.volume / "wcn_wifi.elf"
        base = init.read_bytes()
        for marker in (b"passive24", b"passive24-repeat", b"passive24-uz-power8", b"WCN SD POWER PROBE"):
            init.write_bytes(base + b" " + marker)
            self.sign()
            with self.assertRaisesRegex(ValueError, "MIND_POCO_WCN_STATION"):
                self.check()
        init.write_bytes(base)
        image = radio.read_bytes()
        for other in (image.replace(b"WLANFM", b"XXXXXX"), image + b" W8: OFDM6"):
            radio.write_bytes(other)
            self.sign()
            with self.assertRaisesRegex(ValueError, "station driver"):
                self.check()

    def test_comparison_is_not_a_passive_or_station_image(self):
        init = self.volume / "init.elf"
        radio = self.volume / "wcn_wifi.elf"
        init.write_bytes(init.read_bytes().replace(b"station24", b"compare8-b54 WCN UZ COMPARISON B54 usb-net"))
        self.sign()
        with self.assertRaisesRegex(ValueError, "comparison driver"):
            self.check(compare=True)
        radio.write_bytes(radio.read_bytes() + b" W8: UZ B54 CAP")
        self.sign()
        self.assertEqual(self.check(compare=True), 67)
        for flags in ({}, {"panel_only": True}, {"sd_power": True}):
            with self.assertRaisesRegex(ValueError, "comparison init"):
                self.check(**flags)
        with self.assertRaisesRegex(ValueError, "choose one"):
            self.check(compare=True, sd_power=True)
        init.write_bytes(init.read_bytes() + b" station24")
        self.sign()
        with self.assertRaisesRegex(ValueError, "isolated USB comparison"):
            self.check(compare=True)

    def test_slot_and_usb(self):
        self.assertEqual(self.check(), 67)
        with self.assertRaisesRegex(ValueError, "MIND_POCO_USB_NET"):
            self.check(require_usb=True)
        with (self.volume / "init.elf").open("ab") as f:
            f.write(b" usb-net")
        self.sign()
        self.assertEqual(self.check(require_usb=True), 67)

    def test_application_is_not_a_boot_service(self):
        (self.volume / "wm.elf").write_bytes((self.volume / "nvt_ts.elf").read_bytes())
        self.sign()
        self.assertEqual(self.check(), 67)

    def test_another_signed_loader_with_the_same_number(self):
        self.loader.write_bytes(self.loader.read_bytes().replace(b"nvt_ts.elf", b"sunxi_ths.elf"))
        self.sign()
        with self.assertRaisesRegex(ValueError, "image table"):
            self.check()
        self.abi = self.abi.replace("nvt_ts.elf", "sunxi_ths.elf")
        with self.assertRaisesRegex(ValueError, "ordered"):
            self.check()

    def test_missing_radio_and_passive_init(self):
        init = self.volume / "init.elf"
        init.write_bytes(init.read_bytes().replace(b"station24", b"passive24"))
        self.sign()
        with self.assertRaisesRegex(ValueError, "MIND_POCO_WCN_STATION"):
            self.check()
        (self.volume / "wcn_wifi.elf").unlink()
        self.sign()
        with self.assertRaisesRegex(ValueError, "missing signed files.*wcn_wifi"):
            self.check()

    def test_separate_usb_power_query(self):
        init = self.volume / "init.elf"
        data = init.read_bytes()
        for variant in [data + b" usb-net", data + b" usb-net passive24-uz-power8",
                        data.replace(b"station24", b"passive24-uz-power8 usb-net"),
                        data.replace(b"station24", b"passive24-uz-power8 WCN SD POWER PROBE")]:
            init.write_bytes(variant)
            self.sign()
            with self.assertRaisesRegex(ValueError, "standalone sd-power8"):
                self.check(sd_power=True)
        init.write_bytes(data.replace(b"station24", b"passive24-uz-power8 usb-net WCN SD POWER PROBE"))
        self.sign()
        self.assertEqual(self.check(sd_power=True), 67)
        with self.assertRaisesRegex(ValueError, "MIND_POCO_WCN_STATION"):
            self.check()

    def test_panel_control_only_with_usb_and_live_only_wcn(self):
        init = self.volume / "init.elf"
        data = init.read_bytes()
        for mode in (b"usb-net", b"passive24", b"station24 usb-net", b"station24 passive24 usb-net",
                     b"passive24-repeat usb-net", b"passive24-uz-power8 WCN SD POWER PROBE usb-net",
                     b"passive24 WCN SD POWER PROBE usb-net"):
            with self.subTest(mode=mode):
                init.write_bytes(data.replace(b"station24", mode))
                self.sign()
                with self.assertRaisesRegex(ValueError, "enrolled panel control"):
                    self.check(panel_only=True)
        init.write_bytes(data.replace(b"station24", b"passive24 usb-net"))
        self.sign()
        self.assertEqual(self.check(panel_only=True), 67)
        with self.assertRaisesRegex(ValueError, "one enrolled diagnostic"):
            self.check(sd_power=True, panel_only=True)
        with self.assertRaisesRegex(ValueError, "MIND_POCO_WCN_STATION"):
            self.check()
        with self.assertRaisesRegex(ValueError, "standalone sd-power8"):
            self.check(sd_power=True)

    def test_missing_or_changed(self):
        (self.volume / "nvt_ts.elf").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "not as signed"):
            self.check()
        (self.volume / "nvt_ts.elf").unlink()
        self.sign()
        with self.assertRaisesRegex(ValueError, "missing signed files"):
            self.check()

    def test_different_revision_or_bad_signature(self):
        self.commit = "cd" * 20
        with self.assertRaisesRegex(ValueError, "wrong signed source"):
            self.check()
        (self.volume / "MANIFEST.SIG").write_bytes(bytes(64))
        with self.assertRaisesRegex(ValueError, "bad boot signature"):
            self.check()


if __name__ == "__main__":
    unittest.main()
