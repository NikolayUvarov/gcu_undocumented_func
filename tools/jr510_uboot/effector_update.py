"""POCO C40 test bench: verify a signed slot bundle and follow one Effector operation across reboot."""
import argparse
import hashlib
import io
import ipaddress
import json
import os
from pathlib import Path
import re
import stat
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
import release

MAX = 64 << 20
API = "https://hesere.uz/effector/api/v1/"
FINAL = {"completed", "failed", "expired", "cancelled", "canceled", "timeout", "timed_out", "denied"}


def require(ok, why):
    if not ok:
        raise ValueError(why)


def verify(raw, version, via=None):
    require(0 < len(raw) <= MAX and version > 0, "invalid release size or version")
    prefix = f"releases/{version}/aarch64/"
    with tempfile.TemporaryDirectory() as temp, zipfile.ZipFile(io.BytesIO(raw)) as z:
        root = Path(temp)
        store = root / "store"
        names = z.namelist()
        require(len(set(names)) == len(names) <= 2048, "unexpected ZIP directory")
        allowed = {"keys/current", "channels/stable", "timestamps/stable", prefix+"MANIFEST", prefix+"MANIFEST.SIG"}
        for info in z.infolist():
            name = info.filename
            require(info.compress_type == zipfile.ZIP_STORED and info.file_size == info.compress_size
                    and (name in allowed or re.fullmatch(r"keys/[1-9][0-9]*|blobs/[a-f0-9]{64}", name)),
                    "unexpected entry in ARM64 bundle")
            dest = store / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(z.read(info))
        why = release.check(store)
        require(not why, why)
        manifest = (store / prefix / "MANIFEST").read_bytes()
        require(release.sm.manifest_version(manifest) == version and release.manifest_commit(manifest),
                "missing source or wrong signed version")
        files = {name: digest for name, _, digest in release.manifest_files(manifest)}
        required = {"EFI/BOOT/BOOTAA64.EFI", "kernel.elf", "init.elf", "updater.elf", "usb_serial.elf",
                    "netstack.elf", "effector.elf", "effector_gw.elf"}
        require(required <= files.keys(), "missing slot, USB or Effector service")
        init = (store / "blobs" / files["init.elf"]).read_bytes()
        require(b"usb-net" in init, "missing POCO USB networking")
        if via == "wifi":
            require({"wlan.elf", "wcn_wifi.elf"} <= files.keys() and b"station24" in init and b"passive24" not in init,
                    "wireless trial requires the station profile and USB recovery")
            radio = (store / "blobs" / files["wcn_wifi.elf"]).read_bytes()
            require(b"W8: PEER AND BOTH KEYS CONFIRMED" in radio and b"W8: OFDM6" not in radio,
                    "wireless trial requires a station driver without the power probe")
        canonical = root / "canonical.zip"
        release.bundle(store, canonical, arches=["aarch64"])
        require(canonical.read_bytes() == raw, "expected exactly scripts/release.py bundle for aarch64")
        return hashlib.sha256(manifest).hexdigest()[:16]


def check_boot(log, slot, version, digest, previous):
    require(re.search(rb"\[INIT\] LAUNCH: MANIFEST "+digest.encode()+rb" .* VERIFIED, .*; SLOT "+slot.encode()+rb"\b", log),
            "new boot manifest absent")
    require(f"[UPDATER] SLOT {slot} ON TRIAL, VERSION {version};".encode() in log, "trial boot absent")
    record = rb"\[UPDATER\] RECORD MIND/BOOT[01] SEQUENCE [0-9]+: SLOT " + slot.encode()
    require(re.search(record + b", FALLBACK " + previous.encode() + b", 0 TRIES, CONFIRMED,", log),
            "on-disk confirmation and fallback missing")
    require(b"[INIT] TRIAL BOOT CONFIRMED: THE EFFECTOR SERVER ACCEPTED" in log, "heartbeat missing")


def card_unavailable(event, index):
    return event.startswith(b"EVERY CARD OUT OF USE ") or any(
        event.startswith(b"CARD " + index + b" " + reason) for reason in
        (b"LINK DOWN", b"LINK STILL DOWN", b"OUT OF USE", b"IN USE AGAIN",
         b"HAS NO LEASE", b"LEASE OF ", b"LINK UP, OUT OF USE"))


