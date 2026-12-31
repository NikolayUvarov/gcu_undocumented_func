#!/usr/bin/env python3
"""Host test of scripts/link_update.py (351-KRN-0141): what goes over the cable, and how the updater's log is followed
across the trial restart (a scripted log, no machine)."""
import importlib.util, pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("link_update", ROOT / "scripts/link_update.py")
lu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(lu)


class Scripted:
    """A link whose log reads are given in turn; None is a read while the machine restarts."""
    def __init__(self, reads):
        self.reads = list(reads)

    def log(self):
        return self.reads.pop(0) if len(self.reads) > 1 else self.reads[0]


def follow(reads, before="", version=None):
    said = []
    try:
        return lu.follow(Scripted(reads), 5, said.append, pause=0, before=before, version=version), said
    except RuntimeError as e:
        return f"error: {e}", said


def test_release_files():
    manifest = (b"mind-manifest 1\nfile kernel.elf 10 aa 0 0\nfile shell.elf 20 bb 0 0\nfile memtest.elf 30 cc 0 0\n"
                b"file init.elf 40 dd 0 0\nfile LICENSES/LICENSE-MIT 5 ee 0 0\nfile voice/model.bin 6 ff 0 0\n"
                b"file EFI/BOOT/BOOTX64.EFI 7 ab 0 0\nfile app.elf 8 cd 0 0\nfile app2.elf 8 cd 0 0\n")
    files = lu.release_files(manifest, "x86_64", 7)
    # The boot files first, the loader (351-UPD-0010), then the applications (351-KRN-0151), a shared blob once; no
    # licence or model; the key file after the manifest (351-UPD-0026).
    assert files == ["blobs/aa", "blobs/bb", "blobs/dd", "blobs/ab", "blobs/cc", "blobs/cd", "releases/7/x86_64/MANIFEST",
                     "releases/7/x86_64/MANIFEST.SIG", "keys/current"], files
    # The key file's history before it, for a device that holds an older version (351-UPD-0027).
    assert lu.release_files(manifest, "x86_64", 7, [1, 2])[-3:] == ["keys/1", "keys/2", "keys/current"]
    # Another processor's loader is not this one's.
    assert "blobs/ab" not in lu.release_files(manifest, "aarch64", 7)


def test_follow():
    boot1 = "1 boot\n2 [UPDATER] CHECK: REFUSED: Missing\n"
    # Old refusals before the channel are not this update's; one between the read and the put (Missing) is not either.
    fetched = boot1 + "3 [UPDATER] CHECK: REFUSED: Missing\n4 [UPDATER] FETCH: VERSION 7 STAGED IN SLOT B\n5 [INIT] RESTARTING\n"
    boot2 = "1 boot\n2 [UPDATER] SLOT B ON TRIAL, VERSION 7\n3 [UPDATER] CHECK: REFUSED: Older\n4 [UPDATER] SLOT B CONFIRMED ON THE DISK: INIT CONFIRMED THE TRIAL BOOT\n"
    line, said = follow([fetched, None, None, boot2], before=boot1)
    assert line.startswith("4 [UPDATER] SLOT B CONFIRMED"), (line, said)
    assert "4 [UPDATER] FETCH: VERSION 7 STAGED IN SLOT B" in said and "2 [UPDATER] CHECK: REFUSED: Missing" not in said, said
    # A refusal of this update ends it.
    line, _ = follow([boot1 + "3 [UPDATER] CHECK: REFUSED: Signature\n"], before=boot1)
    assert line == "error: 3 [UPDATER] CHECK: REFUSED: Signature", line
    # Older before any trial: the machine runs a newer version.
    line, _ = follow([boot1 + "3 [UPDATER] CHECK: REFUSED: Older\n"], before=boot1)
    assert line == "error: 3 [UPDATER] CHECK: REFUSED: Older", line
    # A check of the channel as it was before the put, the running version's, refuses Older: not this update's, which
    # the next check fetches (the MacBook Pro, 2026-11-09). One that read this version and refuses Older ends it.
    racing = boot1 + "3 [UPDATER] CHECK stable: VERSION 6, MINIMUM 1; RUNNING 6\n4 [UPDATER] CHECK: REFUSED: Older\n"
    fetching = racing + "5 [UPDATER] CHECK stable: VERSION 7, MINIMUM 1; RUNNING 6\n6 [UPDATER] SLOT B CONFIRMED ON THE DISK\n"
    line, said = follow([racing, fetching], before=boot1, version=7)
    assert line.startswith("6 [UPDATER] SLOT B CONFIRMED"), (line, said)
    line, _ = follow([boot1 + "3 [UPDATER] CHECK stable: VERSION 7; RUNNING 8\n4 [UPDATER] CHECK: REFUSED: Older\n"], before=boot1, version=7)
    assert line == "error: 4 [UPDATER] CHECK: REFUSED: Older", line
    # Lines read once are not read again.
    line, said = follow([boot1 + "3 a\n", boot1 + "3 a\n4 b\n", boot1 + "3 a\n4 b\n5 [UPDATER] SLOT A CONFIRMED ON THE DISK\n"], before=boot1)
    assert line.startswith("5 ") and said.count("5 [UPDATER] SLOT A CONFIRMED ON THE DISK") == 1, said
    # No confirmation in time.
    line, _ = follow([boot1], before=boot1)
    assert line.startswith("error: no confirmation"), line
    # A read that lost its anchor (a long read of a large log, the MacBook Pro on 2026-10-31) holds old lines, an old
    # refusal among them: not taken for new; the next boot's log is (800-LNK-0034).
    late = "71482.148 [UPDATER] FETCH: 62 OF 104\n71483.511 [UPDATER] FETCH: 64 OF 104\n"
    stale = "68816.682 [UPDATER] CHECK stable: VERSION 6\n68816.683 [UPDATER] CHECK: REFUSED: Older\n"
    boot = "0.286 [INIT] LAUNCH\n2.860 [UPDATER] SLOT B ON TRIAL, VERSION 7\n3.019 [UPDATER] SLOT B CONFIRMED ON THE DISK\n"
    line, said = follow([late, stale, boot], before="71400.000 x\n")
    assert line.startswith("3.019 [UPDATER] SLOT B CONFIRMED"), (line, said)
    assert not any("REFUSED" in s for s in said) and said.count("71483.511 [UPDATER] FETCH: 64 OF 104") == 1, said
    # Without the anchor, a line of the same uptime as the last read is still new unless it was read.
    line, said = follow(["5.100 a\n5.170 [UPDATER] RECORD\n", "5.170 [UPDATER] RECORD\n5.170 [UPDATER] SLOT A CONFIRMED ON THE DISK\n"], before="5.000 y\n")
    assert line == "5.170 [UPDATER] SLOT A CONFIRMED ON THE DISK" and said.count("5.170 [UPDATER] RECORD") == 1, (line, said)


