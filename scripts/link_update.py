#!/usr/bin/env python3
"""An update of MIND Core through the link (351-KRN-0141): this build as a signed release, put into data/link/rel/ on
the machine at the other end of the cable with mindlink, and the updater's log followed through the trial restart
until the new slot is confirmed or the update refused.

Usage:
    link_update.py PORT [--version N] [--arch x86_64|aarch64] [--root DIR] [--channel NAME] [--mindlink PATH]
                        [--timeout S] [--mindlink-option OPTION]...

    PORT          the serial port mindlink speaks on (COM10, /dev/ttyUSB0, tcp:HOST:PORT)
    --version N   the release's version (default: the time as YYYYMMDDHHMM, above any earlier one of this script)
    --root DIR    the signed build (default: usb_root, aarch64_root with --arch aarch64)
    --channel     the channel the release is published in, which the other end's updater reads (default stable)
    --mindlink    the mindlink program (default: mindlink on the PATH)
    --timeout S   how long to follow the log after the channel is put (default 1800 s)
    --mindlink-option OPTION   passed to every mindlink call, once per word (--mindlink-option=--baud
                  --mindlink-option=460800)

The machine needs an image with slots (make_usb_image.py --slots). link asks no word of link.conf for this
(801-LNK-0044): the files go to data/link/, which it always serves, and the file sets only its rate and address
(460800 bit/s without one). init starts link only while the boot volume holds a link.conf, empty or not, until it
starts it with none (801-LNK-0044's request to KRN). The updater takes the release from data/link/rel/ with this
update.txt at the volume's root,
    source data/link/rel
    channel stable
    automatic apply
    every 60
and, once it takes that directory whatever update.txt says (801-LNK-0044's request to UPD), with any update.txt or
none. An updater that says it has no source and names no data/link/rel in the log is refused at once, before anything
is put.

The release is signed as scripts/release.py signs one: the manifest with the build's boot key, the channel with
$MIND_RELEASE_KEY, or the public test release key without it, under the key file the server tree holds (the test one
without it, 351-UPD-0026). Only what the updater reads goes over the cable: the boot files' and the applications'
blobs (mindlink skips a file the other end holds already, so an unchanged application costs a check), the manifest and
its signature, the key file, then the channel, last. Exit status: 0 when the updater confirmed the new slot on the disk, 1 when a step was refused or the
time ran out, 2 for a usage error.
"""
import argparse
import datetime
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import boot_slots  # noqa: E402
import release  # noqa: E402
import sign_manifest  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
DIR = "rel"  # below data/link/: update.txt's `source data/link/rel`
DONE = re.compile(r"\[UPDATER\] SLOT ([AB]) CONFIRMED ON THE DISK")
# What ends an update: a step refused, the trial refused or fallen back from, a rollback. The updater refuses other things
# as well, a block of the store among them, and goes on (800-LNK-0034: the MacBook Pro, 2026-12-31).
FAILED = re.compile(r"\[UPDATER\] (?:[^:]*: REFUSED: |INIT REFUSED THE TRIAL BOOT|ROLLBACK: VERSION |VERSION (?P<refused>\d+) WAS REFUSED ON TRIAL"
                    r"|SLOT [AB]'S TRIAL (?:OF VERSION (?P<fell>\d+) )?FELL BACK TO THIS SLOT(?! AT AN EARLIER BOOT))")
NO_SOURCE = "[UPDATER] NO update.txt: IT ACTS ONLY WHEN ASKED, AND HAS NO SOURCE"  # an updater that reads only update.txt's source
CHECKED = re.compile(r"\[UPDATER\] CHECK \S+: VERSION (\d+)")
STAGED = re.compile(r"\[UPDATER\] FETCH: VERSION (\d+) STAGED IN SLOT ([AB])")
TRIAL = re.compile(r"\[UPDATER\] SLOT ([AB]) ON TRIAL, VERSION (\d+)")
ANCHOR = 8  # lines that mark where the last read of the log ended
BOOT_S = 60  # a log whose first line is this young is a new boot's


def boot_file(name):
    """The kernel and the boot services: what a slot held before 351-UPD-0023."""
    return name == "kernel.elf" or name in boot_slots.BOOT_FILES


def loader(name, arch):
    """The loader the manifest lists for `arch`: the updater stages it into the slot too (351-UPD-0010)."""
    return boot_slots.LOADERS.get(name) == {"x86_64": "BOOTX64.EFI", "aarch64": "BOOTAA64.EFI"}[arch]


def application(name):
    """A listed program at the volume's root that is no boot file: the updater stages it into the slot (351-UPD-0023).
    The licences, the voice model and data stay at the root."""
    return "/" not in name and name.endswith(".elf") and not boot_file(name)


