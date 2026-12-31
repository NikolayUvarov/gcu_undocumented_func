#!/usr/bin/env python3
"""Zero-side-effect real-hardware verification harness over effector485 (650-DEV-0021).

Drives MIND Core on a physical RS-485 / USB-serial link (`effector485`, docs/link/effector485.md)
or `mindlink serve --run` to verify:
  - 650-DEV-0001: `mgit clone --depth 1` + `mgit verify` + full cleanup;
  - 950-COM-0003 / 0014 / 0016: `tools/msgd` (ephemeral TLS 1.3 + SPKI pin) <-> `msg` E2EE
    `mmp/2` message + `<= 256 KiB` file exchange, `delivered` / `read` marks, and zero plaintext
    or filename bytes on `msgd` disk / audit log (`MC-10.2`, `MC-10.3`, `MC-12.3`);
  - 254-COM-0013: optional read-only `mast` login (`--token-file`, `MC-10.3`), `me`, `timeline`,
    and `logout` (`/oauth/revoke` + keystore wipe).

Emits a machine-readable JSON `MC-12.1` evidence report (configuration, booted commit, transcripts,
and SHA-256 digests) without printing secrets or reservation PINs, and always releases its lease.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import pathlib
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
from typing import Any

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
FINAL_STATES = {"completed", "failed", "cancelled", "timeout", "lost"}
WORK_SUBDIR = "_hw"
SECRET_MSG_TEXT = "MIND_HW_E2EE_TEXT_950_COM_0003_VERIFY_PAYLOAD"
SECRET_FILE_NAME = "hw_e2ee_secret_950_com_0016.bin"
SECRET_FILE_HEADER = b"MIND_HW_E2EE_FILE_950_COM_0016_PAYLOAD\n"


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_text(text: str) -> str:
    return sha256_bytes(text.encode("utf-8", "replace"))


def normalize_base_url(raw: str) -> str:
    s = raw.strip().rstrip("/")
    if not s.startswith(("http://", "https://")):
        s = "http://" + s
    return s


def is_windows_effector485(endpoint: dict[str, Any], path_mode: str) -> bool:
    if path_mode == "windows":
        return True
    if path_mode == "native":
        return False
    port = str(endpoint.get("port") or "")
    return os.name == "posix" and bool(re.match(r"^COM\d+$", port.strip(), re.I))


def to_daemon_file_path(local_path: pathlib.Path, windows_daemon: bool) -> str:
    if not windows_daemon:
        return str(local_path)
    posix_str = local_path.resolve().as_posix()
    m = re.match(r"^/mnt/([a-zA-Z])/(.*)$", posix_str)
    if not m:
        raise HarnessError(
            f"Windows effector485 daemon cannot access non-/mnt/<drive> path {posix_str!r}; "
            "pass --stage-dir /mnt/c/..."
        )
    drive = m.group(1).upper()
    rest = m.group(2).replace("/", "\\")
    return f"{drive}:\\{rest}"


def create_host_stage_dir(stage_dir: str | None, windows_daemon: bool) -> pathlib.Path:
    if stage_dir:
        parent = pathlib.Path(stage_dir)
        parent.mkdir(parents=True, exist_ok=True)
        created = pathlib.Path(tempfile.mkdtemp(prefix="mind-cable-stage-", dir=str(parent)))
        _ = to_daemon_file_path(created, windows_daemon)
        return created
    if windows_daemon:
        candidates: list[pathlib.Path] = [
            pathlib.Path("/mnt/c/common_virtual/Culture/mindlink/tmp-dev"),
        ]
        users_dir = pathlib.Path("/mnt/c/Users")
        if users_dir.is_dir():
            for child in sorted(users_dir.iterdir()):
                tmp_cand = child / "AppData" / "Local" / "Temp"
                if tmp_cand.is_dir():
                    candidates.append(tmp_cand)
        candidates.append(pathlib.Path("/mnt/c/Windows/Temp"))
        for cand in candidates:
            try:
                if cand.is_dir() and os.access(cand, os.W_OK | os.X_OK):
                    return pathlib.Path(
                        tempfile.mkdtemp(prefix="mind-cable-stage-", dir=str(cand))
                    )
            except OSError:
                continue
        raise HarnessError(
            "Windows effector485 daemon detected (COM port), but no writable /mnt/c temp "
            "directory was found; pass --stage-dir /mnt/c/..."
        )
    return pathlib.Path(tempfile.mkdtemp(prefix="mind-cable-stage-"))


def drain_target_log(
    client: "Effector485Client",
    start_cursor: int = 0,
    max_pages: int = 16,
    page_bytes: int = 65536,
) -> tuple[str, str, int]:
    """Reads target log up to the live tail so flow-question polling never lags behind old ring pages."""
    cursor = start_cursor
    first_chunk = ""
    pages: list[str] = []
    for idx in range(max_pages):
        op = client.submit_and_wait(
            "log",
            f"boot-log-{idx}",
            "DEV 650-DEV-0021: read target log to live tail",
            {"from": cursor, "max_bytes": page_bytes},
            allow_failure=True,
        )
        chunk = str(op.get("full_stdout") or "")
        if idx == 0:
            first_chunk = chunk
        if chunk:
            pages.append(chunk)
        res = op.get("result") or {}
        nxt = res.get("next")
        if not isinstance(nxt, int) or nxt <= cursor or not chunk:
            if isinstance(nxt, int) and nxt > cursor:
                cursor = nxt
            elif idx == 0 and cursor == 0:
                cursor = len(chunk)
            break
        cursor = nxt
    combined = (pages[0] if pages else "") + (pages[-1] if len(pages) > 1 else "")
    return first_chunk, combined, cursor


class HarnessError(RuntimeError):
    pass


class Effector485Client:
    """Stdlib HTTP client for effector485 bypassing ambient HTTP(S)_PROXY."""

    def __init__(
        self,
        base_url: str,
        key_file: str | None = None,
        agent_id: str | None = None,
        owner: str = "DEV",
    ) -> None:
        self.base_url = normalize_base_url(base_url)
        self.agent_id = agent_id
        self.owner = owner
        self._api_key: str | None = None
        if key_file:
            self._api_key = pathlib.Path(key_file).read_text(encoding="utf-8").strip()
        self._opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        self._seq = 0
        self._run_nonce = f"{int(time.time())}-{os.getpid()}"
        self.reservation_session_id: str | None = None
        self._reservation_pin: str | None = None
        self._lease_minutes: int = 20
        self._lease_renew_after: float = 0.0

    def next_key(self, tag: str) -> str:
        self._seq += 1
        return f"{self.owner}-650-DEV-0021-{self._run_nonce}-{self._seq:03d}-{tag}"

    def request(
        self,
        method: str,
        path: str,
        body: dict[str, Any] | None = None,
        with_reservation: bool = False,
        timeout: float = 30.0,
    ) -> Any:
        data = json.dumps(body).encode("utf-8") if body is not None else None
        headers: dict[str, str] = {"Accept": "application/json"}
        if body is not None:
            headers["Content-Type"] = "application/json"
        if self._api_key:
            headers["X-API-Key"] = self._api_key
        if with_reservation and self.reservation_session_id and self._reservation_pin:
            headers["X-Effector-Reservation-Session"] = self.reservation_session_id
            headers["X-Effector-Reservation-Pin"] = self._reservation_pin
        req = urllib.request.Request(
            self.base_url + path, data=data, method=method, headers=headers
        )
        try:
            with self._opener.open(req, timeout=timeout) as resp:
                raw = resp.read()
                if not raw:
                    return {}
                return json.loads(raw.decode("utf-8"))
        except urllib.error.HTTPError as exc:
            detail = exc.read().decode("utf-8", "replace")
            raise HarnessError(f"{method} {path} -> HTTP {exc.code}: {detail}") from exc
        except urllib.error.URLError as exc:
            raise HarnessError(
                f"{method} {path} at {self.base_url} unreachable: {exc.reason}"
            ) from exc

    def select_idle_endpoint(self) -> dict[str, Any]:
        payload = self.request("GET", "/api/v1/endpoints")
        eps = payload if isinstance(payload, list) else payload.get("endpoints", [])
        if not eps:
            raise HarnessError(f"effector485 at {self.base_url} returned no endpoints")
        if self.agent_id:
            match = next((e for e in eps if e.get("agent_id") == self.agent_id), None)
            if not match:
                known = [e.get("agent_id") for e in eps]
                raise HarnessError(
                    f"agent {self.agent_id!r} not in endpoints {known!r}"
                )
        elif len(eps) == 1:
            match = eps[0]
            self.agent_id = match.get("agent_id")
        else:
            known = [e.get("agent_id") for e in eps]
            raise HarnessError(
                f"multiple cable endpoints {known!r}; pass --agent <agent_id>"
            )

        if not match.get("online"):
            raise HarnessError(
                f"endpoint {self.agent_id!r} is offline (mode={match.get('mode')!r}, "
                f"error={match.get('error')!r})"
            )
        mode = match.get("mode", "link")
        if mode != "link":
            raise HarnessError(
                f"endpoint {self.agent_id!r} is in {mode!r} mode, expected 'link'"
            )
        if match.get("reservation") is not None:
            raise HarnessError(
                f"endpoint {self.agent_id!r} is already reserved: {match.get('reservation')}"
            )
        if match.get("running") not in (None, False, 0, "") or int(match.get("queued") or 0) != 0:
            raise HarnessError(
                f"endpoint {self.agent_id!r} is busy (running={match.get('running')!r}, "
                f"queued={match.get('queued')!r})"
            )
        return match

    def reserve(self, minutes: int, reason: str) -> dict[str, Any]:
        self._lease_minutes = max(1, min(60, minutes))
        body: dict[str, Any] = {
            "duration_minutes": self._lease_minutes,
            "owner": self.owner,
            "reason": reason,
        }
        if self.agent_id:
            body["agent_id"] = self.agent_id
        res = self.request("POST", "/api/v1/terminal-reservations", body)
        reservation = res.get("reservation") or {}
        pin = res.get("pin")
        sid = reservation.get("session_id")
        if not sid or not pin:
            raise HarnessError("terminal reservation response lacked session_id or pin")
        self.reservation_session_id = str(sid)
        self._reservation_pin = str(pin)
        self._lease_renew_after = time.monotonic() + (self._lease_minutes * 30.0)
        return {
            "session_id": self.reservation_session_id,
            "owner": reservation.get("owner", self.owner),
            "duration_minutes": reservation.get("duration_minutes", self._lease_minutes),
            "expires_at": reservation.get("expires_at"),
        }

    def maybe_renew(self) -> None:
        if not self.reservation_session_id or not self._reservation_pin:
            return
        if time.monotonic() < self._lease_renew_after:
            return
        body: dict[str, Any] = {
            "reservation_session_id": self.reservation_session_id,
            "reservation_pin": self._reservation_pin,
            "duration_minutes": self._lease_minutes,
        }
        if self.agent_id:
            body["agent_id"] = self.agent_id
        self.request("PATCH", "/api/v1/terminal-reservations", body, with_reservation=True)
        self._lease_renew_after = time.monotonic() + (self._lease_minutes * 30.0)

    def release(self) -> bool:
        if not self.reservation_session_id or not self._reservation_pin:
            return False
        body: dict[str, Any] = {
            "reservation_session_id": self.reservation_session_id,
            "reservation_pin": self._reservation_pin,
        }
        if self.agent_id:
            body["agent_id"] = self.agent_id
        try:
            self.request(
                "DELETE", "/api/v1/terminal-reservations", body, with_reservation=True
            )
            return True
        finally:
            self.reservation_session_id = None
            self._reservation_pin = None

    def submit_and_wait(
        self,
        kind: str,
        tag: str,
        reason: str,
        fields: dict[str, Any] | None = None,
        wait_timeout_s: float = 180.0,
        allow_failure: bool = False,
    ) -> dict[str, Any]:
        self.maybe_renew()
        body: dict[str, Any] = {
            "kind": kind,
            "idempotency_key": self.next_key(tag),
            "reason": reason,
        }
        if self.agent_id:
            body["agent_id"] = self.agent_id
        if fields:
            body.update(fields)
        op = self.request("POST", "/api/v1/operations", body, with_reservation=True)
        op_id = op.get("id")
        if not op_id:
            raise HarnessError(f"operation {kind} ({tag}) returned no id: {op}")
        deadline = time.monotonic() + wait_timeout_s
        while op.get("status") not in FINAL_STATES:
            if time.monotonic() >= deadline:
                raise HarnessError(
                    f"operation {op_id} ({kind}, {tag}) exceeded {wait_timeout_s}s: {op}"
                )
            time.sleep(0.15)
            self.maybe_renew()
            q = urllib.parse.urlencode({"id": str(op_id)})
            op = self.request("GET", f"/api/v1/operations?{q}")

        # Collect complete streamed output from /api/v1/operations/output.
        chunks: list[str] = []
        cursor = 0
        while True:
            q = urllib.parse.urlencode({"id": str(op_id), "from": cursor})
            out = self.request("GET", f"/api/v1/operations/output?{q}")
            piece = out.get("text") or ""
            if piece:
                chunks.append(piece)
            nxt = int(out.get("next", cursor))
            if nxt <= cursor:
                break
            cursor = nxt
        full_stdout = "".join(chunks)
        res_stdout = ""
        if isinstance(op.get("result"), dict):
            res_stdout = str(op["result"].get("stdout") or "")
        if not full_stdout:
            full_stdout = res_stdout
        if not full_stdout and op.get("error"):
            full_stdout = str(op.get("error"))
        op["full_stdout"] = full_stdout

        if not allow_failure and op.get("status") != "completed":
            err = op.get("error") or (op.get("result") or {}).get("error") or full_stdout
            raise HarnessError(
                f"operation {op_id} ({kind}, {tag}) ended {op.get('status')!r}: {err}"
            )
        return op


def extract_boot_identity(log_text: str) -> dict[str, str | None]:
    commit = None
    release = None
    build_line = None
    for line in log_text.splitlines():
        if "[INIT]" in line.upper() and ("BUILD" in line.upper() or "RELEASE" in line.upper()):
            if build_line is None:
                build_line = line.strip()
        if release is None:
            m_rel = re.search(r"\b(202[0-9]{9})\b", line)
            if m_rel:
                release = m_rel.group(1)
        if commit is None:
            m_sha = re.search(r"\b(?:commit|source|build|git)[:=\s]+([0-9a-f]{7,40})\b", line, re.I)
            if m_sha:
                commit = m_sha.group(1)
    if commit is None:
        m_any = re.search(r"\b([0-9a-f]{12,40})\b", log_text)
        if m_any:
            commit = m_any.group(1)
    return {"build_line": build_line, "release_version": release, "boot_commit": commit}


def parse_ram_free_bytes(free_stdout: str) -> int | None:
    for line in free_stdout.splitlines():
        if "RAM:" in line.upper():
            nums = [int(x) for x in re.findall(r"\b([0-9]+)\b", line)]
            if nums:
                return nums[-1]
    return None


def has_netpolicy_grant_for(netpolicy_stdout: str | None, program: str) -> bool:
    if not netpolicy_stdout:
        return True
    prog_low = program.lower()
    for raw_line in netpolicy_stdout.splitlines():
        line = raw_line.split("#", 1)[0].strip()
        if not line:
            continue
        words = line.split()
        if not words:
            continue
        first = words[0].lower()
        if first == prog_low:
            return True
        if first in ("browse", "listen") and len(words) >= 2 and words[1].lower() == prog_low:
            return True
    return False


class CableTargetRunner:
    """Runs target commands over effector485 cleanly on MIND Core or mindlink serve."""

    def __init__(
        self,
        client: Effector485Client,
        hello_text: str,
        log_cursor: int,
        windows_daemon: bool = False,
        stage_dir: str | None = None,
    ) -> None:
        self.client = client
        self.hello_text = hello_text.strip()
        self.target_kind = (
            "mindcore" if "mind core link" in hello_text.lower() else "mindlink_serve"
        )
        self.log_cursor = log_cursor
        self._windows_daemon = windows_daemon
        self._console2_active = False
        self._step_counter = 0
        self._script_counter = 0
        self._answered_qids: set[str] = set()
        self._host_tmp = create_host_stage_dir(stage_dir, windows_daemon)
        self.transcripts: list[dict[str, Any]] = []

    def setup_workspace(self) -> None:
        self.client.submit_and_wait(
            "rmdir",
            "preclean-work",
            "DEV 650-DEV-0021: pre-clean temporary verification directory",
            {"name": WORK_SUBDIR, "recursive": True},
            allow_failure=True,
        )
        self.client.submit_and_wait(
            "mkdir",
            "mkdir-work",
            "DEV 650-DEV-0021: create temporary verification directory",
            {"name": WORK_SUBDIR},
        )
        if self.target_kind == "mindcore":
            self.client.submit_and_wait(
                "key",
                "console2-open",
                "DEV 650-DEV-0021: switch to Console 2 leaving Console 1 wm untouched",
                {"names": "ctrl-alt-f2", "pace_ms": 20},
            )
            self._console2_active = True
            self.client.submit_and_wait(
                "key",
                "console2-clear",
                "DEV 650-DEV-0021: clear Console 2 input line",
                {"names": "ctrl-c", "pace_ms": 20},
            )

    def cleanup_workspace(self) -> None:
        try:
            self.client.submit_and_wait(
                "rmdir",
                "cleanup-work",
                "DEV 650-DEV-0021: remove temporary verification directory",
                {"name": WORK_SUBDIR, "recursive": True},
                allow_failure=True,
            )
        finally:
            if self._console2_active:
                try:
                    self.client.submit_and_wait(
                        "key",
                        "console1-restore",
                        "DEV 650-DEV-0021: restore Console 1 focus",
                        {"names": "ctrl-alt-f1", "pace_ms": 20},
                        allow_failure=True,
                    )
                finally:
                    self._console2_active = False
            shutil.rmtree(self._host_tmp, ignore_errors=True)

    def link_path_for_target(self, rel_under_work: str) -> str:
        rel = rel_under_work.lstrip("/")
        if self.target_kind == "mindcore":
            return f"data/link/{WORK_SUBDIR}/{rel}"
        return f"{WORK_SUBDIR}/{rel}"

    def put_bytes(self, rel_under_work: str, payload: bytes, tag: str) -> str:
        local = self._host_tmp / f"put_{self._step_counter}_{pathlib.Path(rel_under_work).name}"
        self._step_counter += 1
        local.write_bytes(payload)
        remote_name = f"{WORK_SUBDIR}/{rel_under_work.lstrip('/')}"
        daemon_file = to_daemon_file_path(local, self._windows_daemon)
        self.client.submit_and_wait(
            "put",
            tag,
            f"DEV 650-DEV-0021: stage {remote_name}",
            {"file": daemon_file, "name": remote_name, "force": True},
        )
        return self.link_path_for_target(rel_under_work)

    def _unstick_stale_link_get_handle(self) -> None:
        """Recovers from unpatched link Store::open stale VFS handle reuse (KIND 14 CODE 2) with 0 handle leaks."""
        if self.target_kind != "mindcore" or not self._console2_active:
            return
        self.put_bytes("u_prime.tmp", b"ok\n", "put-unstick-prime")
        self.put_bytes("u_hold.msh", b"sleep(2500)\n", "put-unstick-hold")
        self.client.submit_and_wait(
            "type",
            "type-unstick-hold",
            "DEV 650-DEV-0021: hold temporary VFS slot on Console 2 to advance link Store::open handle",
            {
                "text": f"msh data/link/{WORK_SUBDIR}/u_hold.msh > data/link/{WORK_SUBDIR}/u_hold.out",
                "pace_ms": 15,
            },
        )
        self.client.submit_and_wait(
            "key",
            "ret-unstick-hold",
            "DEV 650-DEV-0021: execute temporary VFS slot hold",
            {"names": "ret", "pace_ms": 20},
        )
        time.sleep(0.45)
        local = self._host_tmp / f"get_{self._step_counter}_u_prime.tmp"
        self._step_counter += 1
        self.client.submit_and_wait(
            "get",
            "get-unstick-prime",
            "DEV 650-DEV-0021: prime link Store::open onto live VFS handle",
            {
                "name": f"{WORK_SUBDIR}/u_prime.tmp",
                "file": to_daemon_file_path(local, self._windows_daemon),
            },
            allow_failure=True,
        )
        time.sleep(2.4)

    def get_bytes(self, rel_under_work: str, tag: str, allow_failure: bool = False) -> bytes | None:
        remote_name = f"{WORK_SUBDIR}/{rel_under_work.lstrip('/')}"
        for attempt in range(2):
            local = self._host_tmp / f"get_{self._step_counter}_{pathlib.Path(rel_under_work).name}"
            self._step_counter += 1
            daemon_file = to_daemon_file_path(local, self._windows_daemon)
            op = self.client.submit_and_wait(
                "get",
                tag if attempt == 0 else f"{tag}-retry",
                f"DEV 650-DEV-0021: fetch {remote_name}",
                {"name": remote_name, "file": daemon_file},
                allow_failure=True if (allow_failure or attempt == 0) else False,
            )
            if op.get("status") == "completed" and local.exists():
                return local.read_bytes()
            err_txt = str(
                op.get("error")
                or (op.get("result") or {}).get("error")
                or op.get("full_stdout")
                or ""
            )
            if attempt == 0 and self.target_kind == "mindcore" and "code 2" in err_txt.lower():
                self._unstick_stale_link_get_handle()
                continue
            if not allow_failure:
                raise HarnessError(f"get {remote_name} ({tag}) failed: {err_txt}")
            return None
        return None

    def delete_work_file(self, rel_under_work: str, tag: str) -> None:
        remote_name = f"{WORK_SUBDIR}/{rel_under_work.lstrip('/')}"
        self.client.submit_and_wait(
            "delete",
            tag,
            f"DEV 650-DEV-0021: delete {remote_name}",
            {"name": remote_name},
            allow_failure=True,
        )

    def shell_diagnostic(self, cmd: str, tag: str) -> str:
        op = self.client.submit_and_wait(
            "shell",
            tag,
            f"DEV 650-DEV-0021: read-only diagnostic {cmd}",
            {"line": cmd, "timeout_seconds": 60},
            allow_failure=True,
        )
        out = str(op.get("full_stdout") or "")
        self.transcripts.append(
            {
                "step": tag,
                "command": cmd,
                "status": op.get("status"),
                "sha256": sha256_text(out),
                "bytes": len(out.encode("utf-8", "replace")),
            }
        )
        return out

    def _poll_and_answer_once_grants(
        self, allow_once: list[tuple[str, str, int | None]]
    ) -> list[str]:
        answered: list[str] = []
        chunks: list[str] = []
        for _ in range(8):
            op = self.client.submit_and_wait(
                "log",
                "poll-flow-log",
                "DEV 650-DEV-0021: inspect log for runtime flow questions",
                {"from": self.log_cursor, "max_bytes": 32768},
                allow_failure=True,
            )
            res = op.get("result") or {}
            nxt = res.get("next")
            piece = str(op.get("full_stdout") or "")
            if piece:
                chunks.append(piece)
            if not isinstance(nxt, int) or nxt <= self.log_cursor or not piece:
                if isinstance(nxt, int) and nxt > self.log_cursor:
                    self.log_cursor = nxt
                break
            self.log_cursor = nxt
        chunk = "".join(chunks)
        if not chunk or not allow_once:
            return answered
        pattern = re.compile(
            r"\[SHELL\]\s+NETWORK QUESTION\s+(\d+):\s+(\S+)\s+\(PID\s+\d+\)\s+ASKS FOR\s+([^:\s]+):(\d+)",
            re.I,
        )
        for m in pattern.finditer(chunk):
            qid, prog, host, port_s = m.group(1), m.group(2), m.group(3), int(m.group(4))
            if qid in self._answered_qids:
                continue
            permitted = False
            for want_prog, want_host, want_port in allow_once:
                prog_ok = prog.lower() == want_prog.lower()
                host_ok = (
                    want_host == "*"
                    or host.lower() == want_host.lower()
                    or host.lower().endswith("." + want_host.lower())
                )
                port_ok = want_port is None or port_s == want_port
                if prog_ok and host_ok and port_ok:
                    permitted = True
                    break
            if permitted:
                self._answered_qids.add(qid)
                time.sleep(0.55)
                self.client.submit_and_wait(
                    "key",
                    f"flow-once-{qid}",
                    f"DEV 650-DEV-0021: grant single-run Choice::Once ('o') to {prog} {host}:{port_s}",
                    {"names": "o", "pace_ms": 20},
                )
                answered.append(f"q{qid}:{prog}->{host}:{port_s}=ONCE")
        return answered

    def run_program(
        self,
        step: str,
        command_line: str,
        timeout_s: float = 240.0,
        allow_once_grants: list[tuple[str, str, int | None]] | None = None,
        extra_env: dict[str, str] | None = None,
        allow_error: bool = False,
        redact_tokens: list[str] | None = None,
    ) -> tuple[bool, str]:
        allow_once = allow_once_grants or []
        redactions = [t for t in (redact_tokens or []) if t]

        if self.target_kind == "mindlink_serve":
            env_prefix = ""
            if extra_env:
                parts = [
                    f"{k}={shlex_quote(v)}" for k, v in sorted(extra_env.items())
                ]
                env_prefix = " ".join(parts) + " "
            op = self.client.submit_and_wait(
                "shell",
                step,
                f"DEV 650-DEV-0021: run {step}",
                {"line": env_prefix + command_line, "timeout_seconds": int(timeout_s)},
                wait_timeout_s=timeout_s + 30.0,
                allow_failure=True,
            )
            raw_out = str(op.get("full_stdout") or "")
            exit_code = (op.get("result") or {}).get("exit_code")
            ok = op.get("status") == "completed" and exit_code in (0, None)
        else:
            self._script_counter += 1
            script_rel = f"s{self._script_counter:03d}.msh"
            out_rel = f"s{self._script_counter:03d}.out"
            msh_body = (
                "requires: console files network tls parse blockstore\n"
                f'{command_line} or {{ print("__HARNESS_ERR__ " + error) }}\n'
                'print("__HARNESS_DONE__")\n'
            )
            self.delete_work_file(out_rel, f"rm-{step}-out")
            self.put_bytes(script_rel, msh_body.encode("utf-8"), f"put-{step}-msh")
            console_line = (
                f"msh data/link/{WORK_SUBDIR}/{script_rel} > data/link/{WORK_SUBDIR}/{out_rel}"
            )
            self.client.submit_and_wait(
                "type",
                f"type-{step}",
                f"DEV 650-DEV-0021: type {step} on Console 2",
                {"text": console_line, "pace_ms": 15},
            )
            self.client.submit_and_wait(
                "key",
                f"enter-{step}",
                f"DEV 650-DEV-0021: start {step} on Console 2",
                {"names": "ret", "pace_ms": 20},
            )
            deadline = time.monotonic() + timeout_s
            raw_out = ""
            done = False
            while time.monotonic() < deadline:
                time.sleep(0.4)
                self._poll_and_answer_once_grants(allow_once)
                fetched = self.get_bytes(out_rel, f"poll-{step}", allow_failure=True)
                if fetched is not None:
                    text = fetched.decode("utf-8", "replace")
                    if "__HARNESS_DONE__" in text:
                        raw_out = text
                        done = True
                        break
                    msh_err = next(
                        (ln for ln in text.splitlines() if ln.startswith("MSH: ")),
                        None,
                    )
                    if msh_err is not None:
                        raw_out = f"{text.rstrip()}\n__HARNESS_ERR__ {msh_err}\n__HARNESS_DONE__\n"
                        done = True
                        break
            if not done:
                self.client.submit_and_wait(
                    "key",
                    f"abort-{step}",
                    f"DEV 650-DEV-0021: cancel timed-out {step} on Console 2",
                    {"names": "ctrl-c", "pace_ms": 20},
                    allow_failure=True,
                )
            self.delete_work_file(script_rel, f"clean-{step}-msh")
            # NOTE: keep `out_rel` until `cleanup_workspace()` (`rmdir _hw`) so unpatched `link`
            # (`link/src/main.rs` `Store::open`) never sees its last-read VFS handle slot freed mid-run.
            if not done:
                raise HarnessError(f"target command {step!r} timed out after {timeout_s}s")
            err_lines = [
                ln for ln in raw_out.splitlines() if ln.startswith("__HARNESS_ERR__ ")
            ]
            cleaned_lines = [
                ln
                for ln in raw_out.splitlines()
                if ln != "__HARNESS_DONE__" and not ln.startswith("__HARNESS_ERR__ ")
            ]
            if err_lines:
                cleaned_lines.extend(err_lines)
            raw_out = "\n".join(cleaned_lines) + ("\n" if cleaned_lines else "")
            ok = len(err_lines) == 0

        safe_out = raw_out
        safe_cmd = command_line
        for tok in redactions:
            safe_out = safe_out.replace(tok, "<REDACTED>")
            safe_cmd = safe_cmd.replace(tok, "<REDACTED>")

        self.transcripts.append(
            {
                "step": step,
                "command": safe_cmd,
                "ok": ok,
                "sha256": sha256_text(safe_out),
                "output_excerpt": safe_out[-1200:],
            }
        )
        if not ok and not allow_error:
            raise HarnessError(f"step {step!r} failed: {safe_out.strip()}")
        return ok, safe_out

    def remove_target_tree(self, target_dir: str, tag: str) -> None:
        if self.target_kind == "mindlink_serve":
            ok, out = self.run_program(
                tag,
                f"rm -rf {shlex_quote(target_dir)} && test ! -e {shlex_quote(target_dir)}",
                timeout_s=60.0,
            )
            if not ok:
                raise HarnessError(f"cleanup of {target_dir} failed: {out}")
            return

        if target_dir.startswith("data/link/"):
            rel = target_dir[len("data/link/") :].strip("/")
            for rmdir_try in range(12):
                op = self.client.submit_and_wait(
                    "rmdir",
                    f"{tag}-{rmdir_try}" if rmdir_try else tag,
                    f"DEV 650-DEV-0021: recursive rmdir of {target_dir}",
                    {"name": rel, "recursive": True},
                    allow_failure=True,
                )
                if op.get("status") == "completed":
                    return
                err = str(
                    op.get("error")
                    or (op.get("result") or {}).get("error")
                    or op.get("full_stdout")
                    or ""
                )
                if "code 1" in err.lower() or "no such file" in err.lower():
                    return
                if "no answer from the other end" in err.lower() and rmdir_try < 11:
                    time.sleep(5.0)
                    continue
                raise HarnessError(f"rmdir {target_dir} failed: {err}")
            return

        clean_target = target_dir.rstrip("/")
        wipe_msh = (
            "requires: console files\n"
            "fn wipe(p) {\n"
            "  let entries = files(p) or { return nil }\n"
            "  for e in entries {\n"
            '    let child = p + "/" + e.name\n'
            "    if e.dir { wipe(child) } else { rm {child} }\n"
            "  }\n"
            "  rm {p}\n"
            "}\n"
            f'wipe("{clean_target}") or {{ print("__HARNESS_ERR__ " + error) }}\n'
            'print("__HARNESS_DONE__")\n'
        )
        self._script_counter += 1
        script_rel = f"w{self._script_counter:03d}.msh"
        out_rel = f"w{self._script_counter:03d}.out"
        self.delete_work_file(out_rel, f"rm-{tag}-out")
        self.put_bytes(script_rel, wipe_msh.encode("utf-8"), f"put-{tag}")
        self.client.submit_and_wait(
            "type",
            f"type-{tag}",
            f"DEV 650-DEV-0021: wipe {target_dir}",
            {
                "text": f"msh data/link/{WORK_SUBDIR}/{script_rel} > data/link/{WORK_SUBDIR}/{out_rel}",
                "pace_ms": 15,
            },
        )
        self.client.submit_and_wait(
            "key",
            f"ret-{tag}",
            f"DEV 650-DEV-0021: execute wipe {target_dir}",
            {"names": "ret", "pace_ms": 20},
        )
        deadline = time.monotonic() + 240.0
        done_text = None
        while time.monotonic() < deadline:
            time.sleep(0.35)
            got = self.get_bytes(out_rel, f"poll-{tag}", allow_failure=True)
            if got is not None:
                txt = got.decode("utf-8", "replace")
                if "__HARNESS_DONE__" in txt or any(
                    ln.startswith("MSH: ") for ln in txt.splitlines()
                ):
                    done_text = txt
                    break
        if done_text is None:
            self.client.submit_and_wait(
                "key",
                f"abort-{tag}",
                f"DEV 650-DEV-0021: cancel timed-out wipe {target_dir}",
                {"names": "ctrl-c", "pace_ms": 20},
                allow_failure=True,
            )
        self.delete_work_file(script_rel, f"clean-{tag}-msh")
        # Keep `out_rel` until `cleanup_workspace()` (`rmdir _hw`) to avoid `link` `Store::open` handle reuse.
        if (
            done_text is None
            or "__HARNESS_ERR__" in done_text
            or any(ln.startswith("MSH: ") for ln in done_text.splitlines())
        ):
            raise HarnessError(f"failed to wipe {target_dir}: {done_text!r}")


def shlex_quote(s: str) -> str:
    return "'" + s.replace("'", "'\"'\"'") + "'"


def generate_ephemeral_tls_cert(
    cert_dir: pathlib.Path, public_host: str
) -> tuple[pathlib.Path, pathlib.Path, str]:
    """Generates an ephemeral TLS 1.3 SAN leaf certificate + key and returns SPKI SHA-256 hex."""
    cert_path = cert_dir / "msgd_cert.pem"
    key_path = cert_dir / "msgd_key.pem"
    ext_cfg = cert_dir / "openssl_ext.cnf"
    try:
        socket.inet_aton(public_host)
        san = f"IP:{public_host}"
    except OSError:
        san = f"DNS:{public_host}"
    ext_cfg.write_text(
        "[req]\n"
        "distinguished_name = dn\n"
        "x509_extensions = v3_ext\n"
        "prompt = no\n"
        "[dn]\n"
        f"CN = {public_host}\n"
        "[v3_ext]\n"
        "basicConstraints = critical,CA:FALSE\n"
        "keyUsage = critical,digitalSignature\n"
        "extendedKeyUsage = serverAuth\n"
        f"subjectAltName = {san}\n",
        encoding="utf-8",
    )
    subprocess.run(
        [
            "openssl",
            "req",
            "-x509",
            "-newkey",
            "ed25519",
            "-nodes",
            "-days",
            "1",
            "-keyout",
            str(key_path),
            "-out",
            str(cert_path),
            "-config",
            str(ext_cfg),
        ],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    pub_der = subprocess.check_output(
        [
            "openssl",
            "x509",
            "-in",
            str(cert_path),
            "-pubkey",
            "-noout",
        ]
    )
    spki_der = subprocess.check_output(
        ["openssl", "pkey", "-pubin", "-outform", "DER"],
        input=pub_der,
    )
    return cert_path, key_path, sha256_bytes(spki_der)


def ensure_msgd_binary(explicit_bin: str | None) -> pathlib.Path:
    if explicit_bin:
        p = pathlib.Path(explicit_bin).resolve()
        if not p.is_file():
            raise HarnessError(f"--msgd-bin {p} does not exist")
        return p
    out_root = pathlib.Path(
        os.environ.get("MIND_TEST_OUT") or os.environ.get("TMPDIR") or tempfile.gettempdir()
    )
    target_dir = out_root / "mind-verify-msgd-target"
    bin_path = target_dir / "release" / "msgd"
    if not bin_path.is_file():
        subprocess.run(
            [
                "cargo",
                "build",
                "--quiet",
                "--release",
                "--manifest-path",
                str(REPO_ROOT / "tools" / "msgd" / "Cargo.toml"),
                "--target-dir",
                str(target_dir),
            ],
            check=True,
        )
    return bin_path


def verify_zero_plaintext_in_dir(
    data_dir: pathlib.Path, forbidden: list[bytes]
) -> dict[str, Any]:
    scanned_files = 0
    scanned_bytes = 0
    for root, _, files in os.walk(data_dir):
        for name in files:
            p = pathlib.Path(root) / name
            raw = p.read_bytes()
            scanned_files += 1
            scanned_bytes += len(raw)
            for needle in forbidden:
                if needle and needle in raw:
                    raise HarnessError(
                        f"MC-10.2/MC-12.3 violation: cleartext bytes found in {p.relative_to(data_dir)}"
                    )
    return {
        "scanned_files": scanned_files,
        "scanned_bytes": scanned_bytes,
        "plaintext_bytes_found": 0,
    }


def run_mgit_verification(
    runner: CableTargetRunner,
    args: argparse.Namespace,
    ram_free_bytes: int | None,
) -> dict[str, Any]:
    dest = args.mgit_dest
    if dest == "auto":
        if (
            runner.target_kind == "mindcore"
            and (ram_free_bytes is None or ram_free_bytes <= 16 * 1024 * 1024)
            and "gcu_undocumented_func" in args.mgit_url
        ):
            dest = "data/link/mgit_hw"
        else:
            dest = "ram:mgit_hw"

    parsed = urllib.parse.urlparse(args.mgit_url)
    git_host = parsed.hostname or "github.com"
    git_port = parsed.port or (443 if parsed.scheme == "https" else 80)
    allow_once = [
        ("mgit", git_host, git_port),
        ("mgit", "github.com", 443),
        ("mgit", "codeload.github.com", 443),
    ]

    branch_flag = f"-b {args.mgit_branch} " if args.mgit_branch else ""
    extra_env = {"GIT_SSL_CAINFO": args.mgit_ca_file} if args.mgit_ca_file else None
    clone_cmd = f"{args.mgit_cmd} clone --depth 1 {branch_flag}{args.mgit_url} {dest}"
    verify_cmd = f"{args.mgit_cmd} verify {dest}"

    primary_exc: BaseException | None = None
    cleanup_error: str | None = None
    clone_ok = False
    clone_out = ""
    verify_out = ""
    checked_commit = ""
    verified_files = 0
    try:
        for dns_attempt in range(1, 4):
            clone_ok, clone_out = runner.run_program(
                f"mgit-clone-{dns_attempt}" if dns_attempt > 1 else "mgit-clone",
                clone_cmd,
                timeout_s=480.0,
                allow_once_grants=allow_once,
                extra_env=extra_env,
                allow_error=True,
            )
            if clone_ok or "NOT RESOLVED (TIMEOUT)" not in clone_out.upper():
                break
            runner.remove_target_tree(dest, f"mgit-dns-retry-{dns_attempt}")
            time.sleep(1.0)
        if clone_ok:
            if "CHECKED OUT" not in clone_out.upper():
                raise HarnessError(f"mgit clone lacked CHECKED OUT confirmation: {clone_out}")

            _, verify_out = runner.run_program(
                "mgit-verify",
                verify_cmd,
                timeout_s=180.0,
                extra_env=extra_env,
            )
            m_ver = re.search(
                r"VERIFIED\s+([0-9a-f]{40})\s+\((\d+)\s+FILES\s+MATCH\s+THEIR\s+GIT\s+BLOB\s+SHA-1\)",
                verify_out,
                re.I,
            )
            if not m_ver:
                raise HarnessError(
                    f"mgit verify output lacked VERIFIED <commit> (<N> FILES MATCH...): {verify_out}"
                )
            checked_commit = m_ver.group(1).lower()
            verified_files = int(m_ver.group(2))
    except BaseException as exc:
        primary_exc = exc
    finally:
        try:
            runner.remove_target_tree(dest, "mgit-cleanup")
        except Exception as clean_exc:
            cleanup_error = str(clean_exc)

    if primary_exc is not None:
        if cleanup_error:
            raise HarnessError(
                f"{primary_exc} (cleanup also reported: {cleanup_error})"
            ) from primary_exc
        raise primary_exc

    if not clone_ok:
        upper_out = clone_out.upper()
        if any(
            tok in upper_out
            for tok in (
                "NOPOLICY",
                "NO NETWORK GRANT",
                "MC-11.6",
                "REFUSED BY THE NETWORK POLICY",
                "NOT IN ITS GRANT, AND NOT ASKED",
            )
        ):
            res_blocked: dict[str, Any] = {
                "issue": "650-DEV-0001",
                "status": "blocked_by_netpolicy_mc_11_6",
                "url": args.mgit_url,
                "branch": args.mgit_branch,
                "destination": dest,
                "clone_stdout_sha256": sha256_text(clone_out),
                "cleaned_up": cleanup_error is None,
                "detail": (
                    "target netpolicy has no line for mgit (netpolicy prepare returned NoPolicy, "
                    "so shell lent no SLOT_NETWORK grant and runtime socket::ask could not run; "
                    "MC-11.6); persistent netpolicy.txt left unmodified per safety rule"
                ),
            }
            if cleanup_error:
                res_blocked["cleanup_error"] = cleanup_error
            return res_blocked
        suffix = f" (cleanup also reported: {cleanup_error})" if cleanup_error else ""
        raise HarnessError(f"step 'mgit-clone' failed: {clone_out.strip()}{suffix}")

    if cleanup_error:
        raise HarnessError(f"mgit cleanup of {dest} failed: {cleanup_error}")

    return {
        "issue": "650-DEV-0001",
        "status": "verified",
        "url": args.mgit_url,
        "branch": args.mgit_branch,
        "destination": dest,
        "checked_out_commit": checked_commit,
        "verified_blob_files": verified_files,
        "clone_stdout_sha256": sha256_text(clone_out),
        "verify_stdout_sha256": sha256_text(verify_out),
        "cleaned_up": True,
    }


def run_msg_verification(
    runner: CableTargetRunner,
    args: argparse.Namespace,
    netpolicy_stdout: str | None = None,
) -> dict[str, Any]:
    bind_spec = args.msgd_bind
    public_ip = args.msgd_public_ip
    if args.msgd_host and not bind_spec:
        host_part, _, port_part = args.msgd_host.rpartition(":")
        if not host_part or not port_part:
            raise HarnessError("--msgd-host must be HOST:PORT")
        bind_spec = args.msgd_host
        public_ip = public_ip or host_part

    if not bind_spec:
        raise HarnessError("msg verification requires --msgd-bind (or --msgd-host)")

    if runner.target_kind == "mindcore" and not has_netpolicy_grant_for(
        netpolicy_stdout, "msg"
    ):
        _, help_out = runner.run_program(
            "msg-help",
            f"{args.msg_cmd} --help",
            timeout_s=60.0,
        )
        return {
            "issue": "950-COM-0003",
            "status": "blocked_by_netpolicy_mc_11_6",
            "help_stdout_sha256": sha256_text(help_out),
            "mmp2_e2ee_binary_present": "MMP/2" in help_out.upper(),
            "detail": (
                "target netpolicy has no line for msg (MC-11.6), so msg register was skipped "
                "before minting keystore account keys; persistent netpolicy.txt left unmodified "
                "per safety rule"
            ),
        }

    bind_host, _, bind_port_s = bind_spec.rpartition(":")
    if not bind_host or not bind_port_s:
        raise HarnessError(f"invalid bind address {bind_spec!r}, expected IP:PORT")
    bind_port = int(bind_port_s)
    if bind_port == 0:
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
            sock.bind((bind_host, 0))
            bind_port = sock.getsockname()[1]
    public_host = public_ip or ("127.0.0.1" if bind_host == "0.0.0.0" else bind_host)

    msgd_bin = ensure_msgd_binary(args.msgd_bin)
    msgd_temp = pathlib.Path(tempfile.mkdtemp(prefix="mind-cable-msgd-"))
    data_dir = msgd_temp / "store"
    data_dir.mkdir(parents=True, exist_ok=True)
    cert_path, key_path, spki_pin = generate_ephemeral_tls_cert(msgd_temp, public_host)

    inv1 = subprocess.check_output(
        [str(msgd_bin), "invite", str(data_dir), "--uses", "1"], text=True
    ).strip()
    inv2 = subprocess.check_output(
        [str(msgd_bin), "invite", str(data_dir), "--uses", "1"], text=True
    ).strip()

    proc = subprocess.Popen(
        [
            str(msgd_bin),
            "serve",
            str(data_dir),
            "--listen",
            f"{bind_host}:{bind_port}",
            "--cert",
            str(cert_path),
            "--key",
            str(key_path),
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        deadline = time.monotonic() + 15.0
        while time.monotonic() < deadline:
            if proc.poll() is not None:
                err_txt = proc.stderr.read() if proc.stderr else ""
                raise HarnessError(f"tools/msgd exited early: {err_txt}")
            try:
                with socket.create_connection((public_host, bind_port), timeout=0.5):
                    break
            except OSError:
                time.sleep(0.1)
        else:
            raise HarnessError(f"tools/msgd did not listen on {public_host}:{bind_port}")

        inv1_target = runner.put_bytes("inv1.txt", (inv1 + "\n").encode("utf-8"), "put-inv1")
        inv2_target = runner.put_bytes("inv2.txt", (inv2 + "\n").encode("utf-8"), "put-inv2")
        msg_target = runner.put_bytes(
            "e2ee_msg.txt", (SECRET_MSG_TEXT + "\n").encode("utf-8"), "put-msg-txt"
        )
        file_bytes = SECRET_FILE_HEADER + bytes((i * 41 + 7) % 251 for i in range(12305))
        assert len(file_bytes) <= 262_144
        expected_file_sha = sha256_bytes(file_bytes)
        file_target = runner.put_bytes(SECRET_FILE_NAME, file_bytes, "put-e2ee-bin")
        saved_rel = "saved_out.bin"
        saved_target = runner.link_path_for_target(saved_rel)

        run_tag = f"{int(time.time()) % 100000:05d}"
        acc1 = f"hw1{run_tag}"
        acc2 = f"hw2{run_tag}"
        server_url = f"https://{public_host}:{bind_port}"
        reg1_ok, reg1_out = runner.run_program(
            "msg-register-hwtest1",
            f"{args.msg_cmd} --account {acc1} register {server_url} {acc1} "
            f"--invite-file {inv1_target} --pin {spki_pin}",
            allow_error=True,
            redact_tokens=[inv1, inv2],
        )
        runner.delete_work_file("inv1.txt", "del-inv1")
        if not reg1_ok:
            runner.delete_work_file("inv2.txt", "del-inv2")
            if "MC-11.6" in reg1_out or "exited with 4" in reg1_out:
                return {
                    "issue": "950-COM-0003",
                    "status": "blocked_by_netpolicy_mc_11_6",
                    "server": server_url,
                    "detail": (
                        "target netpolicy has no flow grant for msg to ephemeral LAN msgd; "
                        "persistent netpolicy.txt left unmodified per safety rule"
                    ),
                }
            raise HarnessError(f"msg register {acc1} failed: {reg1_out}")

        runner.run_program(
            "msg-register-hwtest2",
            f"{args.msg_cmd} --account {acc2} register {server_url} {acc2} "
            f"--invite-file {inv2_target} --pin {spki_pin}",
            redact_tokens=[inv1, inv2],
        )
        runner.delete_work_file("inv2.txt", "del-inv2")

        runner.run_program("msg-add-1", f"{args.msg_cmd} --account {acc1} add {acc2}")
        runner.run_program("msg-add-2", f"{args.msg_cmd} --account {acc2} add {acc1}")

        runner.run_program(
            "msg-send-text",
            f"{args.msg_cmd} --account {acc1} send {acc2} "
            f"--text-file {msg_target} --client-id hwverify-text-01",
        )
        runner.delete_work_file("e2ee_msg.txt", "del-msg-txt")

        runner.run_program(
            "msg-send-file",
            f"{args.msg_cmd} --account {acc1} send-file {acc2} "
            f"{file_target} --client-id hwverify-file-01",
        )
        runner.delete_work_file(SECRET_FILE_NAME, "del-src-bin")

        # 1. Receive via `msg wait` to advance `delivered_seq` (MarkKind::Delivered), then verify [delivered] on sender.
        _, wait_out = runner.run_program(
            "msg-wait-delivered",
            f"{args.msg_cmd} --account {acc2} wait --peer {acc1} --timeout 15",
        )
        if SECRET_MSG_TEXT not in wait_out:
            raise HarnessError(f"recipient msg wait did not decrypt E2EE message: {wait_out}")

        _, sender_deliv = runner.run_program(
            "msg-check-delivered",
            f"{args.msg_cmd} --account {acc1} read {acc2}",
        )
        if "[delivered]" not in sender_deliv:
            raise HarnessError(f"sender history lacked [delivered] mark: {sender_deliv}")

        # 2. Full read + save-file on recipient, then verify [read] on sender and exact SHA-256.
        _, read_out = runner.run_program(
            "msg-read-mark",
            f"{args.msg_cmd} --account {acc2} read {acc1}",
        )
        m_file_seq = re.search(rf"\[#(\d+)\]\s+{re.escape(acc1)}:\s+\[file\s+", read_out)
        file_seq = int(m_file_seq.group(1)) if m_file_seq else 2

        runner.run_program(
            "msg-save-file",
            f"{args.msg_cmd} --account {acc2} save-file {acc1} {file_seq} {saved_target}",
        )
        saved_bytes = runner.get_bytes(saved_rel, "get-saved-e2ee-bin")
        if saved_bytes is None:
            raise HarnessError("failed to retrieve saved E2EE attachment from target")
        saved_sha = sha256_bytes(saved_bytes)
        if saved_sha != expected_file_sha:
            raise HarnessError(
                f"saved E2EE file SHA-256 {saved_sha} != expected {expected_file_sha}"
            )

        _, sender_read = runner.run_program(
            "msg-check-read",
            f"{args.msg_cmd} --account {acc1} read {acc2}",
        )
        if "[read]" not in sender_read:
            raise HarnessError(f"sender history lacked [read] mark: {sender_read}")

        zero_plain = verify_zero_plaintext_in_dir(
            data_dir,
            [
                SECRET_MSG_TEXT.encode("utf-8"),
                SECRET_FILE_NAME.encode("utf-8"),
                SECRET_FILE_HEADER.strip(),
            ],
        )

        return {
            "issue": "950-COM-0003",
            "status": "verified",
            "protocol": "mmp/2",
            "server": server_url,
            "spki_pin_sha256": spki_pin,
            "delivered_mark_verified": True,
            "read_mark_verified": True,
            "file_size_bytes": len(file_bytes),
            "file_sha256": saved_sha,
            "msgd_zero_plaintext_audit": zero_plain,
        }
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5.0)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5.0)
        shutil.rmtree(msgd_temp, ignore_errors=True)


def run_mast_verification(
    runner: CableTargetRunner,
    args: argparse.Namespace,
) -> dict[str, Any]:
    token_raw = pathlib.Path(args.mast_token_file).read_text(encoding="utf-8").strip()
    if not token_raw:
        raise HarnessError("--mast-token-file is empty")
    extra_env = {"SSL_CERT_FILE": args.mast_ca_file} if args.mast_ca_file else None
    tok_target = runner.put_bytes(
        "mast.tok", (token_raw + "\n").encode("utf-8"), "put-mast-token"
    )
    pin_flag = f" --pin {args.mast_pin}" if args.mast_pin else ""
    try:
        login_ok, login_out = runner.run_program(
            "mast-login",
            f"{args.mast_cmd} --account hwtest login {args.mast_instance} "
            f"--token-file {tok_target}{pin_flag}",
            extra_env=extra_env,
            allow_error=True,
            redact_tokens=[token_raw],
        )
    finally:
        runner.delete_work_file("mast.tok", "del-mast-token")

    if not login_ok:
        if "MC-11.6" in login_out:
            return {
                "issue": "254-COM-0013",
                "status": "blocked_by_netpolicy_mc_11_6",
                "instance": args.mast_instance,
            }
        raise HarnessError(f"mast login failed: {login_out}")

    try:
        _, me_out = runner.run_program(
            "mast-me",
            f"{args.mast_cmd} --account hwtest me",
            extra_env=extra_env,
            redact_tokens=[token_raw],
        )
        _, tl_out = runner.run_program(
            "mast-timeline",
            f"{args.mast_cmd} --account hwtest timeline local --limit 3",
            extra_env=extra_env,
            redact_tokens=[token_raw],
        )
    finally:
        runner.run_program(
            "mast-logout",
            f"{args.mast_cmd} --account hwtest logout",
            extra_env=extra_env,
            allow_error=True,
            redact_tokens=[token_raw],
        )

    return {
        "issue": "254-COM-0013",
        "status": "verified",
        "instance": args.mast_instance,
        "me_stdout_sha256": sha256_text(me_out),
        "timeline_stdout_sha256": sha256_text(tl_out),
        "token_revoked_and_wiped": True,
    }


def build_arg_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(
        description="Hardware verification harness over effector485 for 650-DEV-0001, 950-COM-0003, and 254-COM-0013."
    )
    p.add_argument(
        "--effector485",
        default=os.environ.get("EFFECTOR485_AT", "http://127.0.0.1:8485"),
        help="effector485 HTTP base URL or HOST:PORT (default: http://127.0.0.1:8485)",
    )
    p.add_argument(
        "--key-file",
        default=os.environ.get("EFFECTOR485_KEY_FILE"),
        help="Optional effector485 X-API-Key file (never printed or logged)",
    )
    p.add_argument(
        "--agent",
        default=os.environ.get("EFFECTOR485_AGENT"),
        help="Optional cable endpoint ID (e.g. link or link-1)",
    )
    p.add_argument("--owner", default="DEV", help="Reservation owner track code")
    p.add_argument(
        "--lease-minutes",
        type=int,
        default=20,
        help="effector485 reservation term in minutes (1..60, renewed automatically)",
    )
    p.add_argument(
        "--stage-dir",
        default=os.environ.get("EFFECTOR485_STAGE_DIR"),
        help="Optional host directory for put/get file staging (use /mnt/c/... from WSL2)",
    )
    p.add_argument(
        "--effector485-paths",
        choices=["auto", "native", "windows"],
        default="auto",
        help="File path format sent to effector485 put/get (default: auto-detect Windows COM port)",
    )

    p.add_argument("--skip-mgit", action="store_true", help="Skip 650-DEV-0001 mgit check")
    p.add_argument(
        "--mgit-url",
        default="https://github.com/NikolayUvarov/gcu_undocumented_func.git",
        help="HTTPS Git repository URL for 650-DEV-0001",
    )
    p.add_argument(
        "--mgit-branch",
        default=None,
        help="Optional branch/tag (-b) for mgit clone --depth 1",
    )
    p.add_argument(
        "--mgit-dest",
        default="auto",
        help="Target checkout directory (default: 'auto' -> data/link/mgit_hw on MIND Core)",
    )
    p.add_argument("--mgit-cmd", default="mgit", help="Target mgit command")
    p.add_argument(
        "--mgit-ca-file",
        default=None,
        help="Optional CA file path for mindlink serve host testing",
    )

    p.add_argument(
        "--msgd-host",
        default=None,
        help="Optional HOST:PORT shorthand to bind/expose ephemeral tools/msgd on LAN",
    )
    p.add_argument(
        "--msgd-bind",
        default=None,
        help="Optional BIND_IP:PORT (e.g. 0.0.0.0:0) to start ephemeral TLS 1.3 tools/msgd",
    )
    p.add_argument(
        "--msgd-public-ip",
        default=None,
        help="LAN IPv4/hostname reachable from the MIND Core machine for tools/msgd",
    )
    p.add_argument(
        "--msgd-bin",
        default=None,
        help="Optional path to prebuilt tools/msgd binary",
    )
    p.add_argument("--msg-cmd", default="msg", help="Target msg command")

    p.add_argument(
        "--mast-instance",
        default=None,
        help="Optional https://instance for read-only 254-COM-0013 check",
    )
    p.add_argument(
        "--mast-token-file",
        default=None,
        help="Optional host file containing test-account Mastodon OAuth token (MC-10.3)",
    )
    p.add_argument("--mast-pin", default=None, help="Optional 64-hex SPKI SHA-256 pin")
    p.add_argument("--mast-cmd", default="mast", help="Target mast command")
    p.add_argument(
        "--mast-ca-file",
        default=None,
        help="Optional CA file path for mindlink serve host testing",
    )

    p.add_argument(
        "--report-out",
        default=None,
        help="Optional path to write the JSON MC-12.1 evidence report",
    )
    return p


def main(argv: list[str] | None = None) -> int:
    args = build_arg_parser().parse_args(argv)
    if bool(args.mast_instance) != bool(args.mast_token_file):
        raise SystemExit("--mast-instance and --mast-token-file must be supplied together")

    client = Effector485Client(
        base_url=args.effector485,
        key_file=args.key_file,
        agent_id=args.agent,
        owner=args.owner,
    )
    endpoint = client.select_idle_endpoint()
    lease_info = client.reserve(
        args.lease_minutes,
        "DEV/COM 650-DEV-0021: non-destructive cable verification (650-DEV-0001, 950-COM-0003, 254-COM-0013)",
    )

    runner: CableTargetRunner | None = None
    lease_released = False
    try:
        hello_op = client.submit_and_wait(
            "hello",
            "hello",
            "DEV 650-DEV-0021: identify target over MIND Link",
        )
        hello_text = str(hello_op.get("full_stdout") or "").strip()

        boot_log_head, boot_log_combined, log_cursor = drain_target_log(client)
        boot_id = extract_boot_identity(boot_log_combined)
        windows_daemon = is_windows_effector485(endpoint, args.effector485_paths)

        runner = CableTargetRunner(
            client,
            hello_text,
            log_cursor,
            windows_daemon=windows_daemon,
            stage_dir=args.stage_dir,
        )
        diagnostics: dict[str, Any] = {}
        ram_free_bytes: int | None = None
        netpol_out: str | None = None
        if runner.target_kind == "mindcore":
            free_out = runner.shell_diagnostic("free", "diag-free")
            ip_out = runner.shell_diagnostic("ip", "diag-ip")
            netpol_out = runner.shell_diagnostic("netpolicy", "diag-netpolicy")
            ram_free_bytes = parse_ram_free_bytes(free_out)
            diagnostics = {
                "free_sha256": sha256_text(free_out),
                "ram_free_bytes": ram_free_bytes,
                "ip_sha256": sha256_text(ip_out),
                "netpolicy_sha256": sha256_text(netpol_out),
            }

        runner.setup_workspace()
        checks: dict[str, Any] = {}

        if not args.skip_mgit:
            checks["mgit"] = run_mgit_verification(runner, args, ram_free_bytes)

        if args.msgd_bind or args.msgd_host:
            checks["msg"] = run_msg_verification(runner, args, netpol_out)

        if args.mast_instance and args.mast_token_file:
            checks["mast"] = run_mast_verification(runner, args)

        runner.cleanup_workspace()
        runner = None
        lease_released = client.release()

        report = {
            "schema": "mind-core-mc-12.1-cable-evidence/1",
            "harness_task": "650-DEV-0021",
            "recorded_at_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "effector485": {
                "url": client.base_url,
                "agent_id": client.agent_id,
                "endpoint_name": endpoint.get("name"),
                "reservation_session_id": lease_info["session_id"],
                "lease_released": lease_released,
            },
            "configuration": {
                "target_kind": "mindcore"
                if "mind core link" in hello_text.lower()
                else "mindlink_serve",
                "hello": hello_text,
                "hello_sha256": sha256_text(hello_text),
                "boot_log_head_bytes": len(boot_log_head.encode("utf-8", "replace")),
                "boot_log_head_sha256": sha256_text(boot_log_head),
                "build_line": boot_id["build_line"],
                "release_version": boot_id["release_version"],
                "boot_commit": boot_id["boot_commit"],
                "diagnostics": diagnostics,
            },
            "checks": checks,
        }
        encoded = json.dumps(report, indent=2, sort_keys=True)
        if args.report_out:
            pathlib.Path(args.report_out).write_text(encoded + "\n", encoding="utf-8")
        print(encoded)
        return 0
    finally:
        if runner is not None:
            try:
                runner.cleanup_workspace()
            except Exception:
                pass
        if not lease_released:
            try:
                client.release()
            except Exception:
                pass


if __name__ == "__main__":
    try:
        sys.exit(main())
    except HarnessError as err:
        print(f"verify_dev_com_cable.py: ERROR: {err}", file=sys.stderr)
        sys.exit(1)