ROUTE_LINE = re.compile(rb"\[ *([0-9]+)\.([0-9]+)\] ([a-z_]+)\(([0-9]+)\) \[([A-Z_]+)\] (.*)")
ROUTE_OWNER = {b"USB_NET": b"usb_serial", b"NETSTACK": b"netstack", b"WCN_WIFI": b"wcn_wifi",
               b"WLAN": b"wlan", b"INIT": b"init"}
USB_MINUTE = re.compile(
    rb"CARD 0 IN THE LAST MINUTE: 0 FRAMES TAKEN, 0 REFUSED, 0 UNANSWERED, [1-9][0-9]{0,19} WITH THE LINK DOWN, "
    rb"[0-9]+ VISITS PASSED OVER \([0-9]+ MS IN [0-9]+ S\), [0-9]+ MS CARD IPC, [0-9]+ MS INTERFACE")


def initial_usb_down(log):
    """JR510 logs USB transitions. Require independent evidence for a boot that had none."""
    pids = {b"init": b"1"}
    launched = off = gadget = ready = False
    last = minute = 0
    for line in log.splitlines():
        msg = ROUTE_LINE.fullmatch(line)
        if not msg or msg[5] not in ROUTE_OWNER:
            if b"[USB_NET]" in line or b"[NETSTACK] CARD 0" in line:
                return False
            continue
        if len(msg[1]) > 12 or len(msg[2]) > 3:
            return False
        now = int(msg[1]) * 1000 + int(msg[2].ljust(3, b"0"))
        owner, pid, tag, event = msg[3], msg[4], msg[5], msg[6]
        if now < last or ROUTE_OWNER[tag] != owner or pids.get(owner) != pid:
            return False
        last = now
        if tag == b"INIT":
            if event.startswith(b"LAUNCH: MANIFEST "):
                if launched or not re.fullmatch(rb"LAUNCH: MANIFEST [0-9a-f]{16} .* VERIFIED, .*; SLOT [AB]( ON TRIAL)?", event):
                    return False
                launched = True
            elif event.startswith(b"JR510 DWC2 NODE "):
                if off or not launched or not re.fullmatch(rb"JR510 DWC2 NODE [0-9]+ FOR USB ETHERNET, LINK OFF", event):
                    return False
                off = True
            elif re.search(rb"\b(usb_serial|netstack|wcn_wifi|wlan)\b", event):
                start = re.fullmatch(rb"STARTED (usb_serial|netstack|wcn_wifi|wlan) PID=([1-9][0-9]*)", event)
                if not off or not start or start[1] in pids or start[2] in pids.values():
                    return False
                pids[start[1]] = start[2]
            elif event.startswith(b"TRIAL BOOT CONFIRMED:") and not ready:
                return False
        elif tag == b"USB_NET":
            if gadget or event != b"JR510 ACM ETHERNET V1":
                return False
            gadget = True
        elif tag == b"NETSTACK":
            if event == b"CARD 0 READY, WAITING FOR DHCP":
                if ready or not gadget or now >= 60_000:
                    return False
                ready = True
            elif event.startswith(b"CARD 0 IN THE LAST MINUTE:"):
                if not ready or now // 60_000 != minute + 1 or not USB_MINUTE.fullmatch(event):
                    return False
                minute += 1
            elif event.startswith(b"CARD 0 ") or event.endswith(b" ON CARD 0"):
                return False
            elif event.startswith(b"DEFAULT ROUTE: ") and (not ready or event != b"DEFAULT ROUTE: CARD 2"):
                return False
    return minute > 0 and minute == last // 60_000


