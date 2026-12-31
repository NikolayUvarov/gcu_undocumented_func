#!/usr/bin/env python3
"""Host test of the landing queue (scripts/land.py, AGENTS.md section 4): requests and answers, the gate's plan over
every group of scripts/ci_local.sh, its verdict, and a candidate built, pushed to `main` and announced on throwaway
repositories (no network, no Effector)."""
import contextlib
import importlib.util, json, os, pathlib, subprocess, sys, tempfile, unittest.mock

ROOT = pathlib.Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("land", ROOT / "scripts/land.py")
land = importlib.util.module_from_spec(spec)
spec.loader.exec_module(land)
ENV = {**os.environ, "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1", "GIT_AUTHOR_NAME": "test", "GIT_AUTHOR_EMAIL": "t@t",
       "GIT_COMMITTER_NAME": "test", "GIT_COMMITTER_EMAIL": "t@t"}
# The tests of the pool go by build times of their own; the first alone by those of the machines, which change with them.
MEASURED = dict(land.BUILD_SECONDS)
land.BUILD_SECONDS.clear()
land.BUILD_SECONDS.update({"i9": {"x86": 280}, "acc1": {"x86": 320, "aarch64": 500}, "acc2": {"x86": 380, "aarch64": 500}, "pcu": {"x86": 1200}})


def test_requests_and_answers():
    files = {
        "2026-10-21T1000Z-LNK-ready-link.md": "# x\n\n**Ready:** `claude/LNK-link` abc1234\n",
        "2026-10-21T1100Z-DRV-ready-hubs.md": "**Ready:** `claude/ASR-DRV` def5678 and more text\n",
        "2026-10-21T1200Z-LNK-ready-link-again.md": "**Ready:** claude/LNK-link 0123abcd\n",
        "2026-10-21T1300Z-KRN-landed-1.md": "**Landed:** `2026-10-21T1100Z-DRV-ready-hubs.md` — `claude/ASR-DRV`\n",
        "2026-10-21T1400Z-APP-a-note.md": "no request here\n",
    }
    requests, superseded = land.pending(files)
    assert requests == [("2026-10-21T1200Z-LNK-ready-link-again.md", "claude/LNK-link", "0123abcd")], requests
    assert superseded == ["2026-10-21T1000Z-LNK-ready-link.md"], superseded
    # A track takes its own request back; another track's line withdraws nothing.
    files["2026-10-21T1500Z-STO-ready-store.md"] = "**Ready:** `claude/STO-store` 1111111\n"
    files["2026-10-21T1510Z-STO-ready-tally.md"] = "**Ready:** `claude/STO-tally` 2222222\n"
    files["2026-10-21T1520Z-STO-withdrawn-store.md"] = "**From:** STO · **Withdraws:** `LANDING/2026-10-21T1500Z-STO-ready-store.md`\n"
    files["2026-10-21T1530Z-APP-withdrawn-tally.md"] = "**Withdraws:** `2026-10-21T1510Z-STO-ready-tally.md`\n"
    requests, _ = land.pending(files)
    assert [r[0] for r in requests] == ["2026-10-21T1200Z-LNK-ready-link-again.md", "2026-10-21T1510Z-STO-ready-tally.md"], requests


def test_a_failed_poll_is_said_and_the_operation_followed():
    # 000-KRN-0402: round 244's gate went silent when its polls failed after a container restart.
    import contextlib, io, tempfile
    with tempfile.NamedTemporaryFile("w") as key:
        os.environ["EFFECTOR_KEY_FILE"] = key.name
        effector = land.Effector()
    replies = iter([{"operations": []}, {"id": "op1", "status": "queued"}, OSError("proxy gone"), SystemExit("Effector GET: HTTP 401"),
                    {"id": "op1", "status": "completed", "result": {"exit_code": 0, "stdout": "ok"}}])
    def call(method, path, body=None, attempts=8):
        reply = next(replies)
        if isinstance(reply, BaseException):
            raise reply
        return reply
    effector.call = call
    out = io.StringIO()
    with contextlib.redirect_stdout(out), unittest_sleep():
        status, code, text = effector.run({"agent": "a", "run_as": None}, "true", 60, "landing gate t: a group", "k")
    assert (status, code, text) == ("completed", 0, "ok"), (status, code, text)
    lines = out.getvalue().splitlines()
    assert len(lines) == 2 and "proxy gone" in lines[0] and "HTTP 401" in lines[1], lines


def test_an_operation_sent_before_is_read_by_its_id():
    # 000-KRN-0455: round 261's gate, started again, had each repeat of a finished operation refused with HTTP 500.
    class Refused(land.Effector):
        def __init__(self, listed, after=()):
            self.listed, self.after, self.posts, self.ops = list(listed), list(after), 0, {o["id"]: o for o in [*listed, *after]}
        def call(self, method, path, body=None, headers=None, attempts=8):
            if method == "POST":
                self.posts += 1; self.listed += self.after
                raise SystemExit("Effector POST /api/v1/operations: HTTP 500")
            if "?id=" in path:
                return self.ops[path.split("?id=")[1]]
            assert "agent_id=a&" in path, path
            return {"operations": [{k: v for k, v in o.items() if k != "result"} for o in self.listed]}
    def op(oid, key, command):
        return {"id": oid, "idempotency_key": key, "parameters": {"command": command}, "status": "completed", "result": {"exit_code": 0, "stdout": oid}}
    machine, out = {"agent": "a", "run_as": None}, __import__("io").StringIO()
    others = [op("other-key", "k2", "true"), op("other-command", "k", "false")]
    with contextlib.redirect_stdout(out), unittest_sleep():
        effector = Refused([*others, op("mine", "k", "true")])
        assert effector.run(machine, "true", 60, "landing gate t: a group", "k") == ("completed", 0, "mine") and effector.posts == 0
        # Its first attempt was taken and the answer lost: the refused repeats end in the operation itself.
        effector = Refused(others, after=[op("lost-answer", "k", "true")])
        assert effector.run(machine, "true", 60, "landing gate t: a group", "k") == ("completed", 0, "lost-answer") and effector.posts == 1
        # Nothing sent under this key with this command: the refusal stands, and the gate counts the group as not run.
        effector = Refused(others)
        gate = land.Gate("a" * 40, "t", effector, pathlib.Path(os.devnull), exact=True)
        assert gate.submit(machine, "true", 60, "landing gate t: a group", "k") == ("error", None, "Effector POST /api/v1/operations: HTTP 500")
    assert out.getvalue().count("was sent before: followed") == 2, out.getvalue()


@contextlib.contextmanager
def unittest_sleep():
    real, land.time.sleep = land.time.sleep, lambda seconds: None
    try:
        yield
    finally:
        land.time.sleep = real


