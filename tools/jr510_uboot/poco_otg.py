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


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    sub = cli.add_subparsers(dest="mode", required=True)
    board = sub.add_parser("board", help="merge the owner's RGFRUXM overlays with device-tree-compiler")
    board.add_argument("images", type=Path)
    board.add_argument("indices", help="androidboot.dtbo_idx value only")
    sub.add_parser("monitor", help="check a tagged 60 s passive trace").add_argument("trace", type=Path)
    args = cli.parse_args()
    try:
        if args.mode == "board":
            print(inspect(args.images, args.indices))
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