def check_route(log, via, trial=False):
    if via is None:
        return
    require(via in ("usb", "wifi"), "unknown POCO route")
    expected = b"CARD 2" if via == "wifi" else b"CARD 0"
    route = usb = None
    radio = leased = wired = accepted = False

    def selected():
        if not wired or route != expected:
            return False
        return usb == b"true" if via == "usb" else usb == b"false" and radio and leased

    steady = via == "wifi" and b"[USB_NET] LINK " not in log and initial_usb_down(log)
    for line in log.splitlines():
        msg = ROUTE_LINE.fullmatch(line)
        if not msg or ROUTE_OWNER.get(msg[5]) != msg[3]:
            continue
        source, event = msg[5], msg[6]
        if source == b"USB_NET":
            if event == b"JR510 ACM ETHERNET V1":
                wired, usb, route = True, b"false" if steady else None, None
            elif event.startswith(b"LINK "):
                link = re.fullmatch(rb"LINK (true|false) TX=\d+ RX=\d+ DROP=\d+", event)
                require(link, "malformed USB link observation")
                usb, route = link[1], None
        elif source == b"NETSTACK":
            if event.startswith(b"DEFAULT ROUTE: "):
                route = event.split(b": ", 1)[1]
            if card_unavailable(event, b"0"):
                if route == b"CARD 0":
                    route = None
                if usb == b"true" and event.startswith(b"CARD 0 LINK "):
                    usb = None
            if card_unavailable(event, b"2"):
                leased = False
                if route == b"CARD 2":
                    route = None
                if event.startswith((b"CARD 2 LINK DOWN", b"CARD 2 LINK STILL DOWN")):
                    radio = False
            elif event.startswith(b"DHCP ") and event.endswith(b" ON CARD 2"):
                lease = re.fullmatch(rb"DHCP ([0-9.]+/[0-9]+) GATEWAY ([0-9.]+) DNS [0-9.]+ ON CARD 2", event)
                leased = bool(radio and lease and int(ipaddress.IPv4Interface(lease[1].decode()).ip)
                              and int(ipaddress.IPv4Address(lease[2].decode())))
        elif source == b"WCN_WIFI":
            if event == b"W8: PEER AND BOTH KEYS CONFIRMED":
                radio, leased = True, False
            elif event.startswith((b"W8: JOIN FAILED", b"W8: WLANFM ", b"W8: SESSION STOPPED",
                                   b"W8: LINK DOWN", b"W8: MODEM ENDED", b"W8: NO RANDOM INPUT",
                                   b"W8: AUTHENTICATION")) or event.endswith(b"RESET REQUIRED"):
                radio = leased = False
        elif source == b"WLAN" and event.startswith((b"LINK DOWN:", b"THE RADIO HAS NOT ANSWERED ")):
            radio = leased = False
        elif source == b"INIT" and event.startswith(b"WCN STOPPED (REASON "):
            radio = leased = False
        elif source == b"INIT" and trial and event.startswith(b"TRIAL BOOT CONFIRMED: THE EFFECTOR SERVER ACCEPTED"):
            require(selected(), "requested route missing at trial heartbeat")
            accepted = True
        if trial and via == "wifi":
            require(usb != b"true" and route in (None, b"NONE", expected), "mixed paths in wireless trial")
        if route == b"CARD 2" and not (radio and leased):
            route = None
        if route == b"CARD 0" and usb != b"true":
            route = None
    require(not trial or accepted, "no trial heartbeat")
    require(selected(), f"missing or stale {via} link, lease or route evidence")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        raise ValueError("refusing API redirect")


class PhoneNotReady(ValueError):
    """An idle phone has no fresh heartbeat or is not ready for operations."""


class RingFailure(ValueError):
    """The agent refused or could not save the requested ring."""


class UpdateFailure(ValueError):
    """A matching update failed on the agent before confirmation."""


def journal_step(result):
    if not isinstance(result, dict) or result.get("error") != "journal" or result.get("exit_code") != 1:
        return None
    line = result.get("stdout")
    if not isinstance(line, str) or not line.startswith("unhealthy:"):
        return None
    # Never echo arbitrary text from the remote health response.
    failure = re.search(r"the agent's journal cannot be written \((OPEN|HEADER|WRITE|FLUSH|STARTUP MAINTENANCE|REWRITE|RECOVERY): ", line)
    if not failure:
        return "unknown step"
    detail = line[failure.end():]
    step = re.match(r"Replace\((ReadOld|OpenNew|WriteNew|WriteEmpty|ShortWrite|FlushNew|ReadNew|CheckNew|RemoveOld|Promote|ReadFinal|CheckFinal), ", detail)
    if step:
        cause = re.match(r"(Io|NotFound|Conflict)\)\)(?:$|:)", detail[step.end():])
        return failure[1] + "/" + step[1] + ("/" + cause[1] if cause else "")
    if failure[1] == "RECOVERY":
        cause = re.match(r"(Io|Bounds|Journal\(Conflict\))\)(?:$|:)", detail)
        if cause:
            return "RECOVERY/" + cause[1]
    return failure[1]