def test_text_only():
    for path in ("AGENTS.md", "issues/README.md", "issues-done/x.done.md", "issues-done/307-STO-0019-x.done", "docs/effector.md", "issues-audit/a.md", "knowledge/10-gate-suites-beside-builds.md"):
        assert land.text_only(path), path
    for path in ("scripts/land.py", "issues-audit/repro/x.md", "issues-audit/repro/x.done", "THIRD_PARTY.md", "kernel/src/main.rs", "docs/figure.png", "LICENSE-MIT", "knowledge/figure.png"):
        assert not land.text_only(path), path


def test_the_builds_come_first_and_a_group_alone_runs_once():
    # 000-KRN-0422: the gate runs only as a pool, and the pool's own test checks that each group runs once.
    parts = land.ci_groups(ROOT)
    expected = {g for groups in parts.values() for g in groups}
    assert "x86: AVX state" in expected and "aarch64: NVMe boot disk" in expected, expected
    assert not hasattr(land, "PRESETS") and not hasattr(land, "plan")
    part_of = {g: p for p, gs in parts.items() for g in gs}
    assert [g for _, g in land.builds_for({"host"}, part_of)] == ["build (x86)", "build (x86 test programs)"]
    runs = [g for _, g in land.runs_for([("x86", "x86: AVX state"), ("x86", "x86: AVX state, one CPU"), ("x86", "x86: no PIT")])]
    assert runs == ["x86: AVX state", "x86: no PIT"], runs


def test_summary_and_verdict():
    out = "PASS  x86: AVX state\nPASS   42s      x86: AVX state\nPASS   33s      x86: AVX state, one CPU\nFAIL   1320s    x86: keys, shell, tools\n"
    assert land.parse_summary(out) == [("PASS", 42, "x86: AVX state"), ("PASS", 33, "x86: AVX state, one CPU"), ("FAIL", 1320, "x86: keys, shell, tools")]
    r = lambda g, s: {"group": g, "state": s}
    assert land.verdict(["a", "b"], [r("a", "PASS"), r("b", "FAIL"), r("b", "PASS")]) == (True, [])
    assert land.verdict(["a", "b"], [r("a", "PASS")])[1] == ["b: not run"]
    assert land.verdict(["a"], [r("a", "FAIL"), r("a", "FAIL"), r("a", "PASS")])[1] == ["a: failed 2 times"]
    assert land.verdict(["a"], [r("a", "PASS"), r("a", "ERROR")])[1] == ["a: ERROR"]



def test_a_group_past_its_limit_ends_with_its_processes_and_a_fail_row():
    import subprocess, tempfile, time
    with tempfile.TemporaryDirectory() as temp:
        mark, pids = f"{temp}/limit", f"{temp}/pids"
        # A group that hangs with a child of its own, as a QEMU under a suite would (000-KRN-0210).
        hung = f"sh -c 'sleep 600 & echo $! > {pids}; echo $$ >> {pids}; wait'"
        started = time.monotonic()
        out = subprocess.run(["sh", "-c", land.bounded(hung, 2, "x86: a group", mark)], capture_output=True, text=True, timeout=60).stdout
        assert time.monotonic() - started < 20
        assert land.parse_summary(out) == [("FAIL", 2, "x86: a group")], out
        time.sleep(.5)
        for pid in open(pids).read().split():
            assert not os.path.exists(f"/proc/{pid}") or "zombie" in open(f"/proc/{pid}/status").read(), pid
        # One that ends in time: no row, and its watchdog goes at once.
        started = time.monotonic()
        out = subprocess.run(["sh", "-c", land.bounded("true", 30, "x86: a group", mark)], capture_output=True, text=True, timeout=60).stdout
        assert out == "" and time.monotonic() - started < 10 and not os.path.exists(mark), out


def test_a_failed_build_stops_its_lane():
    class Effector:
        def __init__(self): self.commands = []
        def run(self, machine, command, timeout, reason, key, queue_ttl=None):
            self.commands.append(command)
            group = command.split('--group "')[1].split('"')[0]
            return ("completed", 0, "") if group == "build (x86)" else ("completed", 0, f"PASS   5s       {group}\n")
    gate = land.Gate("a" * 40, "t", Effector(), pathlib.Path(os.devnull))
    gate.trees.add("i9")
    gate.lane_run("i9", [("host", "build (x86)"), ("x86", "build (x86 test programs)"), ("x86", "x86: keys, shell, tools"), ("host", "host tests")])
    states = {r["group"]: r["state"] for r in gate.results}
    assert states == {"build (x86)": "ERROR", "build (x86 test programs)": "ERROR", "x86: keys, shell, tools": "ERROR", "host tests": "PASS"}, states
    assert "MIND_SSHD=/bin/true" in gate.effector.commands[0] and "MIND_SSHD" not in gate.effector.commands[-1]


