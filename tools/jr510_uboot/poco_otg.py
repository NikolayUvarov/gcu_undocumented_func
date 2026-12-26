"""Offline POCO C40 board selection and passive OTG monitor checks (100005-MOB-0074)."""
import argparse
from hashlib import sha256
from pathlib import Path
import re
from struct import unpack_from
import subprocess
import sys
from tempfile import TemporaryDirectory

VENDOR = "4ec6af98f02337c2cfb96e453eeec47f8c0e704cf5287058e0249a01080547a8"
DTBO = "4619816f1e6a0d73ffa6c2f596aa7adc9314700bb3b77cf9c0f98cc9c912ba15"
PHY = "/soc@0/usb_phy@3450E2E0"
MANAGER = "/soc@0/jlq-charger-manager"
ID = "/soc@0/usb_id"
PINS = "/soc@0/gpio@3450D000"


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def verified(path, size, digest):
    with path.open("rb") as f:
        data = f.read(size + 1)
    require(len(data) == size and sha256(data).hexdigest() == digest,
            "unsupported ROM or image checksum")
    return data


def selection(indices):
    require(re.fullmatch(r"[1-9][0-9]?(?:,[1-9][0-9]?){2}", indices),
            "expected board,panel,service indices from androidboot.dtbo_idx")
    board, panel, service = map(int, indices.split(","))
    require(board in (4, 5, 6, 7, 8, 16) and panel in (3, 12, 14, 15) and service in (1, 2, 10, 17),
            "unknown board or misplaced overlay")
    return board, panel, service


def command(*args):
    result = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, timeout=10, check=True)
    return result.stdout.decode("ascii").strip()


def route(get):
    for node in (PINS, ID, PHY, MANAGER):
        if "status" in get(node, None).splitlines():
            require(get(node, "status") in ("okay", "ok"), "disabled USB node")
    require(get(ID, "compatible") == "jlq,extcon-usb-gpio"
            and get(PHY, "compatible") == "jlq,jlq-usb-phy"
            and get(MANAGER, "compatible") == "jlq,charger-manager", "unknown USB nodes")
    pin = get(PINS, "phandle", "x")
    provider = get(ID, "phandle", "x")
    require(pin not in ("", "0", "ffffffff") and provider not in ("", "0", "ffffffff")
            and get(ID, "id-gpio", "x") == pin + " 3d 0", "unexpected ID wiring")
    paths = []
    for node in (PHY, MANAGER):
        names = set(get(node, None).splitlines()) & {"usb-id-extcons", "usb-dev-extcons", "extcon"}
        if names == {"usb-dev-extcons"} and get(node, "usb-dev-extcons") == "4-006b 4-003b":
            paths.append("device chargers only, no ID consumer")
        elif names == {"extcon"}:
            cells = get(node, "extcon", "x").split()
            require(len(cells) == 2 and cells[1] == provider and cells[0] != provider,
                    "unexpected ID reference")
            paths.append("second extcon references GPIO61")
        else:
            raise ValueError("ambiguous USB routing")
    require(paths[0] == paths[1], "USB consumers disagree")
    return paths[0]


def inspect(images, indices):
    entries = selection(indices)
    table = verified(images / "dtbo.img", 25165824, DTBO)
    vendor = verified(images / "vendor_boot.img", 100663296, VENDOR)
    with TemporaryDirectory() as tmp:
        base = Path(tmp) / "base"
        base.write_bytes(vendor[42844160:42844160 + 255480])
        overlays, ids = [], []
        for entry, kind in zip(entries, ("board", "panel", "svc")):
            size, offset = unpack_from(">II", table, 32 + entry * 32)
            path = Path(tmp) / kind
            path.write_bytes(table[offset:offset + size])
            overlays.append(path)
            value = command("fdtget", "-t", "x", path, "/", f"jlq,{kind}-id").split()
            require(len(value) == 2 and value[1] == "0", "unknown overlay ID")
            ids.append(int(value[0], 16))
        merged = Path(tmp) / "merged"
        command("fdtoverlay", "-i", base, "-o", merged, *overlays)

        def get(node, key, fmt="s"):
            if key is None:
                return command("fdtget", "-p", merged, node)
            return command("fdtget", "-t", fmt, merged, node, key)

        return f"board=0x{ids[0]:02x} panel={ids[1]} svc={ids[2]} GPIO61 declared, {route(get)}"


START = "MIND USB monitor: release Volume Up, no source power"
END = "MIND USB monitor: end, no OTG until reboot"
STAGES = ("empty", "a", "empty", "b", "empty", "mouse-a", "empty", "mouse-b", "empty")
SAMPLE = re.compile(r"([a-z-]+) +USB +(\d\d) +ID up/open/up +([01]{3}) +PON +([\da-f]{2}) +08 +([\da-f]{2}) +0A +([\da-f]{2})", re.ASCII)


def monitor(text):
    lines = text.splitlines()
    require(len(lines) == 62 and lines[0] == START and lines[-1] == END,
            "need one complete no-source monitor run")
    phase, stable, transitions, changing = -1, 0, [], False
    for second, line in zip(range(60, 0, -1), lines[1:-1]):
        match = SAMPLE.fullmatch(line)
        require(match and int(match[2]) == second, "invalid or missing countdown sample")
        tag, _, bits, pon, status, good = match.groups()
        require(not (int(pon, 16) & 7) and status == "00" and not (int(good, 16) & 128),
                "external power, charger or boost indication")
        if tag == "change":
            require(stable >= 5, "short interval before change")
            changing = True
            continue
        if changing or phase == -1 or tag != STAGES[phase]:
            changing = False
            require(phase == -1 or stable >= 5, "short settled interval")
            phase += 1
            require(phase < len(STAGES) and tag == STAGES[phase], "wrong attachment order")
            stable = 0
        level = "1" if tag == "empty" else "0"
        require(bits[0] == bits[2] == level, "biased ID does not track the adapter")
        stable += 1
        if stable == 5:
            transitions.append(second)
    require(len(transitions) == len(STAGES) and tag == "empty", "missing final removal or incomplete run")
    return "candidate only, repeat independently. Five samples at seconds " + ",".join(map(str, transitions))


