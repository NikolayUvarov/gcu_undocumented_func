"""MOB-0066 synthetic panel transfer, enrolled SD and USB constraints."""
import hashlib
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import touch_files as panel

HERE = Path(__file__).resolve().parent
BOARD = HERE / "files/board/jlq/jr510"
ROOT = HERE.parents[1]


class Touch(unittest.TestCase):
    def test_card(self):
        with tempfile.TemporaryDirectory() as temp:
            check = Path(temp) / "touch"
            subprocess.run(["cc", "-Wall", "-Werror", "-Wno-unused-function", HERE / "sd_touch_check.c",
                            "-o", check], check=True)
            subprocess.run([check], capture_output=True, check=True)

    def test_pins(self):
        script = (ROOT / "scripts/firmware/nt36525b.py").read_text()
        header = (BOARD / "sd_touch.h").read_text()
        self.assertEqual(bytes.fromhex("".join(x[1] for x in panel.FILES)),
                         bytes(int(h, 16) for h in re.findall(r"0x([a-f0-9]{2})", header)))
        for name, digest in panel.FILES:
            self.assertIn(name, script)
            self.assertIn(digest, script)
            self.assertIn(name, header)
        self.assertEqual(2 * panel.SIZE, 0x3a000)
        self.assertIn("TOUCH_BYTES 118784U", header)

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        self.pins = []
        for n, (name, _) in enumerate(panel.FILES):
            blob = bytes([n + 13]) * panel.SIZE
            (self.tmp / name).write_bytes(blob)
            self.pins.append((name, hashlib.sha256(blob).hexdigest()))

    def test_wrong_input(self):
        with self.assertRaises(ValueError):
            panel.packet(self.tmp)
        with patch.object(panel, "FILES", self.pins):
            self.assertEqual(len(panel.packet(self.tmp)), 2 * panel.SIZE)
            file = self.tmp / self.pins[1][0]
            file.write_bytes(b"short")
            with self.assertRaises(ValueError):
                panel.packet(self.tmp)
            file.unlink()
            file.symlink_to(self.tmp / self.pins[0][0])
            with self.assertRaises(OSError):
                panel.packet(self.tmp)

    def mock_run(self, radio=False, **settings):
        folder = self.tmp / str(len(list(self.tmp.iterdir())))
        folder.mkdir()
        shutil.copy(HERE / "run-on-phone.sh", folder)
        source = (HERE / "touch_files.py").read_text()
        for (_, old), (_, new) in zip(panel.FILES, self.pins):
            source = source.replace(old, new)
        if radio:
            for i, (name, size, old) in enumerate(panel.RADIO):
                blob = bytes([i + 8]) * size
                (self.tmp / name).write_bytes(blob)
                source = source.replace(old, hashlib.sha256(blob).hexdigest())
        (folder / "touch_files.py").write_text(source)
        (folder / "powershell.exe").symlink_to("/bin/false")
        sudo = folder / "sudo"
        sudo.write_text(r'''#!/usr/bin/env bash
set -eu
[[ $1 == -n && $2 == mockfb ]]
shift 2
if [[ -e "$HOME/restarted" ]]; then device=jr510; else device=frost; fi
if [[ $1 == devices ]]; then
    if [[ $device == frost ]]; then label=fastboot; else label=${LABEL_USB:-Android Fastboot}; fi
    printf 'test012345\t %s\r\n' "$label"
    [[ -z ${TWO:-} ]] || printf 'another\tfastboot\n'
    exit 0
fi
[[ $1 == -s && $2 == test012345 ]]
shift 2
case "$1" in
    getvar)
        case "$2" in
            serialno) if [[ $device == frost ]]; then exit 1; fi; answer=${USB:-test012345} ;;
            product) answer=$device ;;
            max-download-size) answer=${LIMIT:-0x0003a000} ;;
            current-slot) answer=a ;;
            unlocked) answer=yes ;;
            *) exit 2 ;;
        esac
        printf '%s: %s\r\n' "$2" "$answer" >&2 ;;
    reboot) [[ $device == frost ]]; touch "$HOME/restarted" ;;
    stage) [[ $device == jr510 && $(wc -c < "$2") == "${PACKET:-237568}" ]]; touch "$HOME/staged" ;;
    oem) [[ $2 == "${ACTION:-board:touch-files}" && -f "$HOME/staged" ]]; touch "$HOME/installed" ;;
    continue) [[ -f "$HOME/installed" ]]; touch "$HOME/done" ;;
    *) exit 3 ;;
esac
''')
        sudo.chmod(0o700)
        env = dict(HOME=str(folder), PATH=f"{folder}:/usr/bin:/bin", FASTBOOT="mockfb", **settings)
        if radio:
            env.update(PACKET="50520064", ACTION="board:radio-files")
        option = "--card-radio-files" if radio else "--card-touch"
        result = subprocess.run(["bash", folder / "run-on-phone.sh", ".", option, self.tmp],
                                env=env, capture_output=True, timeout=10)
        self.assertNotIn(b"test012345", result.stdout + result.stderr)
        return folder, result

    def test_wrapper(self):
        for label in ("fastboot", "Android Fastboot"):
            folder, result = self.mock_run(LABEL_USB=label)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertTrue((folder / "done").exists())
        for settings in ({"USB": "different"}, {"LIMIT": "0x20000000"}):
            folder, result = self.mock_run(**settings)
            self.assertNotEqual(result.returncode, 0)
            self.assertFalse((folder / "staged").exists())

    def test_release(self):
        header = (BOARD / "sd_release.h").read_text()
        self.assertEqual(bytes.fromhex("".join(x[2] for x in panel.RADIO)),
                         bytes(int(h, 16) for h in re.findall(r"0x([a-f0-9]{2}),", header)))
        for name, size, digest in panel.RADIO:
            self.assertIn(name, header)
            self.assertIn(str(size), header)
            producer = HERE / "run-on-phone.sh" if name == "modem.pil" else ROOT / "scripts/firmware/jr510.py"
            self.assertIn(digest, producer.read_text())
        folder, result = self.mock_run(radio=True, LIMIT="0x0302e000")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue((folder / "done").exists())
        folder, result = self.mock_run(radio=True, LIMIT="0x0003a000")
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse((folder / "staged").exists())
        with self.assertRaises(ValueError):
            panel.packet(self.tmp, True)

    def test_release_fat(self):
        model = self.tmp / "model"
        subprocess.run(["cc", "-O1", "-Wall", "-Werror", "-fsanitize=address,undefined",
                        "-fno-sanitize-recover=all", "-Wno-unused-function", HERE / "sd_release_check.c",
                        "-o", model], check=True)
        subprocess.run([model], capture_output=True, check=True)

    def test_disallow_multiple_devices(self):
        check = subprocess.CompletedProcess([], 0, "test012345\tfastboot\nsecond\tfastboot\n", "")
        with patch.object(subprocess, "run", return_value=check) as call:
            with self.assertRaises(ValueError):
                panel.send(self.tmp, "mockfb", "test012345")
            call.assert_called_once()


if __name__ == "__main__":
    unittest.main()