def test_a_read_cut_short_is_not_the_next_boot():
    """000-LNK-0049 (the DEXP, 2026-11-20): as the machine restarted for the trial, a read of the log came back cut
    short. It began at the boot's start and ended before the last line read, so it was taken for the next boot's log,
    and the confirmation of the update before, in it, for this one's."""
    old = ("0.138 init: [INIT] LAUNCH: MANIFEST 9fcd SLOT B ON TRIAL\n8.621 updater: [UPDATER] SLOT B ON TRIAL, VERSION 6\n"
           "26.676 updater: [UPDATER] SLOT B CONFIRMED ON THE DISK: INIT CONFIRMED THE TRIAL BOOT\n63.588 wifi: x\n")
    staged = old + "727.707 updater: [UPDATER] CHECK stable: VERSION 7, MINIMUM 1; RUNNING 6\n737.740 updater: [UPDATER] FETCH: VERSION 7 STAGED IN SLOT A: 111 FILES\n"
    cut = old[:-9]  # the same log from its start, its last line cut
    boot = ("0.138 init: [INIT] LAUNCH: MANIFEST 1558 SLOT A ON TRIAL\n11.570 updater: [UPDATER] SLOT A ON TRIAL, VERSION 7\n"
            "28.533 updater: [UPDATER] SLOT A CONFIRMED ON THE DISK: INIT CONFIRMED THE TRIAL BOOT\n")
    line, said = follow([staged, cut, None, boot], before=old, version=7)
    assert line.startswith("28.533 updater: [UPDATER] SLOT A CONFIRMED"), (line, said)
    assert not any("SLOT B CONFIRMED" in s for s in said), said
    # A confirmation of another slot than the one staged, or in a boot that tries another version, is not this
    # update's, even in a log that is the next boot's: the machine fell back, and no confirmation of this release comes.
    back = "0.140 init: [INIT] LAUNCH: MANIFEST 9fcd SLOT B\n9.000 updater: [UPDATER] SLOT B ON TRIAL, VERSION 6\n27.000 updater: [UPDATER] SLOT B CONFIRMED ON THE DISK\n"
    line, said = follow([staged, back], before=old, version=7)
    assert line.startswith("error: no confirmation"), (line, said)
    assert lu.within(["a", "b"], ["x", "a", "b", "c"]) and lu.within(["a", "b"], ["a", "bcd"]) and not lu.within(["a", "c"], ["a", "b", "c"])
    assert not lu.within([], ["a"]) and not lu.within(["a", "b", "c"], ["a", "b"])