class Client:
    def __init__(self, key_file, agent):
        with key_file.open("rb") as f:
            meta = os.fstat(f.fileno())
            require(stat.S_ISREG(meta.st_mode) and stat.S_IMODE(meta.st_mode) == 0o600
                    and meta.st_uid == os.getuid(), "expected your private API key file (0600)")
            self.key = f.read(1024).strip()
        require(re.fullmatch(rb"[!-~]{16,512}", self.key), "invalid API key file")
        self.agent = agent
        self.submission = None
        self.last_ring_id = None
        self.open = urllib.request.build_opener(NoRedirect).open

    def call(self, path, body=None, binary=False):
        headers = {"X-API-Key": self.key}
        if isinstance(body, dict):
            headers["Content-Type"] = "application/json"
            body = json.dumps(body).encode()
        elif body is not None:
            headers["Content-Type"] = "application/zip"
        req = urllib.request.Request(API + path, data=body, headers=headers)
        with self.open(req, timeout=180 if isinstance(body, bytes) and len(body) > 65536 else 20) as r:
            data = r.read(MAX + 1)
        require(len(data) <= MAX, "response too large")
        return data if binary else json.loads(data)

    def ready(self):
        peers = [p for p in self.call("endpoints")["endpoints"] if p["id"] == self.agent]
        require(len(peers) == 1 and peers[0]["platform"] == "mindcore"
                and "poco" in peers[0]["hostname"].lower(), "expected one enrolled MIND POCO")
        peer = peers[0]
        require(peer["busy"] is False, "phone busy")
        if not (peer["online"] and peer["operations_ready"]):
            raise PhoneNotReady("phone offline or not ready")
        query = urllib.parse.urlencode({"agent_id": self.agent, "status": "active"})
        require(self.call("operations?" + query)["total"] == 0, "another operation is active")
        return peer.get("boot_id")

    def wait(self, op, kind, seconds):
        require(op["agent_id"] == self.agent and op["kind"] == kind, "operation mismatch")
        until = time.monotonic() + seconds
        path = "operations?" + urllib.parse.urlencode({"id": op["id"]})
        while time.monotonic() < until:
            item = self.call(path)
            require((item["id"], item["agent_id"], item["kind"]) == (op["id"], self.agent, kind), "poll mismatch")
            if item["status"] in FINAL:
                if kind == "health_check" and item["status"] == "failed":
                    return item
                if kind in ("collect_logs", "update_agent") and item["status"] == "failed":
                    result = item.get("result")
                    if isinstance(result, dict) and result.get("error") in ("io", "journal"):
                        if kind == "collect_logs":
                            raise RingFailure("ring collection failed: " + result["error"])
                        expected = op["parameters"]
                        bind(item, self.agent, expected["version"], expected["size"], expected["sha256"])
                        raise UpdateFailure("update_agent failed: " + result["error"])
                require(item["status"] == "completed", f"{kind} ended with {item['status']}")
                return item
            time.sleep(4)
        raise TimeoutError(f"{kind} still pending")

    def diagnose_journal(self, boot):
        if not boot or self.ready() != boot:
            return None
        op = self.call("operations", dict(agent_id=self.agent, kind="health_check", program_name="MIND Core",
                       timeout_seconds=45, queue_ttl_seconds=40, reason="801-EFF-0048 POCO journal check after failure",
                       idempotency_key=uuid.uuid4().hex))
        item = self.wait(op, "health_check", 100)
        if self.ready() == boot and item["status"] == "failed":
            return journal_step(item.get("result"))
        return None

    def ring(self):
        self.last_ring_id = None
        op = self.call("operations", dict(agent_id=self.agent, kind="collect_logs", name="ring",
                       program_name="MIND Core", timeout_seconds=120, queue_ttl_seconds=60,
                       reason="100005-MOB-0081 check POCO boot record", idempotency_key=uuid.uuid4().hex))
        data = self.ring_bytes(self.wait(op, "collect_logs", 200), op["id"])
        self.last_ring_id = op["id"]
        return data

    def ring_bytes(self, op, operation):
        require((op["id"], op["agent_id"], op["kind"], op["status"], op["parameters"]["path"])
                == (operation, self.agent, "collect_logs", "completed", "ring"), "wrong ring operation")
        result = op["result"]
        art = result["artifact"]
        require(result["exit_code"] == 0 and result["truncated"] is False
                and (art["agent_id"], art["operation_id"], art["name"]) == (self.agent, operation, "ring.log")
                and 0 < art["size"] <= MAX, "missing or incomplete ring")
        data = self.call("artifacts/" + urllib.parse.quote(art["id"], safe=""), binary=True)
        require(len(data) == art["size"] and hashlib.sha256(data).hexdigest() == art["sha256"], "ring bytes differ")
        return data