RING = re.compile(rb"\[ *([0-9]{1,12})\.([0-9]{3})\] (.*)")
BOOT = re.compile(rb"effector\([0-9]+\) EFFECTOR: BOOT ID (mind-boot-[1-9][0-9]*) \(NATIVE CONTRACT 1\.6\)")
PIN = re.compile(rb"nvt_ts\(([1-9][0-9]*)\) \[NVT_TS\] PASSIVE GPIO61 (.*)")
LEVEL = re.compile(rb"(Low|High|Output|Unstable) \(USB ROLE UNCHANGED\)")
WINDOW = re.compile(rb"(WINDOW|END) ([0-9]{1,12}) MS LOW ([0-9]{1,5}) HIGH ([0-9]{1,5}) OUTPUT ([0-9]{1,5}) UNSTABLE ([0-9]{1,5}) GAPS ([0-9]{1,5})")


def observer(data, boot):
    """Describe a single boot's passive observer, never infer attachment or authorize VBUS."""
    require(re.fullmatch(r"mind-boot-[1-9][0-9]*", boot), "expected a persistent boot ID")
    seen = ended = False
    pid = level = None
    reported = set()
    previous, changes, elapsed, samples = -1, 0, 0, 0
    windows = 0
    rows = []
    for line in data.splitlines():
        event = RING.fullmatch(line)
        require(event, "need raw timestamped ring records")
        ms = int(event[1]) * 1000 + int(event[2])
        require(previous <= ms, "ring time moved backwards")
        previous = ms
        source = event[3]
        if source.startswith(b"effector(") and b" EFFECTOR: BOOT ID " in source:
            identity = BOOT.fullmatch(source)
            require(identity and identity[1] == boot.encode("ascii"), "different or invalid boot")
            seen = True
        if not source.startswith(b"nvt_ts(") or b"PASSIVE GPIO61" not in source:
            continue
        pin = PIN.fullmatch(source)
        require(pin and not ended, "invalid observer record or data after END")
        require(pid is None or pid == pin[1], "observer restarted")
        pid = pin[1]
        value = LEVEL.fullmatch(pin[2])
        if value:
            require(value[1] != level and changes < 32, "repeated level or too many reports")
            level = value[1]
            reported.add(level)
            changes += 1
            rows.append(f"{ms} ms  {level.decode('ascii')}")
            continue
        window = WINDOW.fullmatch(pin[2])
        require(window, "invalid observer counts")
        ended = window[1] == b"END"
        duration, low, high, output, unstable, gaps = map(int, window.groups()[1:])
        elapsed += duration
        total = low + high + output + unstable
        samples += total
        require(samples <= 12000 and total <= duration // 100 + 1, "impossible sample counts")
        # An END after a stall can have an extra gap following the last sample.
        require(gaps <= total + int(ended and total > 0 and duration >= total * 200),
                "impossible gap count")
        counts = {b"Low": low, b"High": high, b"Output": output, b"Unstable": unstable}
        require(all(counts[k] for k in reported), "reported level absent from samples")
        reported.clear()
        require(ended or (duration >= 30000 and total and elapsed < 1200000 and changes < 32),
                "invalid observation interval")
        windows += 1
        require(windows <= 40 and elapsed <= ms, "inconsistent observation time")
        if total < 3 or gaps or output or unstable or duration >= (total + 1) * 200:
            quality = "inconclusive"
        elif low and high:
            quality = "mixed inputs"
        else:
            quality = "low samples only" if low else "high samples only"
        rows.append(f"{ms} ms  {window[1].decode('ascii')} {duration} ms  low {low} high {high} "
                    f"output {output} unstable {unstable} gaps {gaps}  {quality}")
    require(seen, "missing expected boot ID")
    require(windows, "no passive observer summary in this ring")
    rows.append(("END seen" if ended else "partial trace") + ". Observations only. No USB role or power decision.")
    return "\n".join(rows)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    sub = cli.add_subparsers(dest="mode", required=True)
    board = sub.add_parser("board", help="merge the owner's RGFRUXM overlays with device-tree-compiler")
    board.add_argument("images", type=Path)
    board.add_argument("indices", help="androidboot.dtbo_idx value only")
    sub.add_parser("monitor", help="check a tagged 60 s passive trace").add_argument("trace", type=Path)
    ring = sub.add_parser("observer", help="summarize MIND GPIO61 records from a raw boot ring")
    ring.add_argument("trace", type=Path)
    ring.add_argument("--boot", required=True, help="expected Effector boot ID")
    args = cli.parse_args()
    try:
        if args.mode == "board":
            print(inspect(args.images, args.indices))
        elif args.mode == "observer":
            with args.trace.open("rb") as f:
                data = f.read(1048577)
            require(len(data) <= 1048576, "ring too large")
            print(observer(data, args.boot))
        else:
            with args.trace.open("rb") as f:
                data = f.read(8193)
            require(len(data) <= 8192, "trace too large")
            print(monitor(data.decode("ascii")))
    except (OSError, subprocess.SubprocessError, UnicodeError):
        sys.exit("cannot read inputs or run fdtget and fdtoverlay")
    except ValueError as error:
        sys.exit(str(error))


if __name__ == "__main__":
    main()