def test_a_pool_takes_the_longest_first():
    parts = land.ci_groups(ROOT)
    part_of = {g: p for p, gs in parts.items() for g in gs}
    builds = {g for names in land.BUILDS.values() for g in names}
    queue = [(part_of[g], g) for g in part_of if g not in builds]
    for pool, lanes in land.POOLS.items():
        with unittest.mock.patch.object(land, "BUILD_SECONDS", MEASURED):
            taken, minutes, left = land.simulate(lanes, queue, land.SECONDS)
        # Under four hours by the times of 2026-12-29 to 31: the suites and the builds have grown (000-KRN-0487).
        assert not left and 0 < minutes < 240, (pool, left, minutes)
        assert sorted(g for gs in taken.values() for g in gs) == sorted(g for _, g in queue), pool  # each group once
        for lane, groups in taken.items():
            assert all(part_of[g] in land.POOL_PARTS[lane.split("-")[0]] for g in groups), (pool, lane, groups)
    queue = [("x86", "a"), ("aarch64", "b"), ("host", "c")]
    assert land.pick(queue, "acc1", {"x86"}, {"a": 100, "b": 400, "c": 900}) == ("aarch64", "b")  # the host part: x32-128
    assert land.pick(queue, "x32-2", {"x86"}, {"a": 100, "b": 400, "c": 900}) == ("host", "c")
    # 000-KRN-0419: PCU builds no aarch64 image, and takes no 16-CPU guest.
    assert land.pick(queue, "pcu", set(), {"a": 700, "b": 1}) == ("x86", "a")
    assert land.pick([("x86", "x86: 16 CPUs"), ("x86", "b")], "pcu", set(), {"x86: 16 CPUs": 100, "b": 1}) == ("x86", "b")
    # 000-KRN-0419: the quick checks before the longest, where a lane can run them.
    quick = [("host", "host tests"), ("host", "NRL checks"), ("host", "models (TLC)"), ("x86", "x86: a")]
    times = {"host tests": 1500, "NRL checks": 52, "models (TLC)": 201, "x86: a": 900}
    assert land.pick(quick, "x32", {"x86"}, times) == ("host", "NRL checks")
    assert land.pick(quick[2:], "x32", {"x86"}, times) == ("host", "models (TLC)")
    assert land.pick(quick, "acc1", {"x86"}, times) == ("x86", "x86: a")  # no host part there
    assert land.pick(queue, "acc2", set(), {"a": 900, "b": 1}, broken={"x86"}) == ("aarch64", "b")
    # 000-KRN-0227: a group kept off a machine goes to another lane, whichever is longest there.
    kept = [("x86", "x86: network"), ("x86", "short")]
    times = {"x86: network": 900, "short": 10}
    assert land.pick(kept, "x32", {"x86"}, times) == ("x86", "short") == land.pick(kept, "x32-2", {"x86"}, times)
    assert land.pick(kept, "acc1", {"x86"}, times) == ("x86", "x86: network")
    # 000-KRN-0296: i9's raw TSC is not WSL2's clock, so neither group that holds the guest's clock to the host's goes there.
    assert land.pick(kept, "i9", {"x86"}, times) == ("x86", "short")
    assert land.pick([("x86", "x86: TSC measured again"), ("x86", "short")], "i9", {"x86"}, {"x86: TSC measured again": 60, "short": 10}) == ("x86", "short")
    assert land.pick(queue, "i9", set(), {}, broken={"x86"}) is None
    # 000-KRN-0331, then 000-KRN-0419: PCU takes no aarch64 group at all; another lane does.
    for name in ("aarch64: an update through the link", "aarch64: the cable with no words"):
        link = [("aarch64", name), ("aarch64", "b")]
        assert land.pick(link, "pcu", {"aarch64"}, {name: 1800, "b": 1}) is None
        assert land.pick(link, "x32-2", {"aarch64"}, {name: 1800, "b": 1}) == ("aarch64", name)
    # A machine Effector lists as off gives no lane (round 47).
    endpoints = [{"id": land.MACHINES["x32"]["agent"], "online": True}, {"id": land.MACHINES["acc1"]["agent"], "online": False, "last_seen": "20:07"}]
    assert land.online_lanes(["x32", "x32-2", "acc1", "pcu"], endpoints) == (["x32", "x32-2"], {"acc1": "20:07", "pcu": "never"})
    # Each machine's load once, before the gate; and how long each lane worked, after it.
    endpoints[0]["load"] = {"cpu_cores": 16, "load_percent": 7.8}
    assert land.machine_loads(["x32", "x32-2", "pcu"], endpoints) == {"x32": "16 cores, 8% busy", "pcu": "? cores, load unknown"}
    assert "pcu" in land.KEPT_OFF["x86: an update from the previous release"]  # it builds that release too: an hour there
    assert "pcu" in land.KEPT_OFF["x86: reproducible build"]  # two builds from nothing: more than two hours there (round 258)
    assert "pcu" in land.KEPT_OFF["x86: Secure Boot with our keys"]  # no python3-virt-firmware there (round 260)
    assert "pcu" in land.KEPT_OFF["x86: services, storage, audio"]  # too slow for play's large cover (2026-12-31)
    gate = (ROOT / "scripts/ci_local.sh").read_text(encoding="utf-8")
    assert not [name for name in land.KEPT_OFF if f'"{name}|' not in gate]  # a group renamed there is kept off nothing
    results = [{"lane": "x32", "seconds": 600}, {"lane": "x32", "seconds": 300}, {"lane": "pcu", "seconds": 120}, {"lane": "-", "seconds": 0}]
    assert land.lane_minutes(results) == {"x32": (15, 2), "pcu": (2, 1)}


def test_a_pool_goes_by_each_machines_pace():
    # 000-KRN-0483. The end of a pool whose work is shared out exactly: two lanes free at 0 and 100, then a third at 1000.
    x = lambda *names: [("x86", name) for name in names]
    times = {"long": 900, "mid": 400, "short": 100}
    assert land.pool_end(x("long", "short"), {"x32": 0, "acc1": 100}, times, {}) == 550
    assert land.pool_end(x("long", "short"), {"x32": 0, "acc1": 100, "acc2": 1000}, times, {}) == 550
    assert land.pool_end(x("long", "short"), {"x32": 0, "acc1": 100}, times, {"acc1": 2}) == 700  # 700 s of x32's, 300 of acc1's
    # A lane takes the longest it ends by then; a slow one leaves the rest to a faster one, unless there is none.
    built, pace = {"x86", "aarch64"}, {"pcu": 2}
    assert land.pick(x("long", "mid", "short"), "pcu", built, times, lanes={"pcu": 0, "acc1": 0}, pace=pace) == ("x86", "mid")
    assert land.pick(x("long"), "pcu", built, times, lanes={"pcu": 0, "acc1": 300}, pace=pace) is None
    assert land.pick(x("long"), "acc1", built, times, lanes={"pcu": 0, "acc1": 300}, pace=pace) == ("x86", "long")
    assert land.pick(x("long"), "pcu", built, times, lanes={"pcu": 0}, pace=pace) == ("x86", "long")
    assert land.pick(x("x86: an update from the previous release"), "acc2", built, {}, lanes={"acc2": 0, "pcu": 0}, pace={"acc2": 3}) is not None  # kept off PCU
    assert land.pick(x("long"), "acc2", built, times, lanes={"acc2": 0, "acc1": 0}, pace={}) == ("x86", "long")  # as fast as the others
    # A build that is still to come counts: 380 s of acc-2's leave room for the short one alone.
    assert land.pick(x("long", "mid", "short"), "acc2", set(), times, lanes={"acc2": 0, "acc1": 0}, pace={"acc2": 1.1}) == ("x86", "short")
    # Lanes of one pace start with the longest, whenever it ends.
    assert land.pick(x("long", "short"), "acc2", built, times, lanes={"acc2": 0, "acc1": 0}, pace={}) == ("x86", "long")
    # Machines of 1, 1.5 and 3 times a group's time beside the gate's four lanes: each group once, no lane long after the rest.
    parts = land.ci_groups(ROOT)
    queue = [(p, g) for p, gs in parts.items() for g in gs if g not in {b for names in land.BUILDS.values() for b in names}]
    lanes, pace = ["acc1", "acc2", "x32", "x32-2", "pcu", "i9"], {"pcu": 3, "i9": 1.5}
    taken, minutes, left = land.simulate(lanes, queue, land.SECONDS, pace)
    alone = land.simulate(lanes[:4], queue, land.SECONDS, pace)[1]
    assert not left and minutes < alone and sorted(g for gs in taken.values() for g in gs) == sorted(g for _, g in queue), (minutes, alone, left)
    # The paces from the gates' records: the median over groups of a machine's time beside all machines'; too few say nothing.
    with tempfile.TemporaryDirectory() as temp:
        row = lambda group, lane, seconds, state="PASS": {"group": group, "lane": lane, "seconds": seconds, "state": state}
        results = [row(f"x86: {n}", lane, s) for n in range(5) for lane, s in (("acc1", 100), ("x32-2", 100), ("i9", 150), ("pcu", 300))]
        results += [row("build (x86)", "acc1", 5000), row("x86: 0", "acc1", 9000, "FAIL"), row("x86: 1", "acc2", 700), row("x86: quick", "acc1", 9), row("x86: gone", "-", 0, "ERROR")]
        record = pathlib.Path(temp) / "gate-1.json"
        record.write_text(json.dumps({"expected": ["a"], "results": results}))
        (pathlib.Path(temp) / "gate-1-leases.json").write_text("{}")
        assert land.paces(temp) == {**land.PACE, "acc1": 0.8, "x32": 0.8, "i9": 1.2, "pcu": 2.4}, land.paces(temp)
        assert land.paces(pathlib.Path(temp) / "none") == land.PACE
        record.write_text(json.dumps({"expected": ["a"], "results": [*results, row("build (x86)", "acc1", 3), row("build (x86 test programs)", "acc1", 200), row("build (x86)", "pcu", 900)]}))
        assert land.build_times(temp) == {"acc1": {"x86": 5200}, "pcu": {}}, land.build_times(temp)
        assert land.estimates(temp, ["a"])["x86: 1"] == 700 and "x86: 1" not in land.estimates(temp, ["b"])
    # The suites have grown since the oldest gate: a machine that joined later is measured by the last gates alone (000-KRN-0485).
    with tempfile.TemporaryDirectory() as temp:
        for gate in range(land.PACE_GATES + 1):
            record = pathlib.Path(temp) / f"gate-{gate}.json"
            record.write_text(json.dumps({"expected": ["a"], "results": [row(f"x86: {n}", lane, s) for n in range(5) for lane, s in ([("acc1", 100)] * 9 if gate == 0 else [("acc1", 200), ("i9", 200)])]}))
            os.utime(record, (1e9 + gate, 1e9 + gate))
        assert land.paces(temp)["i9"] == 1, land.paces(temp)