def current(log, version):
    require(b"[INIT] REMOTE UPDATE ON" in log and b"[INIT] JR510" in log, "need an enrolled JR510 with remote-update on")
    match = re.search(rb"\[UPDATER\] SLOT ([AB])( ON TRIAL)?, VERSION ([0-9]+); THE NEWER RECORD: SLOT ([AB]) (NOT )?CONFIRMED,", log)
    require(match and match[1] == match[4] and int(match[3]) < version, "wrong active slot or non-increasing version")
    slot = match[1].decode()
    if match[2] or match[5]:
        require(f"[UPDATER] SLOT {slot} CONFIRMED ON THE DISK:".encode() in log, "running trial still undecided")
    return slot


def bind(op, agent, version, size, digest):
    fields = op["parameters"]
    require(op["agent_id"] == agent and op["kind"] == "update_agent" and
            (fields["version"], fields["size"], fields["sha256"]) == (version, size, digest),
            "operation for another target or bundle")


def check_usb_continuity(early, live, boot, slot, version):
    """After ring rollover reuse only the boot facts, never the old route."""
    require(isinstance(boot, str) and re.fullmatch(r"mind-boot-[1-9][0-9]*", boot), "no persistent boot ID")
    for log in (early, live):
        ids = re.findall(rb"^\[ *[0-9]+\.[0-9]+\] effector\([0-9]+\) EFFECTOR: BOOT ID (\S+) \(NATIVE CONTRACT 1\.6\)$", log, re.M)
        require(set(ids) == {boot.encode()}, "inconsistent ring boot ID")
    events = rb"^\[ *[0-9]+\.[0-9]+\] "
    trusted = b"\n".join(line for line in early.splitlines() if re.match(
        events + rb"(?:init\(1\) \[INIT\]|updater\([0-9]+\) \[UPDATER\]) ", line))
    slots = re.findall(events + rb"updater\([0-9]+\) \[UPDATER\] SLOT ([AB]) ON TRIAL, VERSION (\d+);", trusted, re.M)
    require(slots == [(slot.encode(), str(version - 1).encode())] and current(trusted, version) == slot,
            "unexpected source slot")
    launch = re.findall(events + rb"init\(1\) \[INIT\] LAUNCH: MANIFEST ([a-f0-9]{16}) .* VERIFIED, .*; SLOT ([AB]) ON TRIAL$", trusted, re.M)
    require(len(launch) == 1 and launch[0][1] == slot.encode(), "source manifest missing")
    check_boot(trusted, slot, version - 1, launch[0][0].decode(), {"A": "B", "B": "A"}[slot])
    ports = re.findall(events + rb"usb_serial\(([0-9]+)\) \[USB_NET\] JR510 ACM ETHERNET V1$", early, re.M)
    require(len(ports) == 1, "missing or ambiguous USB service")
    require(not re.search(events + rb"(?:init\(1\) \[INIT\] (?:JR510 NODES|LAUNCH: MANIFEST|REMOTE UPDATE)|updater\([0-9]+\) \[UPDATER\] (?:SLOT|RECORD))", live, re.M),
            "live boot or slot record present, inspect it directly")
    previous = -1
    linked = routed = False
    for line in live.splitlines():
        entry = re.fullmatch(rb"\[ *([0-9]+)\.([0-9]{3})\] (.*)", line)
        require(entry, "malformed live ring")
        stamp = int(entry[1]) * 1000 + int(entry[2])
        require(stamp >= previous, "live clock went backwards")
        previous = stamp
        usb = re.fullmatch(rb"usb_serial\(([0-9]+)\) \[USB_NET\] (.*)", entry[3])
        if usb:
            require(usb[1] == ports[0] and usb[2] != b"JR510 ACM ETHERNET V1", "USB service changed")
            if usb[2].startswith(b"LINK "):
                linked = bool(re.fullmatch(rb"LINK true TX=\d+ RX=\d+ DROP=\d+", usb[2]))
                routed = False
        route = re.fullmatch(rb"netstack\([0-9]+\) \[NETSTACK\] (.*)", entry[3])
        if route and route[1].startswith(b"DEFAULT ROUTE: "):
            routed = linked and route[1] == b"DEFAULT ROUTE: CARD 0"
        if route and card_unavailable(route[1], b"0"):
            routed = False
            if route[1].startswith(b"CARD 0 LINK "):
                linked = False
    end = re.fullmatch(rb"\[ *([0-9]+)\.([0-9]{3})\] .*", early.splitlines()[-1])
    require(end and previous > int(end[1]) * 1000 + int(end[2]), "no advance since boot evidence")
    require(linked and routed, "no renewed live USB link and route, restore the USB relay and collect a fresh ring")