def test_only_what_ends_the_update_is_its_refusal():
    """800-LNK-0034 (the MacBook Pro, 2026-12-31): between the staging and the trial the updater said the store refused a
    block of a file, so the version is not kept there; the update went on, and the script had ended with 1."""
    staged = "11448.688 updater: [UPDATER] FETCH: VERSION 7 STAGED IN SLOT A: 158 FILES, 70813848 BYTES FETCHED\n"
    beside = ("11508.991 updater: [UPDATER] STORE: VERSION 7 NOT KEPT: THE STORE REFUSED A BLOCK OF MIND/A/a733_gmac.elf (Store)\n"
              "11509.000 updater: [UPDATER] SLOT A: period.txt REFUSED (a number)\n11509.100 updater: [UPDATER] VERSION 5 WAS REFUSED ON TRIAL (system/updater/refused): x\n"
              "11509.200 updater: [UPDATER] SLOT A'S TRIAL FELL BACK TO THIS SLOT AT AN EARLIER BOOT (RECORD 7): x\n11509.300 updater: [UPDATER] A TRIAL REFUSED BEFORE (x): y\n")
    boot = "12.133 updater: [UPDATER] SLOT A ON TRIAL, VERSION 7; x\n16.864 updater: [UPDATER] SLOT A CONFIRMED ON THE DISK: INIT CONFIRMED THE TRIAL BOOT\n"
    line, said = follow([staged + beside, None, boot], before="1.000 x\n", version=7)
    assert line.startswith("16.864 updater: [UPDATER] SLOT A CONFIRMED"), (line, said)
    for end in ("INIT REFUSED THE TRIAL BOOT: x", "ROLLBACK: VERSION 5 IN SLOT B ON TRIAL", "VERSION 7 WAS REFUSED ON TRIAL (x): y", "FETCH: REFUSED: Signature",
                "SLOT A'S TRIAL OF VERSION 7 FELL BACK TO THIS SLOT: x", "SLOT A'S TRIAL FELL BACK TO THIS SLOT; THE KERNEL RECORDED NO FAULT"):
        line, _ = follow([staged + f"11600.000 updater: [UPDATER] {end}\n"], before="1.000 x\n", version=7)
        assert line == f"error: 11600.000 updater: [UPDATER] {end}", line


class Recorded:
    """A link that answers `log` with `text` and records what is put."""
    def __init__(self, text):
        self.text, self.puts = text, []

    def log(self):
        return self.text

    def put(self, path, name):
        self.puts.append(name)


def test_an_updater_with_no_source_is_refused_before_any_put():
    # 801-LNK-0044: the old updater with no update.txt takes nothing from data/link/rel/, so nothing is put.
    old = "1.200 [UPDATER] NO update.txt: IT ACTS ONLY WHEN ASKED, AND HAS NO SOURCE\n"
    assert "update the updater first" in lu.sourceless(old)
    link = Recorded(old)
    try:
        lu.update(link, "/nowhere", b"mind-manifest 1\n", "x86_64", 7, 1, say=lambda line: None)
        raise AssertionError("not refused")
    except RuntimeError as e:
        assert "has no source" in str(e), e
    assert link.puts == [], link.puts
    # One that names the directory, or that read update.txt, goes on.
    assert lu.sourceless(old + "1.300 [UPDATER] SOURCE data/link/rel: THE CABLE'S RELEASES\n") is None
    assert lu.sourceless("1.200 [UPDATER] SLOT A, VERSION 5\n") is None
    assert lu.sourceless(None) is None


def test_the_channel_named_is_put_last():
    import tempfile
    with tempfile.TemporaryDirectory() as server:
        root = pathlib.Path(server)
        for name in ("keys/current", "channels/beta", "timestamps/beta"):
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            (root / name).write_bytes(b"x")
        link = Recorded("")
        # The source check, the log before the channel, then the confirmation at the follower's first read.
        reads = iter(["1.000 boot\n", "1.000 boot\n", "1.000 boot\n2.000 [UPDATER] SLOT B CONFIRMED ON THE DISK\n"])
        link.log = lambda: next(reads)
        line = lu.update(link, root, b"mind-manifest 1\n", "x86_64", 7, 5, say=lambda line: None, channel="beta")
        assert line.startswith("2.000 [UPDATER] SLOT B CONFIRMED"), line
        assert link.puts[-2:] == ["channels/beta", "timestamps/beta"], link.puts


if __name__ == "__main__":
    for name, test in list(globals().items()):
        if name.startswith("test_"):
            test()
            print(f"ok {name}")
    print("link_update_test: all passed")