def test_a_slow_lane_takes_what_a_lost_faster_one_leaves():
    # 000-KRN-0483: PCU leaves the long group to acc1, whose build then fails; PCU looks again and runs it.
    class Effector:
        def __init__(self): self.ran, self.asked = [], __import__("threading").Event()
        def run(self, machine, command, timeout, reason, key, queue_ttl=None):
            lane, group = reason.split(" on ")[-1], command.split('--group "')[1].split('"')[0].lstrip("=")
            self.ran.append((lane, group))
            failed = lane == "acc1" and group == "build (x86)" and self.asked.wait(30)
            return "completed", 0, f"{'FAIL' if failed else 'PASS'}   5s       {group}\n"
    part_of = {"build (x86)": "host", "build (x86 test programs)": "x86", "x86: long": "x86", "x86: short": "x86"}
    kept, land.LOOK_AGAIN = land.LOOK_AGAIN, .05
    real = land.pick
    def pick(queue, lane, *args, **named):
        entry = real(queue, lane, *args, **named)
        if lane == "pcu" and entry is None: gate.effector.asked.set()  # it left the long one
        return entry
    try:
        with tempfile.TemporaryDirectory() as temp, contextlib.redirect_stdout(open(os.devnull, "w")):
            gate = land.Gate("a" * 40, "t", Effector(), pathlib.Path(os.devnull), exact=True)
            gate.trees.update({"acc1", "pcu"}); gate.pace = {"pcu": 4}
            gate.rerun_lane = "pcu"
            land.pick = pick
            gate.pool(["acc1", "pcu"], [("x86", "x86: long"), ("x86", "x86: short")], part_of, {"x86: long": 3000, "x86: short": 60}, pathlib.Path(temp) / "taken.json")
    finally:
        land.pick, land.LOOK_AGAIN = real, kept
    assert ("pcu", "x86: long") in gate.effector.ran and ("acc1", "x86: long") not in gate.effector.ran, gate.effector.ran
    assert {r["group"] for r in gate.results if r["state"] == "PASS"} >= {"x86: long", "x86: short"}, gate.results


def test_a_pool_gives_a_failed_builds_groups_to_another_lane():
    class Effector:
        def __init__(self, wait=True):
            threading = __import__("threading")
            self.commands, self.lock, self.pcu_failed = [], threading.Lock(), threading.Event()
            if not wait: self.pcu_failed.set()
        def run(self, machine, command, timeout, reason, key, queue_ttl=None):
            group = command.split('--group "')[1].split('"')[0]
            lane = reason.split(" on ")[-1]
            if lane == "acc1":  # acc1 holds one group while PCU takes the other and fails its build, whatever the threads' order
                assert self.pcu_failed.wait(30), "PCU never failed its build"
            with self.lock: self.commands.append((lane, group))
            failed = group == "=build (x86)" and lane == "pcu"
            if failed: self.pcu_failed.set()
            return "completed", 0, f"{'FAIL' if failed else 'PASS'}   5s       {group[1:]}\n"
    part_of = {"build (x86)": "host", "build (x86 test programs)": "x86", "build (aarch64)": "aarch64",
               "x86: a": "x86", "x86: b": "x86", "aarch64: c": "aarch64", "aarch64: d": "aarch64"}
    queue = [(p, g) for g, p in part_of.items() if not g.startswith("build")]
    times = {"aarch64: c": 900, "aarch64: d": 800, "x86: a": 50, "x86: b": 40}
    with tempfile.TemporaryDirectory() as temp, contextlib.redirect_stdout(open(os.devnull, "w")):
        taken_path = pathlib.Path(temp) / "taken.json"
        gate = land.Gate("a" * 40, "t", Effector(), pathlib.Path(os.devnull), exact=True)
        gate.trees.update({"acc1", "pcu"})
        gate.pool(["acc1", "pcu"], list(queue), part_of, times, taken_path)
        passed = {r["group"] for r in gate.results if r["state"] == "PASS" and not r["group"].startswith("build")}
        assert passed == {g for _, g in queue} and gate.red is None, gate.results
        ran = [(lane, g) for lane, g in gate.effector.commands]
        assert ("pcu", "=build (x86)") in ran and not any(lane == "pcu" and not g.startswith("=build") for lane, g in ran), ran
        # 000-KRN-0419: the failed build ran again alone on the other lane, and passed there.
        assert [r["state"] for r in gate.results if r["group"] == "build (x86)" and r["lane"] == "acc1"][-1] == "PASS", gate.results
        taken = json.loads(taken_path.read_text())
        assert sorted(taken["acc1"]) == sorted(g for _, g in queue) and not taken.get("pcu"), taken
        # Started again on the same candidate, each lane first takes what it took before, in order: the same keys.
        again = land.Gate("a" * 40, "t", Effector(wait=False), pathlib.Path(os.devnull), exact=True)
        again.trees.update({"acc1", "pcu"})
        again.pool(["acc1", "pcu"], list(queue), part_of, {}, taken_path)
        assert [g for lane, g in again.effector.commands if lane == "acc1" and not g.startswith("=build")] == ["=" + g for g in taken["acc1"]]
        # Started again with acc1 off: the groups acc1 took go back to the queue, and PCU and acc2 run them (r249b).
        third = land.Gate("a" * 40, "t", Effector(wait=False), pathlib.Path(os.devnull), exact=True)
        third.trees.update({"acc2", "pcu"})
        third.pool(["acc2", "pcu"], list(queue), part_of, {}, taken_path)
        passed = {r["group"] for r in third.results if r["state"] == "PASS" and not r["group"].startswith("build")}
        assert passed == {g for _, g in queue}, third.results
        assert "acc1" not in json.loads(taken_path.read_text()), taken_path.read_text()
        # Started again with acc1 on, but without its tree: its groups go back to the queue in the pool (000-KRN-0455).
        taken_path.write_text(json.dumps(taken))
        fourth = land.Gate("a" * 40, "t", Effector(wait=False), pathlib.Path(os.devnull), exact=True)
        fourth.trees.update({"acc2", "pcu"}); fourth.tree = lambda name: __import__("time").sleep(.3) or False  # the others have found the queue empty by then
        fourth.pool(["acc1", "acc2", "pcu"], list(queue), part_of, {}, taken_path)
        passed = {r["group"]: r["lane"] for r in fourth.results if r["state"] == "PASS" and not r["group"].startswith("build")}
        assert set(passed) == {g for _, g in queue} and "acc1" not in passed.values(), fourth.results
        assert "acc1" not in json.loads(taken_path.read_text()), taken_path.read_text()


