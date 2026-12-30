"""Keep a redacted POCO Wi-Fi timeline from overlapping Effector rings on one boot."""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
import time

from effector_update import Client, require


LINE = re.compile(rb"\[ *(\d+)\.(\d{3})\] (.*)")
SOURCE = re.compile(rb"([a-z_]+)\(\d+\) \[([A-Z_]+)\] (.*)")
LINK = re.compile(rb"effector\([0-9]+\) EFFECTOR: LINK (Send|Receive) (Deadline|Stopped|TlsTimeout|Tls|Ipc)")
TCP = re.compile(rb"CARD 2 IN THE LAST MINUTE: ([0-9]{1,20}) TCP SEGMENTS SENT AGAIN, AFTER "
                 rb"([0-9]{1,20}) MS WITH NOTHING SENT")
RADIO = re.compile(rb"W8: MINUTE ([0-9]{1,20}) TX OK ([0-9]{1,10}) NO ACK ([0-9]{1,10}) BUSY ([0-9]{1,10}) "
                   rb"OTHER ([0-9]{1,10}) LOST REPLIES ([0-9]{1,10}) POSTED ([0-9]{1,10}) DROP ([0-9]{1,10}) "
                   rb"POSTPONE ([0-9]{1,10})")
MINUTE = re.compile(rb"CARD 2 IN THE LAST MINUTE: (\d+) FRAMES TAKEN, (\d+) REFUSED OR UNANSWERED, (\d+) VISITS PASSED OVER .*")
SENDS = (rb"(?P<taken>[0-9]{1,20}) FRAMES TAKEN, (?P<refused>[0-9]{1,20}) REFUSED, "
         rb"(?P<unanswered>[0-9]{1,20}) UNANSWERED, (?P<down>[0-9]{1,20}) WITH THE LINK DOWN")
CARD_MINUTE = re.compile(rb"CARD 2 IN THE LAST MINUTE: " + SENDS + rb", (?P<skipped>[0-9]{1,20}) VISITS PASSED OVER .*")
LEASE = re.compile(rb"CARD 2 LEASE OF (?:[0-9]{1,3}\.){3}[0-9]{1,3} ENDED AFTER (?P<seconds>[0-9]{1,20}) S, "
                   rb"ITS LINK (?P<link>UP|DOWN): NOT RENEWED, OR TAKEN BACK; SINCE IT BEGAN " + SENDS)
OWNERS = {b"WCN_WIFI": b"wcn_wifi", b"NETSTACK": b"netstack", b"WLAN": b"wlan", b"USB_NET": b"usb_serial", b"INIT": b"init"}
MARKERS = {
    b"INIT": [(b"WCN STOPPED (REASON ", "radio-stopped"),
              (b"THE EFFECTOR AGENT: no-network", "agent-no-network"),
              (b"THE EFFECTOR AGENT: accepted", "agent-accepted")],
    b"WCN_WIFI": [(b"W8: PEER AND BOTH KEYS CONFIRMED", "peer-up"),
                  (b"W8: SESSION STOPPED DURING ", "session-stopped"),
                  (b"W8: LINK DOWN", "peer-down"), (b"W8: AUTHENTICATION", "auth-start")],
    b"WLAN": [(b"LINK UP:", "station-up"), (b"LINK DOWN:", "station-down"),
              (b"THE RADIO HAS NOT ANSWERED ", "radio-silent")],
    b"USB_NET": [(b"LINK true ", "usb-up"), (b"LINK false ", "usb-down")],
    b"NETSTACK": [(b"CARD 2 LINK UP", "card-up"), (b"CARD 2 LINK DOWN", "card-down")],
}