def release_files(manifest, arch, version, key_versions=()):
    """What the updater reads of a release, in the order it is put: the boot files' blobs, the loader's (351-UPD-0010),
    the applications' (351-KRN-0151), then the manifest and its signature, then the key file's versions `key_versions`
    (351-UPD-0027) and the key file (351-UPD-0026). A blob two files share goes once. The channel, `channels/stable`, goes last and is
    not in the list, nor its timestamp, which goes after it (351-UPD-0028)."""
    files = release.manifest_files(manifest)
    blobs = ([digest for name, _, digest in files if boot_file(name)] + [digest for name, _, digest in files if loader(name, arch)]
             + [digest for name, _, digest in files if application(name)])
    return ([f"blobs/{digest}" for digest in dict.fromkeys(blobs)] + [f"releases/{version}/{arch}/MANIFEST", f"releases/{version}/{arch}/MANIFEST.SIG"]
            + [f"keys/{v}" for v in key_versions] + ["keys/current"])


def build(root, arch, version, temp, channel="stable"):
    """The signed build at `root` staged and published as release `version` of `channel` into a server tree under `temp`."""
    staged, server = Path(temp) / "staged", Path(temp) / "server"
    # A copy signed again with the release's version, which the bootloader's floor reads (351-UPD-0024).
    volume = Path(temp) / "volume"
    shutil.copytree(root, volume)
    sign_manifest.sign_volume(volume, version=version)
    release.stage(version, staged, {arch: volume})
    release.publish(staged, server, channel=channel)
    return server, (volume / "MANIFEST").read_bytes()


class Link:
    """mindlink calls to one port."""
    def __init__(self, mindlink, port, options=()):
        self.command = [str(mindlink), *options, port]

    def run(self, *args, ok=True, timeout=600):
        r = subprocess.run([*self.command, *args], capture_output=True, text=True, timeout=timeout)
        if ok and r.returncode != 0:
            raise RuntimeError(f"mindlink {' '.join(args)}: exit {r.returncode}: {(r.stdout + r.stderr).strip()[-500:]}")
        return r

    def put(self, path, name):
        self.run("mkdir", f"{DIR}/{name.rpartition('/')[0]}")
        self.run("put", str(path), f"{DIR}/{name}")

    def log(self):
        """The other end's log, or None while it does not answer (a restart)."""
        try:
            r = self.run("log", ok=False, timeout=120)
        except subprocess.TimeoutExpired:
            return None
        return r.stdout if r.returncode == 0 else None


def stamp(line):
    """A log line's uptime in seconds, its first word; None for a line without one."""
    try:
        return float(line.split(" ", 1)[0])
    except ValueError:
        return None


def latest(lines):
    return next((s for s in map(stamp, reversed(lines)) if s is not None), None)


def within(lines, read):
    """Whether `lines` is a run of the lines of `read`, its last line perhaps cut short: a read of the same log that
    ended early."""
    n = len(lines)
    return bool(n) and any(read[i:i + n - 1] == lines[:-1] and read[i + n - 1].startswith(lines[-1])
                           for i in range(len(read) - n + 1) if read[i] == lines[0] or n == 1)


def fresh(lines, anchor, last=None, read=()):
    """The lines after `anchor`, the last lines read before, and whether this read is current. Without the anchor
    (800-LNK-0034: a long read of a large log lost it and took old lines for new), by the uptimes after `last`, the
    latest read: all lines for the next boot, whose log begins again; none for a read that ends before `last`, nor for
    one that is a part of `read`, the log as it was last read whole (000-LNK-0049: a read cut short as the machine
    restarted began at the boot's start and was taken for the next boot's)."""
    n = len(anchor)
    for i in range(len(lines) - n, -1, -1) if n else ():
        if lines[i:i + n] == anchor:
            return lines[i + n:], True
    stamps = [s for s in map(stamp, lines) if s is not None]
    if last is None or not stamps:
        return lines, True
    if stamps[-1] < last:
        return (lines, True) if stamps[0] < BOOT_S and not within(lines, list(read)) else ([], False)
    seen = set(anchor)
    return [line for line in lines if (stamp(line) or 0) > last or (stamp(line) == last and line not in seen)], True