def test_a_failed_group_runs_again_alone_and_a_second_failure_stops_the_gate():
    # 000-KRN-0419 (the maintainer, 2026-12-19): no group starts while a failed one waits for its run alone; a second
    # failure ends the gate red at once, with the rest unrun.
    threading = __import__("threading")
    class Effector:
        def __init__(self, fails):
            self.fails, self.commands, self.lock, self.running, self.alone = fails, [], threading.Lock(), {}, []
        def run(self, machine, command, timeout, reason, key, queue_ttl=None):
            group = command.split('--group "')[1].split('"')[0][1:]
            lane = reason.split(" on ")[-1]
            with self.lock:
                agent = machine["agent"]; self.running[agent] = self.running.get(agent, 0) + 1; self.commands.append((lane, group))
                runs = sum(1 for _, g in self.commands if g == group)
                if group == "x86: bad" and runs > 1: self.alone.append(self.running[agent])
            __import__("time").sleep(1 if group == "x86: long" else 0.05)
            with self.lock: self.running[agent] -= 1; self.commands.append((lane, f"end of {group}"))
            failed = group == "x86: bad" and runs <= self.fails
            return "completed", 0, f"{'FAIL' if failed else 'PASS'}   5s       {group}\n"
    part_of = {"build (x86)": "host", "build (x86 test programs)": "x86", **{f"x86: {c}": "x86" for c in "abcdefgh"}, "x86: bad": "x86"}
    queue = [(p, g) for g, p in part_of.items() if not g.startswith("build")]
    times = {"x86: bad": 999, **{f"x86: {c}": 10 for c in "abcdefgh"}}
    expected = [g for _, g in queue]
    with tempfile.TemporaryDirectory() as temp, contextlib.redirect_stdout(open(os.devnull, "w")):
        for fails, red in ((1, None), (9, "x86: bad")):
            gate = land.Gate("a" * 40, "t", Effector(fails), pathlib.Path(os.devnull), exact=True)
            gate.trees.update({"acc1", "acc2"}); gate.rerun_lane = "acc2"
            gate.pool(["acc1", "acc2"], list(queue), part_of, times, pathlib.Path(temp) / f"taken-{fails}.json")
            assert gate.red == red, (fails, gate.red, gate.results)
            states = [r["state"] for r in gate.results if r["group"] == "x86: bad"]
            assert states == (["FAIL", "PASS"] if red is None else ["FAIL", "FAIL"]), states
            assert gate.effector.alone and set(gate.effector.alone) == {1}, gate.effector.alone  # nothing beside it on its machine
            green, problems = land.verdict(expected, gate.results)
            if red is None:
                assert green, problems
            else:
                assert not green and any("not run" in p for p in problems), problems
        # 000-KRN-0487: it does not wait for the other machines' groups, and a machine with two lanes is quiet only when both are.
        for lanes, long_on, where in ((["acc1", "acc2"], "acc2", "acc1"), (["x32", "x32-2", "acc1"], "x32", "acc1")):
            gate = land.Gate("a" * 40, "t", Effector(1), pathlib.Path(os.devnull), exact=True)
            gate.trees.update(lanes); gate.rerun_lane = lanes[1]
            gate.ready.update({lane: {"x86"} for lane in lanes})
            taken = pathlib.Path(temp) / f"taken-long-{len(lanes)}.json"
            bad_on = next(lane for lane in reversed(lanes) if lane not in (long_on, where)) if len(lanes) > 2 else where
            taken.write_text(json.dumps({long_on: ["x86: long"], bad_on: ["x86: bad"]}))
            parts = {**part_of, "x86: long": "x86"}
            gate.pool(lanes, [("x86", "x86: long"), *queue], parts, {**times, "x86: long": 2000}, taken)
            said = gate.effector.commands
            again = [n for n, (_, g) in enumerate(said) if g == "x86: bad"][1]
            assert gate.red is None and said[again][0] == where and again < said.index((long_on, "end of x86: long")), said
            assert not any(g.startswith("x86: ") and g != "x86: bad" for _, g in said[said.index((bad_on, "end of x86: bad")) + 1:again]), said


def test_a_lane_sends_its_work_under_a_reservation_it_renews_and_releases():
    # 000-KRN-0419: one queue's lease per lane, its session and PIN with each operation, kept in a 0600 file for a gate
    # started again, renewed rather than taken anew, released when the lane is done; the PIN is never printed.
    class Effector:
        def __init__(self, kept=None):
            self.kept, self.calls, self.leases = kept, [], []
        def reserve(self, machine):
            self.calls.append(("reserve", machine["agent"])); return ("R-NEW", "PIN-NEW-SECRET")
        def renew(self, machine, lease):
            self.calls.append(("renew", lease[0])); return lease[0] == self.kept
        def release(self, machine, lease):
            self.calls.append(("release", lease[0]))
        def run(self, machine, command, timeout, reason, key, queue_ttl=None, lease=None):
            group = command.split('--group "')[1].split('"')[0][1:]
            self.leases.append((group, lease, timeout))
            return "completed", 0, f"PASS   5s       {group}\n"
    part_of = {"build (x86)": "host", "build (x86 test programs)": "x86", "x86: a": "x86"}
    out = __import__("io").StringIO()
    with tempfile.TemporaryDirectory() as temp, contextlib.redirect_stdout(out):
        for kept, session in ((None, "R-NEW"), ("R-OLD", "R-OLD")):
            gate = land.Gate("a" * 40, "t", Effector(kept), pathlib.Path(os.devnull), exact=True)
            gate.trees.add("acc1")
            gate.leases_path = pathlib.Path(temp) / "leases.json"
            if kept:
                gate.leases = {"acc1": [kept, "PIN-OLD-SECRET"]}
            gate.pool(["acc1"], [("x86", "x86: a")], part_of, {}, pathlib.Path(temp) / "taken.json")
            assert gate.effector.leases and all(lease and lease[0] == session and timeout == land.GRACE for _, lease, timeout in gate.effector.leases), gate.effector.leases
            assert ("release", session) in gate.effector.calls, gate.effector.calls
            assert ("reserve", land.MACHINES["acc1"]["agent"]) in gate.effector.calls if not kept else ("renew", kept) in gate.effector.calls
            assert json.loads(gate.leases_path.read_text()) == {} and gate.leases_path.stat().st_mode & 0o777 == 0o600
    assert "SECRET" not in out.getvalue(), out.getvalue()