def classify(body):
    link = LINK.fullmatch(body)
    if link:
        return dict(event="effector-failure", direction=link[1].decode().lower(), cause=link[2].decode())
    msg = SOURCE.fullmatch(body)
    if not msg or OWNERS.get(msg[2]) != msg[1]:
        return
    tag, text = msg[2], msg[3]
    if tag == b"NETSTACK":
        repeat = TCP.fullmatch(text)
        if repeat:
            return dict(event="card2-tcp-repeat", segments=int(repeat[1]), idle_ms=int(repeat[2]))
        match = CARD_MINUTE.fullmatch(text) or LEASE.fullmatch(text)
        if match:
            counts = {k: int(match[k]) for k in ("taken", "refused", "unanswered", "down")}
            if match.re is LEASE:
                return dict(event="card2-lease-ended", seconds=int(match["seconds"]), link_up=match["link"] == b"UP", **counts)
            return dict(event="card2-minute", skipped=int(match["skipped"]), **counts)
        match = MINUTE.fullmatch(text)
        if match:
            return dict(event="card2-minute", taken=int(match[1]), refused_or_unanswered=int(match[2]), skipped=int(match[3]))
        if text.startswith(b"DHCP ") and text.endswith(b" ON CARD 2"):
            return dict(event="card2-dhcp")
        if text.startswith(b"DEFAULT ROUTE: "):
            route = text.removeprefix(b"DEFAULT ROUTE: ")
            return dict(event="default", card={b"CARD 0": "usb", b"CARD 2": "wifi", b"NONE": "none"}.get(route, "other"))
    if tag == b"WCN_WIFI":
        radio = RADIO.fullmatch(text)
        if radio:
            fields = ("minute", "ack", "no_ack", "busy", "other", "lost_replies", "posted", "dropped", "postponed")
            return dict(event="wcn-minute", **dict(zip(fields, map(int, radio.groups()))))
        if text.endswith(b"RESET REQUIRED"):
            return dict(event="radio-reset-required")
        if text.startswith(b"W8: DATA NO ACK "):
            match = re.fullmatch(rb"W8: DATA NO ACK (\d+) OF (\d+)", text)
            if match:
                return dict(event="tx", unacked=int(match[1]), completed=int(match[2]))
    for prefix, name in MARKERS[tag]:
        if text.startswith(prefix):
            return dict(event=name)


class Timeline:
    def __init__(self):
        self.previous = []

    def add(self, raw):
        rows = []
        for line in raw.splitlines():
            match = LINE.fullmatch(line)
            require(match, "malformed log row")
            ms = int(match[1]) * 1000 + int(match[2])
            require(not rows or ms >= rows[-1][0], "ring clock moved backwards")
            rows.append((ms, hashlib.sha256(line).digest(), classify(match[3])))
        require(rows, "empty ring")
        # Exact suffix to prefix matching retains separate events at the same millisecond.
        prev = self.previous
        shared = 0
        for n in range(min(len(rows), len(prev)), 0, -1):
            if rows[n - 1] == prev[-1] and rows[:n] == prev[-n:]:
                shared = n
                break
        if prev:
            require(rows[-1][0] >= prev[-1][0], "older ring or boot changed")
            require(shared or rows[0][0] > prev[-1][0], "ambiguous overlap, check boot and ring order")
        result = dict(sha256=hashlib.sha256(raw).hexdigest(), first_ms=rows[0][0], last_ms=rows[-1][0],
                      gap=bool(prev and not shared), overlap=shared,
                      events=[dict(ms=t, **event) for t, _, event in rows[shared:] if event])
        # Count only newly covered failures, even when the first ring has rolled out.
        counts = Counter(e["direction"] for e in result["events"] if e["event"] == "effector-failure")
        result["effector_failures"] = dict(send=counts["send"], receive=counts["receive"])
        self.previous = rows
        return result


def observe(client, count, interval, save, sleep=time.sleep):
    timeline = Timeline()
    boot = client.ready()
    require(isinstance(boot, str) and re.fullmatch(r"mind-boot-[1-9][0-9]*", boot), "no persistent boot ID")
    for i in range(count):
        if i:
            sleep(interval)
            require(client.ready() == boot, "boot changed before collection")
        raw = client.ring()
        require(client.ready() == boot, "boot changed during collection")
        ids = re.findall(rb"^\[ *[0-9]+\.[0-9]+\] effector\([0-9]+\) EFFECTOR: BOOT ID (\S+)", raw, re.M)
        require(all(b == boot.encode() for b in ids), "conflicting boot evidence")
        save(timeline.add(raw))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--key", required=True, type=Path)
    parser.add_argument("--agent", required=True)
    parser.add_argument("--count", type=int, default=1)
    parser.add_argument("--interval", type=int, default=900, help="seconds between completed collections")
    args = parser.parse_args()
    require(1 <= args.count <= 128 and args.interval >= 60, "expected 1..128 samples at least a minute apart")
    os.umask(0o077)
    with args.output.open("x") as out:
        def save(record):
            out.write(json.dumps(record) + "\n")
            out.flush()
            os.fsync(out.fileno())
        observe(Client(args.key, args.agent), args.count, args.interval, save)


if __name__ == "__main__":
    main()