def diagnose(client, boot, failure):
    try:
        step = client.diagnose_journal(boot)
    except (ValueError, OSError, KeyError, TypeError):
        raise type(failure)(f"{failure}, health check unavailable") from None
    if step:
        raise type(failure)(f"{failure}, agent journal not writable at {step}") from None
    raise failure


def source_ring(client, boot):
    try:
        return client.ring()
    except RingFailure as failure:
        diagnose(client, boot, failure)


def check_timestamp(raw, *rings):
    # The handset can remember a newer counter than this boot log shows.
    pattern = (rb"^\[ *[0-9]+\.[0-9]+\] updater\([0-9]+\) \[UPDATER\] TIMESTAMP VERSION ([0-9]{1,20}) "
               rb"OF CHANNEL stable FROM system/updater/timestamp, TAKEN BEFORE$")
    held = max((int(v) for log in rings for v in re.findall(pattern, log, re.M)), default=0)
    if not held or raw is None:
        return
    with zipfile.ZipFile(io.BytesIO(raw)) as bundle:
        signed, why = release.split_signed(bundle.read("timestamps/stable"))
        require(signed, why)
        stamp, why = release.timestamp_from(signed[0], "stable")
        require(stamp, why)
    require(stamp["version"] >= held,
            f"stable timestamp {stamp['version']} below handset {held}, publish from the previous signed timestamp")


def check_source(client, boot, version, slot, via, boot_ring, raw=None):
    if boot_ring is not None:
        require(via == "usb" and boot_ring, "a saved boot ring requires USB")
        item = client.call("operations?" + urllib.parse.urlencode({"id": boot_ring}))
        early = client.ring_bytes(item, boot_ring)
        live = source_ring(client, boot)
        check_usb_continuity(early, live, boot, slot, version)
        check_timestamp(raw, early, live)
    else:
        before = source_ring(client, boot)
        if via == "usb" and b"[INIT] LAUNCH: MANIFEST" not in before and b"[INIT] JR510" not in before:
            raise ValueError("initial slot messages missing, supply --boot-ring from this confirmed boot")
        check_route(before, via)
        require(current(before, version) == slot, "the phone no longer runs the expected slot")
        check_timestamp(raw, before)
    if via is not None:
        require(client.ready() == boot, "boot changed while reading logs")


def preflight(client, version, slot, via, boot_ring=None, raw=None):
    boot = client.ready()
    if via is not None:
        require(isinstance(boot, str) and boot, "no boot ID for the requested route")
    check_source(client, boot, version, slot, via, boot_ring, raw)
    return boot


def after_upload(client, boot, version, slot, via, boot_ring=None, raw=None):
    # A long upload can span a missed radio heartbeat. Only retry the read.
    until = time.monotonic() + 75
    delayed = False
    while True:
        try:
            observed = client.ready()
        except PhoneNotReady:
            if via != "wifi" or not isinstance(boot, str) or not boot or time.monotonic() + 3 >= until:
                raise
            delayed = True
            time.sleep(3)
            continue
        require(observed == boot, "boot changed during upload")
        break
    if delayed:
        require(time.monotonic() < until, "phone readiness timeout")
    if via is not None:
        check_source(client, boot, version, slot, via, boot_ring, raw)