def test_two_lanes_of_one_machine_build_before_either_runs_a_suite():
    # 000-KRN-0397: rounds 243d and 243e, x86 boot on x32-2 while x32 built the aarch64 image beside it.
    class Effector:
        def __init__(self):
            threading = __import__("threading")
            self.events, self.lock = [], threading.Lock()
        def run(self, machine, command, timeout, reason, key, queue_ttl=None):
            group, lane = command.split('--group "')[1].split('"')[0][1:], reason.split(" on ")[-1]
            with self.lock: self.events.append(("start", lane, group))
            time.sleep(.2 if lane == "x32" and group.startswith("build") else .4 if lane == "acc1" and not group.startswith("build") else .01)
            with self.lock: self.events.append(("end", lane, group))
            return "completed", 0, f"PASS   5s       {group}\n"
    time = __import__("time")
    part_of = {"build (x86)": "host", "build (x86 test programs)": "x86", "build (aarch64)": "aarch64",
               "host tests": "host", "x86: a": "x86", "x86: b": "x86", "aarch64: c": "aarch64", "aarch64: d": "aarch64"}
    queue = [(p, g) for g, p in part_of.items() if not g.startswith("build")]
    with tempfile.TemporaryDirectory() as temp:
        gate = land.Gate("a" * 40, "t", Effector(), pathlib.Path(os.devnull), exact=True)
        gate.trees.update({"x32", "x32-2", "acc1"})
        gate.pool(["x32", "x32-2", "acc1"], list(queue), part_of, {"host tests": 900, "aarch64: c": 800, "x86: a": 50}, pathlib.Path(temp) / "taken.json")
        events = gate.effector.events
        assert {r["group"] for r in gate.results if r["state"] == "PASS"} >= {g for _, g in queue}, gate.results
        for lane in ("x32", "x32-2"):  # each builds both images, the x86 one first
            builds = [g for kind, l, g in events if kind == "start" and l == lane and g.startswith("build")]
            assert builds == ["build (x86)", "build (x86 test programs)", "build (aarch64)"], (lane, builds)
        # No suite starts on x32's machine before the last build there has ended.
        last_build = max(i for i, (kind, l, g) in enumerate(events) if kind == "end" and l.startswith("x32") and g.startswith("build"))
        first_suite = min(i for i, (kind, l, g) in enumerate(events) if kind == "start" and l.startswith("x32") and not g.startswith("build"))
        assert last_build < first_suite, events
        # A machine with one lane builds an image only when it takes one of its groups.
        acc1 = [g for kind, l, g in events if kind == "start" and l == "acc1"]
        for arch, build in (("x86", "build (x86)"), ("aarch64", "build (aarch64)")):
            assert (build in acc1) == any(land.BUILT_BY[part_of[g]] == arch for g in acc1 if not g.startswith("build")), acc1
    # A lane that has no tree lets the other lane of its machine go on at once.
    gate = land.Gate("a" * 40, "t", Effector(), pathlib.Path(os.devnull))
    gate.building = {"x32": {"x32", "x32-2"}}
    gate.built_first("x32-2", wait=False)
    gate.built_first("x32", wait=True)
    assert gate.building == {"x32": set()}
    taken, minutes, left = land.simulate(["x32", "x32-2"], queue, {})
    assert not left and all(taken.values()), taken


def test_a_tree_waits_for_an_earlier_runs_operations_in_its_clone():
    old, other, mine = ({"id": i, "reason": f"{land.TRACK} landing gate {tag}: x86: a on {lane}"}
                        for i, tag, lane in (("1", "land-old", "x32"), ("2", "land-old", "x32-2"), ("3", "land-new", "x32")))

    class Effector:
        def __init__(self):
            self.views, self.runs = [[old, other, mine], [other, mine]], []  # the earlier run's group on x32 ends after one look
        def active(self, machine):
            return self.views.pop(0) if len(self.views) > 1 else self.views[0]
        def run(self, machine, command, timeout, reason, key, queue_ttl=None):
            self.runs.append((len(self.views), reason))
            return "completed", 0, "TREE " + "a" * 40
    sleep, land.time.sleep = land.time.sleep, lambda seconds: None
    try:
        gate = land.Gate("a" * 40, "land-new", Effector(), pathlib.Path(os.devnull))
        assert gate.tree("x32") and gate.effector.runs == [(1, f"{land.TRACK} landing gate land-new: the tree on x32")], gate.effector.runs
        assert gate.earlier("x32-2") == ["2"] and gate.earlier("x32") == []
    finally:
        land.time.sleep = sleep


def git(*args, cwd):
    return subprocess.run(["git", *args], cwd=cwd, env=ENV, capture_output=True, text=True, check=True).stdout.strip()


def commit(repo, path, text, message):
    (repo / path).parent.mkdir(parents=True, exist_ok=True)
    (repo / path).write_text(text)
    git("add", path, cwd=repo)
    git("commit", "-q", "-m", message, cwd=repo)
    return git("rev-parse", "HEAD", cwd=repo)


def run_land(repo, work, *args, ok=True):
    env = {**ENV, "LAND_REPO": str(repo), "LAND_WORK": str(work), "LAND_TRACK": "KRN", "LAND_TRAILER": "Trailer: test"}
    r = subprocess.run([sys.executable, str(ROOT / "scripts/land.py"), *args], env=env, capture_output=True, text=True)
    assert (r.returncode == 0) == ok, (args, r.returncode, r.stdout, r.stderr)
    return r.stdout + r.stderr