def follow(link, timeout, say=print, pause=5, before="", version=None):
    """The updater's lines after `before` (the log as it was), across the trial restart, until the new slot is
    confirmed on the disk (its line returned) or a step is refused (an error). With `version`, an Older refusal of a
    check that read another version is not this update's: the channel as it was before the put (the MacBook Pro,
    2026-11-09)."""
    deadline, anchor, trial, checked = time.monotonic() + timeout, before.splitlines()[-ANCHOR:], False, None
    last, read = latest(before.splitlines()), before.splitlines()
    # The slot this release was staged in, and the version the boot being read runs on trial: a confirmation of
    # another slot, or in a boot that tries another version, is an earlier update's (000-LNK-0049).
    staged, trying = None, None
    while time.monotonic() < deadline:
        text = link.log()
        if text is None:
            time.sleep(pause)
            continue
        lines = text.splitlines()
        new, current = fresh(lines, anchor, last, read)
        for line in new:
            if "[UPDATER]" in line or "TRIAL" in line:
                say(line)
            fetched, tried, done = STAGED.search(line), TRIAL.search(line), DONE.search(line)
            if fetched and (version is None or int(fetched.group(1)) == version):
                staged = fetched.group(2)
            trying = int(tried.group(2)) if tried else trying
            if done and (staged is None or done.group(1) == staged) and (version is None or trying is None or trying == version):
                return line
            trial = trial or "ON TRIAL, VERSION" in line
            seen = CHECKED.search(line)
            checked = int(seen.group(1)) if seen else checked
            if "REFUSED: Older" in line and version is not None and checked is not None and checked != version:
                continue
            # A check that ran before the channel was whole finds it missing; once the new slot runs on trial, a check
            # finds nothing newer. Neither refusal is the update's.
            failed = FAILED.search(line)
            of = failed and (failed["refused"] or failed["fell"])  # the version whose trial it was, where the line names it
            if failed and (of is None or version is None or int(of) == version) and "REFUSED: Missing" not in line and not (trial and "REFUSED: Older" in line):
                raise RuntimeError(line.strip())
        if current:
            anchor, last, read = lines[-ANCHOR:] or anchor, latest(lines) if lines else last, lines or read
        time.sleep(pause)
    raise RuntimeError(f"no confirmation within {timeout} s")


def sourceless(log):
    """Why the other end's updater takes nothing from data/link/rel/, or None: it said at its start that it has no source
    (no update.txt) and no line names the directory (801-LNK-0044)."""
    if log and NO_SOURCE in log and f"data/link/{DIR}" not in log:
        return (f"the other end's updater has no source ({NO_SOURCE.split('] ', 1)[1]}) and reads nothing from data/link/{DIR}/: "
                f"put update.txt naming it (source data/link/{DIR}), or update the updater first (801-LNK-0044)")
    return None


def update(link, server, manifest, arch, version, timeout, say=print, channel="stable"):
    """Puts release `version` of `channel` from `server` and follows the log to its end."""
    why = sourceless(link.log())
    if why:
        raise RuntimeError(why)
    files = release_files(manifest, arch, version, release.key_versions(release.destination(server)))
    started = time.monotonic()
    for index, name in enumerate(files, 1):
        link.put(Path(server) / name, name)
        say(f"PUT {index} OF {len(files)}: {name}")
    say(f"PUT {len(files)} FILES IN {time.monotonic() - started:.0f} S; NOW THE CHANNEL")
    # Before the channel the log's end is noted: the updater's lines that follow are this release's.
    before = link.log()
    if before is None:
        raise RuntimeError("the other end's log could not be read")
    link.put(Path(server) / f"channels/{channel}", f"channels/{channel}")
    # Then the timestamp naming it (351-UPD-0028): until it is there the updater holds the channel it had.
    link.put(Path(server) / f"timestamps/{channel}", f"timestamps/{channel}")
    return follow(link, timeout, say, before=before, version=version)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("port")
    parser.add_argument("--version", type=int, default=int(datetime.datetime.now(datetime.timezone.utc).strftime("%Y%m%d%H%M")))
    parser.add_argument("--arch", choices=sorted(release.ARCHES), default="x86_64")
    parser.add_argument("--root", type=Path)
    parser.add_argument("--channel", default="stable")
    parser.add_argument("--mindlink", default="mindlink")
    parser.add_argument("--timeout", type=int, default=1800)
    parser.add_argument("--mindlink-option", action="append", default=[])
    args = parser.parse_args(argv)
    root = args.root or ROOT / release.ARCHES[args.arch]
    link = Link(args.mindlink, args.port, args.mindlink_option)
    try:
        print(link.run("hello").stdout.strip())
        with tempfile.TemporaryDirectory(prefix="mind-link-update-") as temp:
            server, manifest = build(root, args.arch, args.version, temp, args.channel)
            print(f"RELEASE {args.version} OF {root} ({args.arch}), CHANNEL {args.channel}")
            line = update(link, server, manifest, args.arch, args.version, args.timeout, channel=args.channel)
        print(f"CONFIRMED: {line.strip()}")
        return 0
    except (RuntimeError, release.ReleaseError, subprocess.TimeoutExpired) as e:
        print(f"link_update: {e}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
