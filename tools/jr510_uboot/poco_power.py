"""Check a private POCO power comparison from an independent receiver. No radio or driver access."""
import argparse
from datetime import date
import json
from pathlib import Path
import re
from statistics import median
import sys


def fields(pairs):
    data = dict(pairs)
    if len(data) != len(pairs):
        raise ValueError("duplicate field")
    return data


def exact(record, keys):
    if not isinstance(record, dict) or set(record) != set(keys.split()):
        raise ValueError("missing or extra fields")


def number(value, low, high):
    if type(value) is not int or not low <= value <= high:
        raise ValueError("unexpected measurement or unit")
    return value


def compare(raw, expected_fw, expected_board):
    """Require two complete series on the same bench, each with its own cap observations."""
    if len(raw) > 16384:
        raise ValueError("record too large")
    data = json.loads(raw, object_pairs_hook=fields)
    exact(data, "date firmware board receiver distance_cm country mhz samples")
    for key in ("firmware", "board", "receiver"):
        if not isinstance(data[key], str) or not re.fullmatch(r"[a-zA-Z0-9._-]{1,80}", data[key]):
            raise ValueError("use a local label, no network addresses")
    if data["firmware"] != expected_fw or data["board"] != expected_board:
        raise ValueError("measurement belongs to another firmware or board")
    if not isinstance(data["date"], str) or not re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2}", data["date"]):
        raise ValueError("expected YYYY-MM-DD")
    date.fromisoformat(data["date"])
    number(data["distance_cm"], 1, 100000)
    if data["country"] != "UZ":
        raise ValueError("unexpected country")
    number(data["mhz"], 2447, 2447)
    series = data["samples"]
    exact(series, "5 2")
    readings = []
    for cap in (5, 2):
        item = series[str(cap)]
        if isinstance(item, dict) and "vdev_half_dbm" in item:
            raise ValueError("obsolete vdev_half_dbm record, use the observed whole-dBm VDEV setting")
        exact(item, "pdev_half_dbm vdev_dbm start_dbm stats_half_dbm rssi_dbm")
        for key in ("pdev_half_dbm", "stats_half_dbm"):
            number(item[key], 2 * cap, 2 * cap)
        number(item["vdev_dbm"], cap, cap)
        number(item["start_dbm"], cap, cap)
        values = item["rssi_dbm"]
        if not isinstance(values, list) or len(values) != 50:
            raise ValueError("need 50 independent readings per cap")
        readings.append(median(number(rssi, -126, -1) for rssi in values))
    high, low = readings
    return high, low, 1.5 <= high - low <= 4.5


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("record", type=Path)
    parser.add_argument("--firmware", required=True)
    parser.add_argument("--board", required=True)
    args = parser.parse_args()
    with args.record.open("rb") as stream:
        high, low, within = compare(stream.read(16385), args.firmware, args.board)
    print(f"Median at 5 dBm {high:g} dBm, at 2 dBm {low:g} dBm, drop {high-low:g} dB")
    print("Within tolerance" if within else "Outside tolerance")
    print("Comparison only. No transmission or association authorised.")
    return 0 if within else 1


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, RecursionError) as error:
        print(f"Comparison refused: {error}", file=sys.stderr)
        sys.exit(2)