def test_candidate_push_and_announce():
    with tempfile.TemporaryDirectory() as temp:
        temp = pathlib.Path(temp)
        origin, repo, work = temp / "origin.git", temp / "repo", temp / "work"
        git("init", "-q", "--bare", str(origin), cwd=temp)
        git("init", "-q", "-b", "main", str(repo), cwd=temp)
        git("remote", "add", "origin", str(origin), cwd=repo)
        commit(repo, "x.txt", "base\n", "base")
        git("push", "-q", "origin", "main", cwd=repo)
        shas = {}
        for branch, path, text in (("claude/A", "a.txt", "a\n"), ("claude/B", "b.txt", "b\n"), ("claude/C", "x.txt", "c\n")):
            git("checkout", "-q", "-b", branch, "main", cwd=repo)
            shas[branch] = commit(repo, path, text, branch)
            git("push", "-q", "origin", branch, cwd=repo)
        git("checkout", "-q", "main", cwd=repo)
        commit(repo, "x.txt", "main moved\n", "main moves")
        git("push", "-q", "origin", "main", cwd=repo)
        git("checkout", "-q", "--orphan", "internal-dev-messages", cwd=repo)
        git("rm", "-q", "-rf", ".", cwd=repo)
        for n, branch in enumerate(("claude/A", "claude/B", "claude/C")):
            commit(repo, f"LANDING/2026-10-21T10{n}0Z-T{n}-ready-x.md", f"**Ready:** `{branch}` {shas[branch]}\n", f"request {n}")
        git("push", "-q", "origin", "internal-dev-messages", cwd=repo)
        git("checkout", "-q", "main", cwd=repo)

        assert "claude/C" in run_land(repo, work, "queue")
        run_land(repo, work, "candidate")
        state = json.loads((work / "candidate.json").read_text())
        assert [e["branch"] for e in state["landed"]] == ["claude/A", "claude/B"], state
        assert [e["branch"] for e in state["returned"]] == ["claude/C"] and "conflict" in state["returned"][0]["why"], state
        tree = work / "candidate"
        assert (tree / "a.txt").exists() and (tree / "b.txt").exists() and (tree / "x.txt").read_text() == "main moved\n"
        assert "Trailer: test" in git("log", "-1", "--format=%B", cwd=tree)

        assert "no green gate" in run_land(repo, work, "push", ok=False)
        candidate = state["candidate"]
        (work / f"gate-{candidate[:12]}.json").write_text(json.dumps({"commit": candidate, "green": True}))
        # Text only on main meanwhile: merged in without a gate.
        git("fetch", "-q", "origin", "main", cwd=repo)
        git("checkout", "-q", "--detach", "origin/main", cwd=repo)
        commit(repo, "issues/note.md", "closed\n", "text only")
        git("push", "-q", "origin", "HEAD:main", cwd=repo)
        run_land(repo, work, "push")
        main = git("rev-parse", "main", cwd=origin)
        assert git("merge-base", "--is-ancestor", candidate, main, cwd=origin) == "" and git("show", f"{main}:issues/note.md", cwd=origin) == "closed"

        # Code on main after the candidate: refused.
        run_land(repo, work, "candidate")
        state = json.loads((work / "candidate.json").read_text())
        (work / f"gate-{state['candidate'][:12]}.json").write_text(json.dumps({"commit": state["candidate"], "green": True}))
        git("fetch", "-q", "origin", "main", cwd=repo)
        git("checkout", "-q", "--detach", "origin/main", cwd=repo)
        commit(repo, "src.rs", "fn main() {}\n", "code")
        git("push", "-q", "origin", "HEAD:main", cwd=repo)
        assert "main moved with code" in run_land(repo, work, "push", ok=False)

        run_land(repo, work, "announce", "--return", "2026-10-21T1020Z-T2-ready-x.md=conflicts with main")

        # One request that holds main already is the candidate as it is, published on its own branch.
        git("checkout", "-q", "-b", "claude/D", "origin/main", cwd=repo)
        d = commit(repo, "d.txt", "d\n", "claude/D")
        git("push", "-q", "origin", "claude/D", cwd=repo)
        git("fetch", "-q", "origin", "internal-dev-messages", cwd=repo)
        git("checkout", "-q", "--detach", "origin/internal-dev-messages", cwd=repo)
        commit(repo, "LANDING/2026-10-21T1100Z-T3-ready-d.md", f"**Ready:** `claude/D` {d}\n", "request d")
        git("push", "-q", "origin", "HEAD:internal-dev-messages", cwd=repo)
        out = run_land(repo, work, "candidate", "--exclude", "claude/C")
        state = json.loads((work / "candidate.json").read_text())
        assert state["candidate"] == d and state["published"] == "claude/D", (state, out)
        files = git("ls-tree", "--name-only", "internal-dev-messages", "LANDING/", cwd=origin).splitlines()
        answer = next(f for f in files if "-KRN-" in f)
        text = git("show", f"internal-dev-messages:{answer}", cwd=origin)
        assert "**Returned:** `2026-10-21T1020Z-T2-ready-x.md`" in text, text


def test_a_text_conflict_waits_for_a_hand_merge():
    with tempfile.TemporaryDirectory() as temp:
        temp = pathlib.Path(temp)
        origin, repo, work = temp / "origin.git", temp / "repo", temp / "work"
        git("init", "-q", "--bare", str(origin), cwd=temp)
        git("init", "-q", "-b", "main", str(repo), cwd=temp)
        git("remote", "add", "origin", str(origin), cwd=repo)
        commit(repo, "issues/README.md", "| base |\n", "base")
        git("push", "-q", "origin", "main", cwd=repo)
        git("checkout", "-q", "-b", "claude/A", cwd=repo)
        commit(repo, "src.rs", "fn a() {}\n", "code")
        a = commit(repo, "issues/README.md", "| base |\n| A |\n", "claude/A")
        git("push", "-q", "origin", "claude/A", cwd=repo)
        git("checkout", "-q", "--orphan", "internal-dev-messages", cwd=repo)
        git("rm", "-q", "-rf", ".", cwd=repo)
        commit(repo, "LANDING/2026-10-21T1000Z-T0-ready-a.md", f"**Ready:** `claude/A` {a}\n", "request")
        git("push", "-q", "origin", "internal-dev-messages", cwd=repo)
        git("checkout", "-q", "main", cwd=repo)
        run_land(repo, work, "candidate")
        (work / f"gate-{a[:12]}.json").write_text(json.dumps({"commit": a, "green": True}))
        commit(repo, "issues/README.md", "| base |\n| main |\n", "text only, the same lines")
        git("push", "-q", "origin", "main", cwd=repo)

        tree = work / "candidate"
        assert "resolve the merge in" in run_land(repo, work, "push", ok=False)
        assert git("rev-parse", "main", cwd=origin) != a
        # A hand merge that brings code is refused.
        (tree / "issues/README.md").write_text("| base |\n| A |\n| main |\n")
        (tree / "src.rs").write_text("fn b() {}\n")
        git("commit", "-q", "-am", "merge", cwd=tree)
        assert "changes code (src.rs)" in run_land(repo, work, "push", ok=False)
        git("reset", "-q", "--hard", a, cwd=tree)
        subprocess.run(["git", "merge", "-q", "origin/main"], cwd=tree, env=ENV, capture_output=True)
        (tree / "issues/README.md").write_text("| base |\n| A |\n| main |\n")
        git("commit", "-q", "-am", "merge", cwd=tree)
        run_land(repo, work, "push")
        assert git("show", "main:issues/README.md", cwd=origin) == "| base |\n| A |\n| main |"
        assert json.loads((work / "candidate.json").read_text())["landed_as"] == git("rev-parse", "main", cwd=origin)