def submit(client, raw, version, slot, digest, via=None, boot_ring=None):
    client.submission = None
    boot = preflight(client, version, slot, via, boot_ring, raw)
    query = urllib.parse.urlencode({"name": f"mind-poco-c40-{version}.zip", "sha256": digest})
    # Effector already subtracts its reserve, outstanding writes and per-file overhead.
    space = client.call("artifacts?limit=1")
    available = space.get("available_bytes") if isinstance(space, dict) else None
    require(type(available) is int and available >= 0, "missing or invalid Effector available_bytes")
    require(available >= len(raw),
            f"insufficient Effector storage: need {len(raw)} bytes, {available} available")
    try:
        art = client.call("files?" + query, raw)
    except urllib.error.HTTPError as error:
        if error.code != 507:
            raise
        error.close()
        raise ValueError("Effector refused the upload (HTTP 507), check available storage again") from None
    require(art["size"] == len(raw) and art["sha256"] == digest and not art["metadata"]["truncated"],
            "uploaded bytes differ")
    after_upload(client, boot, version, slot, via, boot_ring, raw)
    job = dict(agent_id=client.agent, kind="update_agent", artifact_id=art["id"], version=version,
               queue_ttl_seconds=90, timeout_seconds=2000, reason="100005-MOB-0081 POCO signed slot update",
               idempotency_key="poco-" + hashlib.sha256((client.agent + ":" + digest).encode()).hexdigest())
    op = client.call("operations", job)
    # A resumed or already terminal operation has no trustworthy source boot here.
    if isinstance(boot, str) and boot and isinstance(op, dict) and op.get("status") == "queued":
        client.submission = (op["id"], boot)
    return op


def confirm(client, op, version, previous, digest, manifest, size, via=None):
    slot = {"A": "B", "B": "A"}[previous]
    bind(op, client.agent, version, size, digest)
    print(f"Following {op['id']} (resume with --resume {op['id']})", flush=True)
    submission = getattr(client, "submission", None)
    client.submission = None
    try:
        done = client.wait(op, "update_agent", 2160)
    except UpdateFailure as failure:
        if submission and submission[0] == op["id"]:
            diagnose(client, submission[1], failure)
        raise
    bind(done, client.agent, version, size, digest)
    result = done["result"]
    require(result["exit_code"] == 0 and result["stdout"].strip() == f"updated {version}, slot {slot} confirmed",
            "server did not acknowledge the requested slot")
    after = client.ring()
    check_boot(after, slot, version, manifest, previous)
    check_route(after, via, trial=True)
    print(f"Confirmed {version} in {slot}, fallback {previous}, manifest {manifest}")
    receipt = client.last_ring_id
    if isinstance(receipt, str) and re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]{0,127}", receipt):
        print(f"Confirmed boot ring operation: {receipt}", flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("bundle", type=Path, nargs="?")
    p.add_argument("--version", required=True, type=int)
    p.add_argument("--agent")
    p.add_argument("--key", type=Path)
    p.add_argument("--from-slot", choices=["A", "B"])
    p.add_argument("--via", choices=["usb", "wifi"], help="also require the selected path in the handset log")
    p.add_argument("--boot-ring", metavar="OPERATION", help="same-boot Effector ring operation after USB log rollover")
    action = p.add_mutually_exclusive_group()
    action.add_argument("--preflight", action="store_true", help="check the phone for the proposed version without uploading")
    action.add_argument("--apply", action="store_true")
    action.add_argument("--resume", metavar="OPERATION")
    args = p.parse_args()
    if args.boot_ring is not None and (not (args.apply or args.preflight) or args.via != "usb"):
        p.error("--boot-ring requires --apply or --preflight with --via usb")
    if args.preflight:
        if args.bundle or not (args.agent and args.key and args.from_slot and args.via and args.version > 0):
            p.error("--preflight requires --agent, --key, --from-slot, --via and a positive --version, without a bundle")
        client = Client(args.key, args.agent)
        preflight(client, args.version, args.from_slot, args.via, args.boot_ring)
        print(f"Confirmed source slot {args.from_slot} and {args.via} for version {args.version}. No upload or update requested.")
        return
    if args.bundle is None:
        p.error("a bundle is required")
    require(args.bundle.stat().st_size <= MAX, "bundle too large")
    raw = args.bundle.read_bytes()
    digest = hashlib.sha256(raw).hexdigest()
    manifest = verify(raw, args.version, args.via)
    print(f"Checked {args.version} manifest {manifest}, bundle sha256 {digest}")
    if not args.apply and args.resume is None:
        return
    if not (args.agent and args.key and args.from_slot):
        p.error("supply --agent, --key and --from-slot")
    client = Client(args.key, args.agent)
    if args.apply:
        op = submit(client, raw, args.version, args.from_slot, digest, args.via, args.boot_ring)
    else:
        op = client.call("operations?" + urllib.parse.urlencode({"id": args.resume}))
        require(op["id"] == args.resume, "wrong operation")
    confirm(client, op, args.version, args.from_slot, digest, manifest, len(raw), args.via)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, TypeError, OSError, zipfile.BadZipFile, release.ReleaseError) as error:
        sys.exit(f"POCO update stopped: {error}")
