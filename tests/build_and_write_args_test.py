"""scripts/build_and_write.sh's argument checks: only the refusals of --mode= (751-LNK-0030), --machine, --old-disk and
--new-device-key, and --list-machines (801-LNK-0046), which end the script before anything is built or written. wslpath, which the script
calls before its arguments, is a stand-in. --board (100004-MOB-0011): its refusals, and its steps in a stand-in repository whose build,
packer, card maker and PowerShell only record what they were asked: no build, no disk, no Windows. --effector-from
(100004-LNK-0055): its refusals, and what it puts on a stand-in card from a kept machine of dummy files in a temporary HOME.
A board's card written again with --keep-* (100004-LNK-0057): its own agent, device key, policy and settings kept, a new card's
new agent, and the refusals that keep one machine's identity off another's disk. --effector-allow: the owner's policy rules on
the card, checked by the script as the gateway's parser and put as the shell's `effector policy allow` puts them, both
compared with that Rust code built from this tree."""
import base64
import hashlib
import os
import re
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


class ModeWords(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        stub = Path(self.dir.name) / "wslpath"
        stub.write_text("#!/bin/sh\nshift\necho \"$1\"\n")
        stub.chmod(0o755)
        # The pull before the options (801-LNK-0046) is not wanted here: this clone is never fetched by a test.
        self.env = {**os.environ, "PATH": f"{self.dir.name}:{os.environ['PATH']}", "TMPDIR": self.dir.name, "BUILD_AND_WRITE_UPDATED": "1"}

    def refused(self, *args):
        done = subprocess.run(["bash", str(ROOT / "scripts/build_and_write.sh"), *args, "99"], capture_output=True, text=True,
                              env=self.env, timeout=60)
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        return done.stderr

    def test_an_unknown_word(self):
        err = self.refused("--mode=development,turbo")
        self.assertIn("comma-separated: turbo", err)
        self.assertIn("remote-update, link-remote-update", err)

    def test_remote_update_needs_development_or_maintenance(self):
        self.assertIn("--mode=remote-update needs development or maintenance", self.refused("--mode=remote-update"))

    def test_link_remote_update_needs_link_console(self):
        self.assertIn("--mode=link-remote-update needs link-console", self.refused("--link-dev", "--mode=development,remote-update,link-remote-update"))

    def test_link_console_still_needs_link_dev(self):
        self.assertIn("--mode=link-console needs --link-dev", self.refused("--mode=development,link-console,link-remote-update"))

    def test_a_label_no_medium_may_have(self):
        for label in ("", " a", "a\tb", "x" * 81):
            self.assertIn("a medium's label is 1 to 80 bytes", self.refused(f"--media-label={label}"))

    def test_nothing_is_left_behind(self):
        self.refused("--mode=remote-update")
        self.assertEqual([p.name for p in Path(self.dir.name).iterdir()], ["wslpath"], "the script's copy removed")


class Machines(unittest.TestCase):
    """--machine, --old-disk and --list-machines (801-LNK-0046): refused or answered before anything is fetched, built
    or written. HOME is a temporary directory holding dummy files only, and REPO is given, so git is not asked."""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        root = Path(self.dir.name)
        stub = root / "wslpath"
        stub.write_text("#!/bin/sh\nshift\necho \"$1\"\n")
        stub.chmod(0o755)
        self.home = root / "home"
        self.env = {**os.environ, "PATH": f"{root}:{os.environ['PATH']}", "TMPDIR": str(root), "HOME": str(self.home), "BUILD_AND_WRITE_UPDATED": "1",
                    "REPO": str(ROOT)}
        self.env.pop("MACHINES_KEEP", None)

    def run_script(self, *args):
        return subprocess.run(["bash", str(ROOT / "scripts/build_and_write.sh"), *args], capture_output=True, text=True,
                              env=self.env, timeout=60)

    def refused(self, *args):
        done = self.run_script(*args, "99")
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        return done.stderr

    def kept(self, machine, hostname, saved, parts, key="-"):
        d = self.home / ".config/mind/machines" / machine
        for part in parts:
            (d / part).mkdir(parents=True)
        (d / "machine.txt").write_text(f"id {machine}\nhostname {hostname}\nprint -\nsaved {saved}\ncommit -\ndevice-key {key}\n")
        return d

    def test_an_id_with_a_path_in_it(self):
        self.assertIn("--machine <id>: 1 to 68 of", self.refused("--keep-settings", "--machine", "../mind_00aa"))

    def test_an_old_disk_number_of_digits(self):
        self.assertIn("--old-disk <n>: the old disk's number", self.refused("--keep-settings", "--old-disk", "E:"))

    def test_machine_and_old_disk_need_a_keep_option(self):
        self.assertIn("go with --keep-settings, --keep-wifi or --keep-effector", self.refused("--machine", "mind_00aa"))
        self.assertIn("go with --keep-settings, --keep-wifi or --keep-effector", self.refused("--old-disk", "4"))

    def test_a_new_device_key_needs_keep_wifi(self):
        self.assertIn("--new-device-key goes with --keep-wifi or --keep-settings", self.refused("--keep-effector", "--new-device-key"))

    def test_list_machines(self):
        mac = self.kept("mind_00000000000000aa", "mind-mbp2", "2026-11-14T10:00Z", ["settings", "effector", "keystore"], "MIND 5097010F")
        (mac / "keystore/device.key").write_text("dummy-secret-key")
        (mac / "effector/token").write_text("dummy-secret-token")
        self.kept("host-mind-ryzen", "mind-ryzen", "2026-11-13T09:30Z", ["settings"])
        done = self.run_script("--list-machines")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        rows = [line.split() for line in done.stdout.splitlines()]
        self.assertEqual(rows[0], ["ID", "HOSTNAME", "SAVED", "KEPT", "DEVICE", "KEY"])
        self.assertEqual(rows[1:], [["host-mind-ryzen", "mind-ryzen", "2026-11-13T09:30Z", "settings", "-"],
                                    ["mind_00000000000000aa", "mind-mbp2", "2026-11-14T10:00Z", "settings,effector,keystore", "MIND", "5097010F"]])
        self.assertNotIn("dummy-secret", done.stdout + done.stderr)
        self.assertEqual(sorted(p.name for p in Path(self.dir.name).iterdir()), ["home", "wslpath"], "the script's copy removed")

    def test_list_machines_with_none(self):
        done = self.run_script("--list-machines")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("No machine's settings are kept in", done.stdout)


class Board(unittest.TestCase):
    """--board <name> (100004-MOB-0011): refused with a name the catalog lacks and with the options of a PC's disk; its
    steps run in a stand-in repository (REPO): the aarch64 build, its image, the card, the writer given the card, link.conf."""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        root = Path(self.dir.name)
        self.bin = root / "bin"
        self.bin.mkdir()
        self.stub("wslpath", '#!/bin/sh\nshift\necho "$1"\n')
        self.env = {**os.environ, "PATH": f"{self.bin}:{os.environ['PATH']}", "TMPDIR": str(root), "HOME": str(root / "home"),
                    "BUILD_AND_WRITE_UPDATED": "1", "REPO": str(ROOT)}
        self.root = root

    def stub(self, name, text, where=None):
        path = (where or self.bin) / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        path.chmod(0o755)
        return path

    def run_script(self, *args):
        return subprocess.run(["bash", str(ROOT / "scripts/build_and_write.sh"), *args], capture_output=True, text=True,
                              env=self.env, timeout=120)

    def refused(self, *args):
        done = self.run_script(*args, "99")
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        return done.stderr

    def test_a_board_the_catalog_lacks(self):
        err = self.refused("--board", "pinephone")
        self.assertIn("--board <name>: one of orangepi-zero-plus2, orangepi-zero3", err)
        self.assertIn("--board <name>: a name of scripts/boards.toml", self.refused("--board", "../x"))

    def test_the_macbooks_wifi_tests(self):
        for option in (["--wifitest"], ["--wifi-ofdm=6"], ["--wifijoin"]):
            with self.subTest(option=option):
                self.assertIn("--board makes a board's card: --wifi", self.refused("--board", "orangepi-zero3", *option))

    def test_a_link_rate_other_than_the_firmwares(self):
        self.assertIn("a board's console UART keeps the firmware's 115200", self.refused("--board", "orangepi-zero3", "--link=460800"))

    def repository(self):
        """A stand-in repository: each step appends what it was asked to steps.log and writes what the next one reads."""
        repo = self.root / "repo"
        log = self.root / "steps.log"
        self.stub("02_build.sh", f'#!/bin/bash\necho "build ARCH=${{ARCH:-x86_64}} $*" >> {log}\nmkdir -p aarch64_root usb_root\n'
                  'echo "commit 0123" > aarch64_root/MANIFEST\necho "commit 4567" > usb_root/MANIFEST\n', repo)
        self.stub("scripts/make_usb_image.py", f'#!/usr/bin/env python3\nimport sys, pathlib\nopen("{log}", "a").write("pack " + " ".join(sys.argv[1:]) + "\\n")\n'
                  'out = pathlib.Path("dist/mind-core-usb-aarch64.img" if "aarch64" in sys.argv else "dist/mind-core-usb.img")\n'
                  'out.parent.mkdir(exist_ok=True); out.write_bytes(b"image")\n', repo)
        self.stub("scripts/board_image.py", f'#!/usr/bin/env python3\nimport sys, pathlib\nif sys.argv[1:] == ["--list"]:\n'
                  '    print("orangepi-zero-plus2\\tH5\\norangepi-zero3\\tH618"); sys.exit(0)\n'
                  f'open("{log}", "a").write("card " + " ".join(sys.argv[1:]) + "\\n")\n'
                  'out = pathlib.Path(sys.argv[sys.argv.index("--output") + 1]); out.parent.mkdir(parents=True, exist_ok=True); out.write_bytes(b"card")\n', repo)
        shutil.copy(ROOT / "scripts/boot_medium.py", repo / "scripts")
        self.stub("scripts/proprietary.sh", f'#!/bin/sh\necho "proprietary $*" >> {log}\n', repo)
        self.stub("scripts/disk_copy.sh", f'#!/bin/sh\necho "disk_copy $*" >> {log}\n', repo)
        (repo / "05_write_usb_windows.ps1").write_text("")
        # PowerShell: the code it is given, decoded, in powershell.log; link.conf's write answered as the real one answers,
        # and the volume holding the build named E. Before a keep, the old disk's state is E, or OLD_STATE; the writer
        # leaves the card holding NEW_CARD's files, as a written card holds the new image's.
        self.stub("powershell.exe", '#!/usr/bin/env python3\nimport base64, os, shutil, sys\ncode = base64.b64decode(sys.argv[sys.argv.index("-EncodedCommand") + 1]).decode("utf-16-le")\n'
                  f'open("{self.root / "powershell.log"}", "a").write(code + "\\n----\\n")\n'
                  'if "link.conf" in code:\n    conf = code.split("-Value \'")[1].split("\'")[0]\n    print(f"link: E:\\\\link.conf written ({conf}), read back")\n'
                  'if "Write-Output $v.DriveLetter; exit 0" in code:\n    print("E")\n'
                  'if "Get-Disk -Number" in code and "\'fresh\'" in code:\n    print(os.environ.get("OLD_STATE", "E"))\n'
                  'if "here $name $text" in code:\n    print(os.environ.get("DISK_MEDIUM", "here RGlzaw== -"))\n'
                  'if "Start-Process powershell -Verb RunAs" in code and os.environ.get("NEW_CARD"):\n'
                  '    shutil.rmtree(os.environ["CARD_VOLUME"]); shutil.copytree(os.environ["NEW_CARD"], os.environ["CARD_VOLUME"])\n')
        # The old disk's wait polls every 3 s: no time passes here.
        self.stub("sleep", "#!/bin/sh\nexit 0\n")
        # WSL's mount of E: is a link to the stand-in card's volume; nothing is mounted.
        self.stub("sudo", '#!/bin/sh\ncase "$1" in\n    mount) rmdir "$5" && ln -s "$CARD_VOLUME" "$5" ;;\n    umount) rm "$2" && mkdir "$2" ;;\n'
                  '    *) echo "unexpected sudo $*" >&2; exit 1 ;;\nesac\n')
        self.card = self.root / "card"
        self.card.mkdir()
        self.env["CARD_VOLUME"] = str(self.card)
        self.env["REPO"] = str(repo)
        return repo, log

    def test_the_steps_of_a_boards_card(self):
        repo, log = self.repository()
        done = self.run_script("--board", "orangepi-zero3", "--link-dev", "--mode=development", "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        steps = log.read_text().splitlines()
        self.assertEqual(steps, ["build ARCH=aarch64 ",
                                 "pack --arch aarch64 --no-build --force",
                                 f"card --board orangepi-zero3 --image {repo}/dist/mind-core-usb-aarch64.img --output {repo}/dist/boards/mind-orangepi-zero3.img --force"],
                         "no proprietary files, pictures or the Mac's script on a board's card")
        shell = (self.root / "powershell.log").read_text()
        self.assertIn(f"'-File','\"{repo}/05_write_usb_windows.ps1\"','-DiskNumber','7','-Image','\"{repo}/dist/boards/mind-orangepi-zero3.img\"'", shell)
        self.assertIn("link: E:\\link.conf written (baud=115200 run dev uart), read back", done.stdout)
        self.assertIn("mode.conf", shell)
        self.assertIn("The card of orangepi-zero3 from", done.stdout)

    def test_the_disks_own_marker(self):
        """800-LNK-0023: medium.conf read before the write goes back after it; a disk without one gets a new one."""
        self.repository()
        text = b"version 1\nid 00112233445566778899aabbccddeeff\nlabel red stick\n"
        self.env["DISK_MEDIUM"] = f"here {base64.b64encode(b'Ultra Fit').decode()} {base64.b64encode(text).decode()}"
        put = re.compile(r"\\data\\bootdisk'; \$f = \"\$d\\medium\.conf\"; \$b = \[Convert\]::FromBase64String\('([A-Za-z0-9+/=]+)'\)")
        written = []
        for words in ([], ["--media-label=blue stick"], ["--new-media-id"]):
            (self.root / "powershell.log").unlink(missing_ok=True)
            done = self.run_script("--board", "orangepi-zero3", *words, "7")
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            found = put.findall((self.root / "powershell.log").read_text())
            self.assertEqual(len(found), 1, done.stdout[-900:] + done.stderr)
            written.append(base64.b64decode(found[0]).decode())
        self.assertEqual(written[0], text.decode(), "the disk's own marker comes back as it was")
        self.assertIn("id 00112233445566778899aabbccddeeff\nlabel blue stick\n", written[1])
        self.assertNotIn("00112233445566778899aabbccddeeff", written[2])
        self.assertRegex(written[2], r"^version 1\nid [0-9a-f]{32}\n")

    def test_mmc_write_on_a_boards_card(self):
        """--mmc-write (100004-LNK-0054): the word in a board's link.conf, implying --link; refused for a PC's disk."""
        repo, log = self.repository()
        done = self.run_script("--board", "orangepi-zero3", "--link-dev", "--mmc-write", "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("link: E:\\link.conf written (baud=115200 run dev uart mmc-write), read back", done.stdout)
        (self.root / "powershell.log").unlink()
        done = self.run_script("--board", "orangepi-zero-plus2", "--mmc-write", "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("link: E:\\link.conf written (baud=115200 uart mmc-write), read back", done.stdout)
        self.assertIn("--mmc-write is a board's card's word (sunxi_mmc): it goes with --board", self.refused("--mmc-write"))

    def test_a_boards_card_from_a_given_image_with_slots_refused(self):
        repo, log = self.repository()
        given = self.root / "given" / "mind-core-usb-aarch64.img"
        given.parent.mkdir()
        given.write_bytes(b"image")
        (given.parent / "MANIFEST").write_text("commit 89ab\n")
        done = self.run_script("--board", "orangepi-zero-plus2", "--image", str(given), "3")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual(log.read_text().splitlines(),
                         [f"card --board orangepi-zero-plus2 --image {given} --output {repo}/dist/boards/mind-orangepi-zero-plus2.img --force"])
        self.assertIn("The card made from the given image", done.stdout)
        self.assertNotIn("link.conf", (self.root / "powershell.log").read_text(), "no link.conf without --link: the shell keeps the console")
        self.assertIn("--slots builds the image; it does not go with --image", self.refused("--board", "orangepi-zero3", "--slots", "--image", str(given)))

    def test_a_pcs_disk_is_as_before(self):
        repo, log = self.repository()
        done = self.run_script("--link", "5")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual(log.read_text().splitlines()[:3], ["build ARCH=x86_64 ", "pack --no-build --force", "proprietary fetch"])
        self.assertIn("link: E:\\link.conf written (baud=460800), read back", done.stdout)

    def commit(self, repo, text):
        """The stand-in repository as a git repository, one commit more: --no-build's stamp names HEAD (000-LNK-0051)."""
        def git(*args):
            return subprocess.run(["git", *args], cwd=repo, check=True, capture_output=True, text=True).stdout.strip()
        if not (repo / ".git").exists():
            git("init", "-q")
            git("config", "user.email", "test@example.invalid")
            git("config", "user.name", "test")
        (repo / "note.txt").write_text(text)
        git("add", "note.txt")
        git("commit", "-q", "-m", text)
        return git("rev-parse", "HEAD")

    def forget_steps(self, log):
        log.unlink(missing_ok=True)
        (self.root / "powershell.log").unlink(missing_ok=True)

    def test_no_build_writes_the_last_builds_image_and_does_every_step_after(self):
        repo, log = self.repository()
        head = self.commit(repo, "one")
        err = self.refused("--no-build", "--link")
        self.assertIn(f"--no-build: dist/ holds no image built as this write asks (commit {head} slots 0); dist/.built-x86_64: none", err)
        self.assertFalse(log.exists(), "nothing built")
        self.assertFalse((self.root / "powershell.log").exists(), "nothing written")
        done = self.run_script("--link", "5")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual((repo / "dist/.built-x86_64").read_text(), f"commit {head} slots 0\n")
        self.forget_steps(log)
        done = self.run_script("--no-build", "--link", "5")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual(log.read_text().splitlines()[:1], ["proprietary fetch"], "no build and no pack")
        self.assertNotIn("build ARCH", log.read_text())
        self.assertIn(f">>> --no-build: the image the last build left in dist/ (commit {head} slots 0), not built again", done.stdout)
        self.assertIn(f"'-Image','\"{repo}/dist/mind-core-usb.img\"'", (self.root / "powershell.log").read_text())
        self.assertIn("link: E:\\link.conf written (baud=460800), read back", done.stdout)

    def test_no_build_refused_when_dist_holds_another_build(self):
        repo, log = self.repository()
        self.commit(repo, "one")
        self.assertEqual(self.run_script("--link", "5").returncode, 0)
        self.forget_steps(log)
        self.assertIn("slots 1); dist/.built-x86_64: commit", self.refused("--no-build", "--slots"))
        head = self.commit(repo, "two")
        self.assertIn(f"(commit {head} slots 0)", self.refused("--no-build", "--link"))
        self.assertIn("dist/.built-aarch64: none", self.refused("--no-build", "--board", "orangepi-zero3"))
        self.assertFalse(log.exists(), "nothing built")
        self.assertFalse((self.root / "powershell.log").exists(), "nothing written")
        self.assertIn("--no-build writes the last build's image; --image names another",
                      self.refused("--no-build", "--image", str(repo / "dist/mind-core-usb.img")))

    def test_no_build_makes_a_boards_card_again_from_the_last_aarch64_build(self):
        repo, log = self.repository()
        head = self.commit(repo, "one")
        self.assertEqual(self.run_script("--board", "orangepi-zero3", "--link", "7").returncode, 0)
        self.assertEqual((repo / "dist/.built-aarch64").read_text(), f"commit {head} slots 0\n")
        self.forget_steps(log)
        done = self.run_script("--no-build", "--board", "orangepi-zero-plus2", "--link", "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual(log.read_text().splitlines(),
                         [f"card --board orangepi-zero-plus2 --image {repo}/dist/mind-core-usb-aarch64.img --output {repo}/dist/boards/mind-orangepi-zero-plus2.img --force"],
                         "the card made again, nothing built and no proprietary files")
        self.assertIn("link: E:\\link.conf written (baud=115200 uart), read back", done.stdout)

    MAC = "mind_00000000000000aa"
    CONF = "effector-config 1\r\nserver https://192.0.2.7\r\npin leaf:" + "ab" * 32 + "\r\nhostname mind-mbp2\r\ntoken none\r\n"
    LINE = "effector 192.0.2.7 tcp 443 31536000 10000000000"
    # The time servers every --effector-from card gets for timed (100004-LNK-0056): the plain ones give the first time.
    TIME = "".join(f"timed {h} {p} 4294967295\n" for h, p in [("ptbtime1.ptb.de", "tcp 4460"), ("ptbtime1.ptb.de", "udp 123"),
               ("ntppool1.time.nl", "tcp 4460"), ("ntppool1.time.nl", "udp 123"), ("ptbtime2.ptb.de", "udp 123"), ("time.cloudflare.com", "udp 123")])

    def kept_machine(self, conf=CONF, policy="collect log:\nupdate apply\n", changed=f"netcheck 192.0.2.1 icmp\n{LINE}\n", shipped=""):
        """A machine kept by an earlier write (801-LNK-0046), every file a dummy: its agent's identity beside the files
        --effector-from takes. None leaves a file out."""
        d = self.root / "home/.config/mind/machines" / self.MAC
        files = {"machine.txt": f"id {self.MAC}\nhostname mind-mbp2\nprint -\nsaved 2026-11-29T19:35Z\ncommit -\ndevice-key MIND 5097010F\n",
                 "effector/data/effector.conf": conf, "effector/data/policy": policy, "effector/data/agent_id": f"{self.MAC}\n",
                 "effector/data/token": "dummy-secret-token\n", "effector/system/agent_id": f"{self.MAC}\n",
                 "effector/system/journal": "dummy-secret-journal", "keystore/device.key": "dummy-secret-key",
                 "keystore/wifi.kept": "dummy-secret-wifi", "settings/data/clock.conf": "dummy-secret-zone",
                 "netpolicy/changed.txt": changed, "netpolicy/shipped.txt": shipped}
        for name, text in files.items():
            if text is not None:
                (d / name).parent.mkdir(parents=True, exist_ok=True)
                (d / name).write_bytes(text.encode())
        return d

    @staticmethod
    def tree(d):
        return {str(p.relative_to(d)): p.read_bytes() for p in sorted(Path(d).rglob("*")) if p.is_file()}

    def test_a_boards_card_joins_effector(self):
        """--effector-from (100004-LNK-0055): the kept machine's server and owner's policy, its agent's policy line beside the
        image's, the maintenance mode; the card's own host name; nothing of the machine's identity."""
        repo, log = self.repository()
        kept = self.kept_machine()
        before = self.tree(kept)
        (self.card / "netpolicy.txt").write_text("# the image's own\r\nnetcheck 10.0.2.2 icmp\r\n")
        done = self.run_script("--board", "orangepi-zero3", "--slots", "--link-dev", "--mmc-write", "--effector-from", self.MAC, "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual(sorted(self.tree(self.card)), ["data/effector/effector.conf", "data/effector/policy", "netpolicy.txt"])
        self.assertEqual((self.card / "data/effector/effector.conf").read_text(),
                         "effector-config 1\nserver https://192.0.2.7\npin leaf:" + "ab" * 32 + "\ntoken none\nhostname mind-orangepi-zero3\n")
        self.assertEqual((self.card / "data/effector/policy").read_text(), "collect log:\nupdate apply\n")
        self.assertEqual((self.card / "netpolicy.txt").read_text(), f"# the image's own\nnetcheck 10.0.2.2 icmp\n{self.LINE}\n{self.TIME}",
                         "the image's lines, the agent's and the time servers', not the machine's others")
        shell = (self.root / "powershell.log").read_text()
        self.assertIn("\\data\\mode.conf", shell)
        self.assertIn("-Value 'maintenance'", shell)
        self.assertIn("link: E:\\link.conf written (baud=115200 run dev uart mmc-write), read back", done.stdout)
        self.assertIn(f"effector-from: machine {self.MAC}'s effector.conf and policy put on E:\\data\\effector, host name mind-orangepi-zero3, read back", done.stdout)
        self.assertIn(f"effector-from: E:\\netpolicy.txt, 9 line(s), holds the agent's: {self.LINE}, and 6 time servers' for timed, read back", done.stdout)
        self.assertIn("the agent makes its own ID at its first start", done.stdout)
        self.assertNotIn("dummy-secret", done.stdout + done.stderr)
        self.assertEqual(self.tree(kept), before, "the kept machine's files left as they were")
        self.assertIn("card --board orangepi-zero3", log.read_text())

    def test_the_policy_as_shipped_and_a_mode_given(self):
        repo, log = self.repository()
        self.kept_machine(policy=None, changed=None, shipped=f"{self.LINE}\n# a comment\n")
        done = self.run_script("--board", "orangepi-zero-plus2", "--effector-from", self.MAC, "--mode=development,remote-update", "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual(sorted(self.tree(self.card)), ["data/effector/effector.conf", "netpolicy.txt"])
        self.assertEqual((self.card / "netpolicy.txt").read_text(), f"{self.LINE}\n{self.TIME}", "no policy in the image: the agent's line and the time servers'")
        self.assertTrue((self.card / "data/effector/effector.conf").read_text().endswith("\nhostname mind-orangepi-zero-plus2\n"))
        self.assertIn("keeps no owner's policy", done.stderr)
        shell = (self.root / "powershell.log").read_text()
        self.assertIn("-Value 'development remote-update'", shell)
        self.assertNotIn("'maintenance'", shell)

    def test_effector_from_refused(self):
        repo, log = self.repository()
        kept = self.kept_machine()
        cases = [(["--effector-from", self.MAC], "it goes with --board"),
                 (["--board", "orangepi-zero3", "--effector-from", "../x"], "--effector-from <id>: 1 to 68 of"),
                 (["--board", "orangepi-zero3", "--effector-from", "mind_00000000000000bb"], "nothing is kept for machine mind_00000000000000bb"),
                 (["--board", "orangepi-zero3", "--effector-from", self.MAC, "--link-dev", "--mode=link-console"], "--effector-from needs development or maintenance")]
        for option in (["--keep-effector", "--machine", self.MAC], ["--keep-wifi", "--new-device-key"],
                       ["--keep-wifi", "--old-disk", "4"], ["--keep-settings", "--machine", "mind_00000000000000e3"]):
            cases.append((["--board", "orangepi-zero3", "--effector-from", self.MAC, *option], "name or change a kept machine's identity"))
        for args, said in cases:
            with self.subTest(args=args):
                self.assertIn(said, self.refused(*args))
        # What the kept machine lacks: its configuration, a server that asks no token, a line for the agent.
        for change, said in ((dict(conf=None), "has no Effector agent's configuration kept"),
                             (dict(conf="effector-config 1\nserver https://192.0.2.7\n"), "has no `token none`"),
                             (dict(conf="effector-config 1\n# token none\ntoken none extra\n"), "has no `token none`"),
                             (dict(changed="netcheck 192.0.2.1 icmp\n", shipped=f"{self.LINE}\n"), "has no `effector` line")):
            with self.subTest(change=change):
                shutil.rmtree(kept)
                self.kept_machine(**{**dict(conf=self.CONF, changed=f"{self.LINE}\n", shipped=""), **change})
                err = self.refused("--board", "orangepi-zero3", "--effector-from", self.MAC)
                self.assertIn(said, err)
                self.assertIn("Nothing is written.", err)
                self.assertNotIn("dummy-secret", err)
        self.assertFalse(log.exists(), "nothing built")
        self.assertFalse((self.root / "powershell.log").exists(), "nothing written")
        self.assertEqual(self.tree(self.card), {}, "nothing on the card")

    # A board's card written again (100004-LNK-0057). Its agent's ID, as the agent made it at its first start.
    BOARD_ID = "mind_00000000000000e3"
    # RFC 8032's test vector 2 (section 7.1), stored as keystore stores a seed (MINDKEY1, the seed, their SHA-256): its
    # public label is MIND 3D4017C3.
    SEED = bytes.fromhex("4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb")
    KEY = b"MINDKEY1" + SEED + hashlib.sha256(b"MINDKEY1" + SEED).digest()
    BOARD_CONF = "effector-config 1\nserver https://192.0.2.7\npin leaf:" + "ab" * 32 + "\ntoken none\nhostname mind-orangepi-zero3\n# the board's own\n"

    def boards_card(self, **more):
        """The Zero 3's card as the board left it, every file a dummy: the agent it made at its first start, its device key,
        the lines --effector-from put in the root policy, its mode, its clock and an old release in the link's scratch."""
        files = {"EFI/BOOT/BOOTAA64.EFI": b"loader", "MANIFEST": b"MIND-MANIFEST 1\ncommit 0123\n",
                 "netpolicy.txt": f"{self.LINE}\n{self.TIME}".encode(),
                 "system/effector/agent_id": f"{self.BOARD_ID}\n".encode(), "system/effector/machine": b"Allwinner H618, 1 GiB\n",
                 "system/effector/journal": b"dummy-secret-board-journal", "data/effector/effector.conf": self.BOARD_CONF.encode(),
                 "data/effector/policy": b"collect log:\n", "system/keystore/device.key": self.KEY,
                 "data/mode.conf": b"maintenance remote-update\r\n", "data/clock.conf": b"dummy-secret-board-zone",
                 "data/link/rel/old.release": b"an old release", **more}
        for name, data in files.items():
            (self.card / name).parent.mkdir(parents=True, exist_ok=True)
            (self.card / name).write_bytes(data)

    def new_card(self):
        """What the writer leaves on the card: the new image's volume, which ships no policy."""
        new = self.root / "new-card"
        for name, data in {"EFI/BOOT/BOOTAA64.EFI": b"new loader", "MANIFEST": b"MIND-MANIFEST 1\ncommit 4567\n"}.items():
            (new / name).parent.mkdir(parents=True, exist_ok=True)
            (new / name).write_bytes(data)
        self.env["NEW_CARD"] = str(new)

    def nothing_written(self):
        shell = self.root / "powershell.log"
        self.assertNotIn("Start-Process", shell.read_text() if shell.exists() else "", "the writer never opened")

    KEEP_ARGS = ("--board", "orangepi-zero3", "--slots", "--link-dev", "--mmc-write", "--keep-settings", "--effector-from")

    def test_a_boards_card_written_again_keeps_its_agent(self):
        """The command of every write of the Zero 3's card: its own agent, device key, policy and settings come back,
        --effector-from is not used, and nothing of the machine whose server it took goes on it."""
        repo, log = self.repository()
        kept_pc = self.kept_machine()
        pc_before = self.tree(kept_pc)
        self.boards_card()
        old = self.tree(self.card)
        self.new_card()
        done = self.run_script(*self.KEEP_ARGS, self.MAC, "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        card = self.tree(self.card)
        for name in ("system/effector/agent_id", "system/effector/journal", "system/effector/machine", "data/effector/effector.conf",
                     "data/effector/policy", "system/keystore/device.key", "data/mode.conf", "data/clock.conf"):
            self.assertEqual(card.get(name), old[name], name)
        self.assertEqual(card["MANIFEST"], b"MIND-MANIFEST 1\ncommit 4567\n", "the new image")
        self.assertNotIn("data/link/rel/old.release", card, "the link's scratch is not kept")
        self.assertNotIn("netpolicy.txt", card, "the new image ships no policy, and --effector-from put none")
        self.assertEqual(card["system/netpolicy/netpolicy.txt"].decode(), f"{self.LINE}\n{self.TIME}",
                         "the agent's line and the time servers' kept, each once")
        self.assertIn(f"effector-from: not used: the card keeps machine {self.BOARD_ID}'s own agent", done.stdout)
        self.assertIn("effector-from: the card's own data/mode.conf, kept, stays", done.stdout)
        self.assertNotIn("\\data\\mode.conf", (self.root / "powershell.log").read_text(), "no mode put over the card's own")
        self.assertIn("link: E:\\link.conf written (baud=115200 run dev uart mmc-write), read back", done.stdout)
        record = (self.root / "home/.config/mind/machines" / self.BOARD_ID / "machine.txt").read_text()
        for line in (f"id {self.BOARD_ID}", "hostname mind-orangepi-zero3", "print Allwinner H618, 1 GiB", "commit 0123",
                     "device-key MIND 3D4017C3", "board orangepi-zero3"):
            self.assertIn(line + "\n", record)
        self.assertFalse([n for n, data in card.items() if self.MAC.encode() in data or b"mind-mbp2" in data or b"dummy-secret-token" in data],
                         "nothing of the machine whose server the card took")
        self.assertEqual(self.tree(kept_pc), pc_before, "that machine's kept files as they were")
        self.assertNotIn("dummy-secret", done.stdout + done.stderr)
        self.assertNotIn(self.SEED.hex(), done.stdout + done.stderr)

        # Written again after the owner changed its policy on the board, with --effector-from's lines still at the old
        # root (a card of before this task): the agent's and timed's lines stay, each once, beside the owner's.
        (self.card / "system/netpolicy/netpolicy.txt").write_text(f"{self.LINE}\n{self.TIME}netcheck 192.168.2.1 icmp\n")
        (self.card / "netpolicy.txt").write_bytes(f"{self.LINE}\n{self.TIME}".replace("\n", "\r\n").encode())
        done = self.run_script(*self.KEEP_ARGS, self.MAC, "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        card = self.tree(self.card)
        self.assertEqual(card["system/netpolicy/netpolicy.txt"].decode(), f"{self.LINE}\n{self.TIME}netcheck 192.168.2.1 icmp\n")
        self.assertEqual(card["system/effector/agent_id"], old["system/effector/agent_id"])
        self.assertEqual(card["system/keystore/device.key"], self.KEY)

    def test_keep_effector_alone_keeps_the_agent_and_its_policy(self):
        """--keep-effector alone: the agent and the policy holding its line; the device key is the card's new one."""
        repo, log = self.repository()
        self.boards_card()
        self.new_card()
        done = self.run_script("--board", "orangepi-zero3", "--link-dev", "--mmc-write", "--keep-effector", "--mode=maintenance", "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        card = self.tree(self.card)
        self.assertEqual(card["system/effector/agent_id"], f"{self.BOARD_ID}\n".encode())
        self.assertEqual(card["system/netpolicy/netpolicy.txt"].decode(), f"{self.LINE}\n{self.TIME}")
        self.assertNotIn("system/keystore/device.key", card, "no --keep-wifi: keystore makes a new key")
        self.assertNotIn("data/clock.conf", card, "no --keep-settings")
        self.assertIn("-Value 'maintenance'", (self.root / "powershell.log").read_text())

    def test_a_new_card_gets_the_new_agent(self):
        """The same command on a card that names no machine: the new agent from --effector-from, nothing kept; refused
        while a machine is kept as that board's, whose agent the card more likely is to get."""
        repo, log = self.repository()
        self.kept_machine()
        self.new_card()
        self.env["OLD_STATE"] = "fresh"
        done = self.run_script(*self.KEEP_ARGS, self.MAC, "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("Disk 7 holds no volume MIND CORE (a new card): nothing is saved from it.", done.stdout)
        self.assertIn("nothing is kept, and the card joins Effector as a new agent", done.stdout)
        card = self.tree(self.card)
        self.assertEqual(card["data/effector/effector.conf"].decode(),
                         "effector-config 1\nserver https://192.0.2.7\npin leaf:" + "ab" * 32 + "\ntoken none\nhostname mind-orangepi-zero3\n")
        self.assertEqual(card["netpolicy.txt"].decode(), f"{self.LINE}\n{self.TIME}")
        self.assertFalse([n for n in card if n.startswith(("system/", "data/clock"))], "nothing kept on a new card")
        self.assertIn("-Value 'maintenance'", (self.root / "powershell.log").read_text())
        self.assertEqual(sorted(p.name for p in (self.root / "home/.config/mind/machines").iterdir()), [self.MAC], "no machine kept")

        # A card of the same board's model, seen to name no machine, while a Zero 3 is kept: refused, naming it.
        board = self.root / "home/.config/mind/machines" / self.BOARD_ID
        board.mkdir()
        (board / "machine.txt").write_text(f"id {self.BOARD_ID}\nhostname mind-orangepi-zero3\nboard orangepi-zero3\n")
        self.forget_steps(log)
        shutil.rmtree(self.card); self.card.mkdir()
        (self.card / "EFI/BOOT").mkdir(parents=True); (self.card / "EFI/BOOT/BOOTAA64.EFI").write_bytes(b"loader")
        self.env["OLD_STATE"] = "E"
        err = self.refused(*self.KEEP_ARGS, self.MAC)
        self.assertIn(f"Disk 99 names no machine, and {self.BOARD_ID} is kept as orangepi-zero3's: --keep-settings --machine <id>", err)
        self.assertIn("Nothing is written.", err)
        self.nothing_written()
        # The other board's model has none kept: its card gets the new agent.
        done = self.run_script("--board", "orangepi-zero-plus2", "--keep-settings", "--effector-from", self.MAC, "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertTrue(self.tree(self.card)["data/effector/effector.conf"].decode().endswith("\nhostname mind-orangepi-zero-plus2\n"))
        # A card not seen at all (Enter, or no card in the reader) never gets a new agent.
        self.env["OLD_STATE"] = "absent"
        self.env["OLD_DISK_WAIT"] = "0"
        self.forget_steps(log)
        self.assertIn("No machine to keep the settings of", self.refused("--board", "orangepi-zero-plus2", "--keep-settings", "--effector-from", self.MAC))
        self.nothing_written()

    def test_a_kept_machine_goes_only_on_its_own_kind(self):
        """A PC's machine never goes on a board's card, a board's never on another board's card or a PC's disk, and a
        board's write reads no PC's disk: each refused before the writer opens."""
        repo, log = self.repository()
        kept_pc = self.kept_machine()
        board = self.root / "home/.config/mind/machines" / self.BOARD_ID
        board.mkdir()
        (board / "machine.txt").write_text(f"id {self.BOARD_ID}\nhostname mind-orangepi-zero3\nboard orangepi-zero3\n")
        keep = self.tree(self.root / "home")
        (self.card / "EFI/BOOT").mkdir(parents=True)
        (self.card / "EFI/BOOT/BOOTAA64.EFI").write_bytes(b"loader")
        cases = [(("--board", "orangepi-zero3", "--keep-settings", "--machine", self.MAC),
                  f"Machine {self.MAC} is kept for a PC's disk, and this write makes board orangepi-zero3's card"),
                 (("--board", "orangepi-zero-plus2", "--keep-effector", "--machine", self.BOARD_ID),
                  f"Machine {self.BOARD_ID} is kept for board orangepi-zero3's card, and this write makes board orangepi-zero-plus2's card"),
                 (("--keep-settings", "--machine", self.BOARD_ID),
                  f"Machine {self.BOARD_ID} is kept for board orangepi-zero3's card, and this write makes a PC's disk")]
        for args, said in cases:
            with self.subTest(args=args):
                self.forget_steps(log)
                err = self.refused(*args)
                self.assertIn(said, err)
                self.assertIn("Nothing is written.", err)
                self.nothing_written()
        # A PC's disk put in the card reader by mistake: not read, nothing written.
        shutil.rmtree(self.card); self.card.mkdir()
        for name, data in {"EFI/BOOT/BOOTX64.EFI": b"loader", "system/effector/agent_id": b"mind_00000000000000dd\n"}.items():
            (self.card / name).parent.mkdir(parents=True, exist_ok=True)
            (self.card / name).write_bytes(data)
        self.forget_steps(log)
        err = self.refused("--board", "orangepi-zero3", "--keep-settings")
        self.assertIn("Disk 99 is not a board's card (no EFI\\BOOT\\BOOTAA64.EFI on its volume MIND CORE)", err)
        self.nothing_written()
        self.assertEqual(self.tree(self.root / "home"), keep, "nothing kept, nothing changed")
        self.assertEqual(sorted(self.tree(self.card)), ["EFI/BOOT/BOOTX64.EFI", "system/effector/agent_id"], "the disk as it was")


    POLICY = "# dummy-secret-policy\r\neffector-policy 1\r\nagent on\r\nupdate check\r\ncollect log:\r\n"

    def test_effector_allow_on_a_new_agents_card(self):
        """--effector-allow (100004-LNK-0057): the rules in the card's policy after --effector-from put it, each in place
        of the rule of its key, the file read back; the policy's other lines never printed."""
        repo, log = self.repository()
        kept = self.kept_machine(policy=self.POLICY)
        before = self.tree(kept)
        done = self.run_script("--board", "orangepi-zero3", "--link-dev", "--mmc-write", "--effector-from", self.MAC,
                               "--effector-allow", "update   apply", "--effector-allow", "reboot on", "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual((self.card / "data/effector/policy").read_text(),
                         "# dummy-secret-policy\neffector-policy 1\nagent on\nupdate apply\ncollect log:\nreboot on\n")
        self.assertIn("effector-allow: the card's Effector policy gets `update apply`; `reboot on` after the agent's files", done.stdout)
        self.assertIn("effector-allow: E:\\data\\effector\\policy holds `update apply`, `reboot on`, 4 rules the gateway parses, read back", done.stdout)
        self.assertNotIn("dummy-secret", done.stdout + done.stderr)
        self.assertNotIn("collect log:", done.stdout + done.stderr)
        self.assertEqual(self.tree(kept), before, "the kept machine's policy as it was")

    def test_effector_allow_on_a_kept_agents_card(self):
        """With the board's own agent kept, the rule takes the place of its kept policy's rule of the same key."""
        repo, log = self.repository()
        self.boards_card(**{"data/effector/policy": b"effector-policy 1\nagent on\nupdate check\n"})
        self.new_card()
        done = self.run_script("--board", "orangepi-zero3", "--link-dev", "--mmc-write", "--keep-settings", "--effector-allow", "update apply", "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual((self.card / "data/effector/policy").read_text(), "effector-policy 1\nagent on\nupdate apply\n")
        self.assertEqual((self.card / "system/effector/agent_id").read_text(), f"{self.BOARD_ID}\n")
        # Written again with the same rule: still one `update` line.
        done = self.run_script("--board", "orangepi-zero3", "--link-dev", "--mmc-write", "--keep-settings", "--effector-allow", "update apply", "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual((self.card / "data/effector/policy").read_text(), "effector-policy 1\nagent on\nupdate apply\n")

    def test_a_policy_the_gateway_would_refuse_is_never_written(self):
        """Rules that make the card's whole policy one the gateway refuses (which allows nothing) leave it as it was."""
        repo, log = self.repository()
        roots = "".join(f"collect data/r{i}/\n" for i in range(8))
        self.kept_machine(policy="effector-policy 1\nagent on\n" + roots)
        done = self.run_script("--board", "orangepi-zero3", "--effector-from", self.MAC, "--effector-allow", "collect data/more/", "7")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual((self.card / "data/effector/policy").read_text(), "effector-policy 1\nagent on\n" + roots, "as --effector-from put it")
        self.assertIn("policy NOT changed: with the rules given the gateway would refuse it at its line 11 (too many of one rule)", done.stderr)
        self.assertIn(">>> The owner's Effector policy rules NOT put on the card", done.stderr)

    def test_effector_allow_refused(self):
        repo, log = self.repository()
        self.kept_machine(policy=self.POLICY)
        board = ("--board", "orangepi-zero3", "--effector-from", self.MAC)
        cases = [(("--effector-allow", "update apply"), "--effector-allow gives a board's card rules of the owner's Effector policy"),
                 (("--board", "orangepi-zero3", "--effector-allow", "update apply"), "it goes with --effector-from, --keep-effector or --keep-settings"),
                 ((*board, "--effector-allow", "update now"), "--effector-allow \"update now\": the gateway would refuse it (a rule's words are wrong"),
                 ((*board, "--effector-allow", "service init restart"), "the gateway would refuse it (a protected name or tree"),
                 ((*board, "--effector-allow", "collect data/effector/"), "the gateway would refuse it (a protected name or tree"),
                 ((*board, "--effector-allow", "frobnicate on"), "the gateway would refuse it (a key the grammar does not know"),
                 ((*board, "--effector-allow", "update apply # please"), "the gateway would refuse it (a rule's words are wrong"),
                 ((*board, "--effector-allow", "# update apply"), "a rule of the policy, not a comment or its first line"),
                 ((*board, "--effector-allow", "effector-policy 1"), "a rule of the policy, not a comment or its first line"),
                 ((*board, "--effector-allow", "update apply\nreboot on"), "printable ASCII on one line only"),
                 ((*board, "--effector-allow", "update apply", "--effector-allow", "update fetch"), "two rules for `update`"),
                 ((*board, "--effector-allow", "service sysmon start", "--effector-allow", "service sysmon stop"), "two rules for `service sysmon`")]
        for args, said in cases:
            with self.subTest(args=args):
                self.assertIn(said, self.refused(*args))
        self.assertFalse(log.exists(), "nothing built")
        self.assertFalse((self.root / "powershell.log").exists(), "nothing written")


class PolicyGrammar(unittest.TestCase):
    """The script's check of an owner's Effector policy (policy_check) against the gateway's parser, Policy::parse in
    libmind/src/effector/policy.rs, and its rule edit (policy_allow) against the shell's `effector policy allow`,
    policyedit::edit in shell/src/policyedit.rs: both built from this tree, both given the same files, the same answer."""

    @classmethod
    def setUpClass(cls):
        cls.dir = tempfile.TemporaryDirectory()
        cls.root = Path(cls.dir.name)
        (cls.root / "check.rs").write_text(
            "#![allow(dead_code)]\nextern crate alloc;\n"
            f"#[path = \"{ROOT / 'libmind/src/effector/policy.rs'}\"] mod policy;\n#[path = \"{ROOT / 'shell/src/policyedit.rs'}\"] mod policyedit;\n"
            "fn check(t: &str) -> Result<u16, (u16, &'static str)> { policy::Policy::parse(t.as_bytes()).map(|p| p.rules()).map_err(|e| (e.line, \"refused\")) }\n"
            "fn main() {\n    let a: Vec<String> = std::env::args().collect();\n    match a[1].as_str() {\n"
            "        \"check\" => for f in &a[2..] { match policy::Policy::parse(&std::fs::read(f).unwrap()) { Ok(p) => println!(\"ok {}\", p.rules()), Err(e) => println!(\"{} {:?}\", e.line, e.kind) } },\n"
            "        _ => { let cur = std::fs::read_to_string(&a[2]).ok(); match policyedit::edit(cur.as_deref(), policyedit::Asked::Allow(&a[3]), check) { Ok((out, _, _)) => print!(\"{}\", out), Err(_) => print!(\"REFUSED\") } }\n"
            "    }\n}\n")
        subprocess.run(["rustc", "--edition=2021", "-o", str(cls.root / "check"), str(cls.root / "check.rs")], cwd=ROOT, check=True, capture_output=True, timeout=300)
        text = (ROOT / "scripts/build_and_write.sh").read_text()
        cls.functions = "".join(re.search(rf"^{name}\(\) {{(?:[^\n]*}}\n|\n.*?^}}\n)", text, re.S | re.M).group(0) for name in ("policy_check", "policy_identity", "policy_allow"))

    @classmethod
    def tearDownClass(cls):
        cls.dir.cleanup()

    def files(self, texts):
        paths = []
        for i, data in enumerate(texts):
            path = self.root / f"policy-{self._testMethodName}-{i}"
            if data is not None:
                path.write_bytes(data if isinstance(data, bytes) else data.encode())
            paths.append(str(path))
        return paths

    def bash(self, script, *args):
        return subprocess.run(["bash", "-c", self.functions + script, "_", *args], capture_output=True, text=True, timeout=120).stdout

    KEY = "0123456789abcdef" * 4
    H = "effector-policy 1\n"

    def corpus(self):
        H, KEY = self.H, self.KEY
        rules = ["agent on", "agent off", "agent maybe", "agent", "service sysmon restart", "service sysmon start,stop,restart",
                 "service sysmon start,", "service Sysmon start", "service init start", "service effector_gw stop",
                 "service a_name_of_seventeen start", "service x", "log ring", "log boot", "log other", "collect data/reports/",
                 "collect data/reports", "collect log:", "collect log:/", "collect log:/x/", "collect data/effector/",
                 "collect data/effector", "collect data/apps/x/", "collect data/", "collect data/../x/", "collect data//x/",
                 "collect system/", "collect data/a\\b/", "collect data/" + "x" * 130 + "/", "deliver data/inbox/", "deliver data/",
                 "deliver log:/x/", "deliver data/effector/", "packages on", "packages yes", f"package-key demo {KEY}",
                 f"package-key * {KEY}", f"package-key Demo {KEY}", "package-key demo 0123", f"package-key demo {KEY.upper()}",
                 "update apply", "update check", "update fetch", "update off", "update now", "update", "update apply extra",
                 "reboot on", "screen off", "test none", "test files,log", "test firmware", "test files,files", "test bogus", "test",
                 "test files extra", "test sysinfo,file,files,log,lifecycle,network,display,window-manager,gpio",
                 "test sysinfo,file,files,log,lifecycle,network,display,window-manager", "max-bytes 1048576", "max-bytes 0",
                 "max-bytes 01", "max-bytes +5", "max-bytes 1073741824", "max-bytes 1073741825", "max-bytes 99999999999",
                 "max-bytes abc", "frobnicate on", "a b c d e", "effector-policy 1", "\tupdate\tapply ", "  update   apply  "]
        texts = [H + r + "\n" for r in rules]
        texts += [H + r + "\n" + r + "\n" for r in ("agent on", "service x start", "log ring", "collect log:", "deliver data/i/",
                                                    "packages on", f"package-key demo {KEY}", "update apply", "reboot on", "test none", "max-bytes 5")]
        texts += ["", "# only a comment\n", "\n\n", "effector-policy 2\n", "effector-policy 1 x\n", "update apply\n",
                  "# c\n\n  effector-policy 1\nupdate apply\n", H + "update apply\r\n", H + "update check\nupdate apply\n",
                  H + "collect log:\ncollect log:/\n", H + f"package-key demo {KEY}\npackage-key demo {KEY[::-1]}\n",
                  H + "".join(f"service s{i} start\n" for i in range(17)), H + "".join(f"collect data/r{i}/\n" for i in range(9)),
                  H + "".join(f"package-key k{i} {KEY}\n" for i in range(9)), H + "# " + "x" * 198 + "\n", H + "# " + "x" * 199 + "\n",
                  H + "update\x01apply\n", H + "update apply\x7f\n", H + "update\rapply\n", (H + "update apply\x00\n").encode(),
                  (H + "# \xff\n").encode("latin-1"), H + "# привет\nupdate apply\n", H + "# " + "x" * 120 + "\n" * 0,
                  H + ("# " + "x" * 98 + "\n") * 40 + "update apply\n", H + ("# " + "x" * 98 + "\n") * 41,
                  H + "service x start\nservice y stop\nlog ring\nlog boot\nupdate apply\nmax-bytes 5\ntest none\n"]
        return texts

    def test_the_check_agrees_with_the_gateways_parser(self):
        texts = self.corpus()
        paths = self.files(texts)
        gateway = subprocess.run([str(self.root / "check"), "check", *paths], capture_output=True, text=True, check=True).stdout.splitlines()
        script = self.bash('for f; do policy_check "$f" || true; done', *paths).splitlines()
        self.assertEqual(len(gateway), len(texts))
        for text, want, got in zip(texts, gateway, script):
            with self.subTest(policy=text):
                self.assertEqual(got, want)
        self.assertGreater(sum(line.startswith("ok") for line in gateway), 20)
        self.assertGreater(len({line.split()[1] for line in gateway if not line.startswith("ok")}), 8, "every kind of refusal")

    def test_a_rule_is_put_as_the_shells_effector_policy_allow_puts_it(self):
        H, KEY = self.H, self.KEY
        currents = [None, "", "\n \n", H, "# owner\r\n" + H + "agent on\r\nupdate check\r\n", H + "service x start\nservice y stop\n",
                    H + "collect log:\n# update apply\nupdate fetch\n", H + f"package-key demo {KEY}\n", "agent on\n",
                    H + "update check\nupdate fetch\n", H + "  update   check  \nreboot on", H + "".join(f"collect data/r{i}/\n" for i in range(8))]
        rules = ["update apply", "service x restart", "service z start", "collect log:", "collect data/new/", f"package-key demo {KEY[::-1]}",
                 "reboot off", "test files"]
        for current in currents:
            for rule in rules:
                with self.subTest(current=current, rule=rule):
                    path = self.files([current])[0]
                    want = subprocess.run([str(self.root / "check"), "allow", path, rule], capture_output=True, text=True, check=True).stdout
                    got = self.bash('policy_allow "$1" "$2" > "$1.new" && if policy_check "$1.new" > /dev/null; then cat "$1.new"; else printf REFUSED; fi', path, rule)
                    self.assertEqual(got, want)


class PullFirst(unittest.TestCase):
    """The pull comes before the options are read (801-LNK-0046): an old copy given an option only the new script knows
    pulls, and the new one runs with the same arguments. A clone of a temporary repository stands in for the
    maintainer's; nothing of this repository is fetched."""

    def git(self, *args, cwd):
        subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True,
                       env={**os.environ, "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t", "GIT_COMMITTER_NAME": "t",
                            "GIT_COMMITTER_EMAIL": "t@t"})

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        root = Path(self.dir.name)
        stub = root / "wslpath"
        stub.write_text("#!/bin/sh\nshift\necho \"$1\"\n")
        stub.chmod(0o755)
        self.root = root
        self.env = {**os.environ, "PATH": f"{root}:{os.environ['PATH']}", "TMPDIR": str(root)}
        for name in ("BUILD_AND_WRITE_UPDATED", "BUILD_AND_WRITE_COPY", "BUILD_AND_WRITE_SELF", "REPO", "BRANCH"):
            self.env.pop(name, None)
        # The origin's fast-test holds this script; the maintainer's clone is made from it, then the origin moves on.
        origin, work, other = root / "origin.git", root / "work", root / "other"
        self.git("init", "-q", "--bare", "-b", "fast-test", str(origin), cwd=root)
        self.git("clone", "-q", str(origin), str(other), cwd=root)
        (other / "scripts").mkdir()
        (other / "scripts/build_and_write.sh").write_text((ROOT / "scripts/build_and_write.sh").read_text())
        self.git("add", "-A", cwd=other)
        self.git("commit", "-q", "-m", "this script", cwd=other)
        self.git("push", "-q", "origin", "HEAD:fast-test", cwd=other)
        self.git("clone", "-q", "-b", "fast-test", str(origin), str(work), cwd=root)
        (other / "scripts/build_and_write.sh").write_text('#!/usr/bin/env bash\necho "THE NEW SCRIPT RAN: $*"\n')
        self.git("commit", "-q", "-am", "a newer script", cwd=other)
        self.git("push", "-q", "origin", "HEAD:fast-test", cwd=other)
        self.work = work

    def test_an_option_the_old_copy_does_not_know(self):
        done = subprocess.run(["bash", str(self.work / "scripts/build_and_write.sh"), "--an-option-of-tomorrow", "99"],
                              capture_output=True, text=True, env=self.env, timeout=60)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("build_and_write.sh changed with the pull: running the new one", done.stdout)
        self.assertIn("THE NEW SCRIPT RAN: --an-option-of-tomorrow 99", done.stdout)
        self.assertIn("echo", (self.work / "scripts/build_and_write.sh").read_text(), "the clone was pulled")

    def test_an_unknown_option_once_current(self):
        env = {**self.env, "BUILD_AND_WRITE_UPDATED": "1"}
        done = subprocess.run(["bash", str(ROOT / "scripts/build_and_write.sh"), "--no-such-option", "99"],
                              capture_output=True, text=True, env=env, timeout=60)
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertIn("unknown option --no-such-option", done.stderr)


if __name__ == "__main__":
    unittest.main()