def test_a_text_conflict_is_resolved_once_and_code_returns():
    with tempfile.TemporaryDirectory() as temp:
        temp = pathlib.Path(temp)
        origin, repo, work = temp / "origin.git", temp / "repo", temp / "work"
        git("init", "-q", "--bare", str(origin), cwd=temp)
        git("init", "-q", "-b", "main", str(repo), cwd=temp)
        git("remote", "add", "origin", str(origin), cwd=repo)
        commit(repo, "issues/README.md", "| base |\n\nRequests: none.\n", "base")
        commit(repo, "src.rs", "fn base() {}\n", "base code")
        git("push", "-q", "origin", "main", cwd=repo)
        shas = {}
        for branch, path, text in (("claude/A", "issues/README.md", "| base |\n| A |\n\nRequests: from A.\n"), ("claude/B", "src.rs", "fn b() {}\n")):
            git("checkout", "-q", "-b", branch, "main", cwd=repo)
            commit(repo, f"{branch[-1]}.rs", "fn x() {}\n", "code")
            shas[branch] = commit(repo, path, text, branch)
            git("push", "-q", "origin", branch, cwd=repo)
        git("checkout", "-q", "main", cwd=repo)
        commit(repo, "issues/README.md", "| base |\n\nRequests: from main.\n", "text")
        commit(repo, "src.rs", "fn main_moved() {}\n", "code")
        git("push", "-q", "origin", "main", cwd=repo)
        git("checkout", "-q", "--orphan", "internal-dev-messages", cwd=repo)
        git("rm", "-q", "-rf", ".", cwd=repo)
        for n, branch in enumerate(shas):
            commit(repo, f"LANDING/2026-10-21T10{n}0Z-T{n}-ready-x.md", f"**Ready:** `{branch}` {shas[branch]}\n", f"request {n}")
        git("push", "-q", "origin", "internal-dev-messages", cwd=repo)
        git("checkout", "-q", "main", cwd=repo)

        run_land(repo, work, "candidate")
        state = json.loads((work / "candidate.json").read_text())
        assert not state["landed"] and [e["branch"] for e in state["skipped"]] == ["claude/A"], state
        assert [e["branch"] for e in state["returned"]] == ["claude/B"] and "(src.rs)" in state["returned"][0]["why"], state
        request = state["skipped"][0]["request"]
        assert "issues/README.md" in run_land(repo, work, "resolve", request)
        resolve = work / "resolve"
        assert "<<<<<<<" in (resolve / "issues/README.md").read_text()
        assert "markers left" in run_land(repo, work, "resolve", "--done", request, ok=False)
        (resolve / "issues/README.md").write_text("| base |\n| A |\n\nRequests: from main; from A.\n")
        run_land(repo, work, "resolve", "--done", request)

        run_land(repo, work, "candidate", "--exclude", "claude/B")
        state = json.loads((work / "candidate.json").read_text())
        assert [e["branch"] for e in state["landed"]] == ["claude/A"], state
        tree = work / "candidate"
        assert (tree / "issues/README.md").read_text() == "| base |\n| A |\n\nRequests: from main; from A.\n"
        assert (tree / "A.rs").exists() and "resolved as the integrator recorded it" in git("log", "-1", "--format=%B", cwd=tree)



def test_a_one_sided_text_conflict_is_named_not_recorded():
    with tempfile.TemporaryDirectory() as temp:
        temp = pathlib.Path(temp)
        origin, repo, work = temp / "origin.git", temp / "repo", temp / "work"
        git("init", "-q", "--bare", str(origin), cwd=temp)
        git("init", "-q", "-b", "main", str(repo), cwd=temp)
        git("remote", "add", "origin", str(origin), cwd=repo)
        base = commit(repo, "issues/x.md", "# x\n", "base")
        git("push", "-q", "origin", "main", cwd=repo)
        git("checkout", "-q", "-b", "claude/A", "main", cwd=repo)
        commit(repo, "A.rs", "fn a() {}\n", "code")
        # Moved and rewritten past git's rename detection, as an issue closed with its resolution often is.
        git("rm", "-q", "issues/x.md", cwd=repo)
        commit(repo, "issues-done/x.done", "# y — done\n\nStatus: done.\n\n## Resolution\n\nIn main.\n", "x done")
        sha = git("rev-parse", "HEAD", cwd=repo)
        git("push", "-q", "origin", "claude/A", cwd=repo)
        git("checkout", "-q", "main", cwd=repo)
        commit(repo, "issues/x.md", "# x\n\nA link fixed on main.\n", "text")
        git("push", "-q", "origin", "main", cwd=repo)
        git("checkout", "-q", "--orphan", "internal-dev-messages", cwd=repo)
        git("rm", "-q", "-rf", ".", cwd=repo)
        commit(repo, "LANDING/2026-12-09T2214Z-APP-ready-x.md", f"**Ready:** `claude/A` {sha}\n", "request")
        git("push", "-q", "origin", "internal-dev-messages", cwd=repo)
        git("checkout", "-q", "main", cwd=repo)

        # Modify/delete: rerere would not record it, so the candidate names it and the way out instead of `resolve`.
        run_land(repo, work, "candidate")
        state = json.loads((work / "candidate.json").read_text())
        assert not state["landed"] and len(state["skipped"]) == 1 and "at" not in state["skipped"][0], state
        why = state["skipped"][0]["why"]
        assert "issues/x.md: deleted or added on one side only" in why and sha[:12] in why, why
        assert "waits for no resolution" in run_land(repo, work, "resolve", state["skipped"][0]["request"], ok=False)

        git("checkout", base, "--", "issues/x.md", cwd=repo)
        git("commit", "-q", "-m", "x back to the branch point", cwd=repo)
        git("push", "-q", "origin", "main", cwd=repo)
        run_land(repo, work, "candidate")
        state = json.loads((work / "candidate.json").read_text())
        assert [e["branch"] for e in state["landed"]] == ["claude/A"], state
        tree = work / "candidate"
        assert (tree / "issues-done/x.done").exists() and not (tree / "issues/x.md").exists() and (tree / "A.rs").exists()

if __name__ == "__main__":
    for name, test in list(globals().items()):
        if name.startswith("test_"):
            test()
            print(f"ok {name}")
    print("land_test: all passed")
