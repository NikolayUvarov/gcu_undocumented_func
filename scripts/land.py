#!/usr/bin/env python3
"""The landing queue (AGENTS.md, section 4): code reaches `main` as a candidate the integrator builds and gates once.

  scripts/land.sh queue                       the landing requests not answered yet, oldest first
  scripts/land.sh candidate [--exclude BRANCH]... [--push]
                                              origin/main merged with each pending request in order; a conflict in code
                                              returns the request, one in text only waits for `resolve`, one a side
                                              deleted is named with its way out; --push publishes it on the
                                              integrator's branch for the machines
  scripts/land.sh resolve [--done] REQUEST    the request's text conflict opened in $LAND_WORK/resolve; --done records
                                              the integrator's resolution (git rerere) for the next `candidate`
  scripts/land.sh gate [--preset P] [--lanes L,...] [--rerun-lane L] [--dry-run]
                                              every group of scripts/ci_local.sh on the candidate, spread over the
                                              Effector machines; a group that failed runs once more at the end;
                                              --preset pool (or pool-no-i9): each lane takes the next group as it frees
  scripts/land.sh push                        main := the candidate, after a green gate of that very commit; text that
                                              main gained meanwhile is merged in, by hand where it conflicts
  scripts/land.sh announce [--return REQUEST=REASON]...
                                              one answer in LANDING/ naming each request landed, returned or superseded

Requests are messages on `internal-dev-messages`: LANDING/<YYYY-MM-DDTHHMMZ>-<TRK>-ready-<name>.md with the line
**Ready:** `<branch>` <commit>. Answers there name them in **Landed:**, **Returned:** or **Superseded:** lines; a
request's own track takes it back with a **Withdraws:** line naming it.
State: $LAND_WORK (default $TMPDIR/mind-land). Effector's API key: the file $EFFECTOR_KEY_FILE, sent only in the
X-API-Key header and never printed (docs/effector.md, section 2). $LAND_TRAILER is appended to the merge messages.
"""
import argparse, datetime, hashlib, json, os, pathlib, re, statistics, subprocess, sys, threading, time, urllib.error, urllib.request

ROOT = pathlib.Path(os.environ.get("LAND_REPO") or pathlib.Path(__file__).resolve().parent.parent)
WORK = pathlib.Path(os.environ.get("LAND_WORK") or pathlib.Path(os.environ.get("TMPDIR", "/tmp")) / "mind-land")
MESSAGES = "internal-dev-messages"
CANDIDATE_BRANCH = os.environ.get("LAND_BRANCH", "claude/KRN-landing")
TRACK = os.environ.get("LAND_TRACK", "KRN")
URL = os.environ.get("LAND_URL", "https://github.com/NikolayUvarov/gcu_undocumented_func")
TRAILER = os.environ.get("LAND_TRAILER", "")
EFFECTOR = os.environ.get("EFFECTOR_URL", "https://hesere.uz/effector")

REQUEST = re.compile(r"^\*\*Ready:\*\*\s+`?([^`\s]+)`?\s+([0-9a-f]{7,40})\b", re.M)
ANSWER = re.compile(r"^\*\*(Landed|Returned|Superseded):\*\*\s+`?([^`\s]+\.md)`?", re.M)
WITHDRAWN = re.compile(r"\*\*Withdraws:\*\*\s+`?(?:LANDING/)?([^`\s]+\.md)`?")
SUMMARY = re.compile(r"^(PASS|FAIL)\s+(\d+)s\s+(.+?)\s*$", re.M)
GROUP_LIMIT = 10800  # a guard against a group that hangs, not a limit: it still leaves its logs (000-KRN-0210, 000-KRN-0419)
# Each lane sends its work under a reservation of one queue (Effector's help, "Reservation lease, queue waiting and
# command runtime"): a lease of LEASE_MINUTES, renewed every RENEW_SECONDS while the gate runs, and GRACE seconds after
# the last lease. A group may so run as long as it needs; a gate that stops leaves its work two hours at most, the
# default reserve (the maintainer, 2026-12-19): the last lease's hour and the grace's hour (000-KRN-0419).
LEASE_MINUTES = 60
RENEW_SECONDS = 20 * 60
GRACE = 3600
BUILDS_WAIT = 3600  # s a lane waits for the other lanes of its machine to build before its suites (000-KRN-0397)


def bounded(command, limit, group, mark):
    """Shell text that runs `command` in a session of its own and ends every process in it after `limit` seconds. A
    group ended so prints a FAIL row of its own; `mark` is the file that says it was ended."""
    return (f"rm -f \"{mark}\"\nsetsid {command} & pid=$!\n"
            f"setsid sh -c 'sleep {limit}; touch \"$1\"; /bin/kill -s TERM -- -\"$2\"; sleep 10; /bin/kill -s KILL -- -\"$2\"'"
            f" limit \"{mark}\" $pid >/dev/null 2>&1 & dog=$!\n"
            f"wait $pid\n/bin/kill -s KILL -- -$dog 2>/dev/null\n"
            f"[ -e \"{mark}\" ] && echo \"FAIL   {limit}s    {group}\"\n")


def git(*args, cwd=None, check=True):
    run = subprocess.run(["git", *args], cwd=cwd or ROOT, capture_output=True, text=True)
    if check and run.returncode != 0:
        raise SystemExit(f"git {' '.join(args)}: {run.stderr.strip()}")
    return run.stdout.strip() if check else run


# --- The queue ---------------------------------------------------------------------------------------------------

def pending(files):
    """Requests not answered, oldest first, and the older requests of a branch that a newer one superseded."""
    answered = {name for text in files.values() for _, name in ANSWER.findall(text)}
    # A withdrawal counts from the request's own track alone (round 58 took STO's withdrawn 1952Z).
    track = lambda name: name.split("-")[3] if name.count("-") >= 3 else None
    answered |= {gone for name, text in files.items() for gone in WITHDRAWN.findall(text) if track(gone) == track(name)}
    latest, superseded = {}, []
    for name in sorted(files):
        match = REQUEST.search(files[name])
        if not match or name in answered:
            continue
        branch, commit = match.groups()
        if branch in latest:
            superseded.append(latest[branch][0])
        latest[branch] = (name, branch, commit)
    return sorted(latest.values()), sorted(superseded)


def queue_files():
    git("fetch", "-q", "origin", MESSAGES)
    names = git("ls-tree", "--name-only", f"origin/{MESSAGES}", "LANDING/").splitlines()
    return {pathlib.PurePath(n).name: git("show", f"origin/{MESSAGES}:{n}") for n in names if n.endswith(".md")}


def cmd_queue(_args):
    requests, superseded = pending(queue_files())
    for name, branch, commit in requests:
        print(f"{name}  {branch}  {commit[:12]}")
    for name in superseded:
        print(f"{name}  (superseded by a newer request of its branch)")
    if not requests:
        print("no pending landing request")


# --- The candidate -----------------------------------------------------------------------------------------------

def state_path():
    return WORK / "candidate.json"


def load_state():
    path = state_path()
    if not path.exists():
        raise SystemExit("no candidate: run `scripts/land.sh candidate` first")
    return json.loads(path.read_text())


def worktree(name, ref):
    path = WORK / name
    if not (path / ".git").exists():
        WORK.mkdir(parents=True, exist_ok=True)
        git("worktree", "add", "--detach", "-f", str(path), ref)
    else:
        git("merge", "--abort", cwd=path, check=False)
        git("reset", "-q", "--hard", cwd=path)
        git("checkout", "-q", "--detach", ref, cwd=path)
    return path


RERERE = ("-c", "rerere.enabled=true", "-c", "rerere.autoUpdate=true")
MARKER = re.compile(r"^(<<<<<<<|>>>>>>>)( |$)|^=======$", re.M)


def conflicts(commit, tree, sided=False):
    """The paths a merge of commit into the tree's HEAD leaves conflicted, found by a trial merge in a probe worktree
    without touching the tree. Not `git merge-tree --write-tree`: Ubuntu 22.04's git 2.34 lacks it (000-KRN-0200).
    With sided, also those of them one side deleted or alone added."""
    probe = worktree("probe", git("rev-parse", "HEAD", cwd=tree))
    run = git("-c", "rerere.enabled=false", "merge", "--no-commit", "--no-ff", "-q", commit, cwd=probe, check=False)
    paths = git("diff", "--name-only", "--diff-filter=U", cwd=probe).split() if run.returncode else []
    found = one_sided(probe) if run.returncode else []
    git("merge", "--abort", cwd=probe, check=False)
    if run.returncode and not paths:
        raise SystemExit(f"git merge in {probe}: {run.stderr.strip()}")
    return (paths, found) if sided else paths


def one_sided(tree):
    """Conflicted paths one side deleted or alone added (status DU, UD, AU, UA, DD): rerere records none of them."""
    status = git("status", "--porcelain=v1", "-z", cwd=tree, check=False).stdout
    return [entry[3:] for entry in status.split("\0") if entry[:2] in ("DU", "UD", "AU", "UA", "DD")]


def one_sided_advice(paths, entry):
    # rerere keeps both-sided resolutions only, so the next candidate would meet the same conflict again (000-KRN-0342).
    return (f"{', '.join(paths)}: deleted or added on one side only, which `resolve` cannot record. Make main's side "
            f"match the request's branch point with a text-only commit on main (`git checkout $(git merge-base origin/main "
            f"{entry['commit'][:12]}) -- PATH`), or ask its track to merge main; then run `scripts/land.sh candidate` again")


def cmd_resolve(args):
    state = load_state()
    entry = next((e for e in state["skipped"] if e["request"] == args.request and "at" in e), None)
    if not entry:
        raise SystemExit(f"{args.request} waits for no resolution in this candidate")
    if not args.done:
        tree = worktree("resolve", entry["at"])
        git(*RERERE, "merge", "--no-ff", "-q", "-m", "resolve", entry["commit"], cwd=tree, check=False)
        left = git("diff", "--name-only", "--diff-filter=U", cwd=tree).split()
        sided = one_sided(tree)
        if sided:
            git("merge", "--abort", cwd=tree, check=False)
            raise SystemExit(one_sided_advice(sided, entry))
        print(f"resolve {', '.join(left)} in {tree}, keeping both sides, then run `scripts/land.sh resolve --done {args.request}`")
        return
    tree = WORK / "resolve"
    if git("rev-parse", "-q", "--verify", "MERGE_HEAD", cwd=tree, check=False).returncode != 0:
        raise SystemExit(f"{tree}: no merge to record; run `scripts/land.sh resolve {args.request}` first")
    paths, sided = conflicts(entry["commit"], tree, sided=True)
    if sided:
        raise SystemExit(one_sided_advice(sided, entry))
    if any(not text_only(path) for path in paths) or any(MARKER.search((tree / path).read_text()) for path in paths):
        raise SystemExit(f"{tree}: code, or conflict markers left, in {', '.join(paths)}")
    # Recorded once (git rerere), the resolution is reused by every candidate that meets the same conflict.
    git(*RERERE, "rerere", cwd=tree)
    git("merge", "--abort", cwd=tree)
    print("recorded: run `scripts/land.sh candidate` again")


def cmd_candidate(args):
    requests, superseded = pending(queue_files())
    git("fetch", "-q", "origin", "main")
    base = git("rev-parse", "origin/main")
    tree = worktree("candidate", base)
    landed, returned, skipped = [], [], []
    for name, branch, commit in requests:
        if branch in args.exclude:
            skipped.append({"request": name, "branch": branch, "why": "left out by the integrator"}); continue
        if git("fetch", "-q", "origin", branch, check=False).returncode != 0:
            returned.append({"request": name, "branch": branch, "why": f"no branch {branch} on origin"}); continue
        full = git("rev-parse", "-q", "--verify", f"{commit}^{{commit}}", check=False)
        if full.returncode != 0 or git("merge-base", "--is-ancestor", commit, f"origin/{branch}", check=False).returncode != 0:
            returned.append({"request": name, "branch": branch, "why": f"{commit} is not on origin/{branch}"}); continue
        commit = full.stdout.strip()
        if git("merge-base", "--is-ancestor", commit, "HEAD", cwd=tree, check=False).returncode == 0:
            skipped.append({"request": name, "branch": branch, "commit": commit, "why": "already in main or the candidate"}); continue
        message = f"Land {branch} ({commit[:12]}) through the landing queue\n\nRequest: LANDING/{name}"
        # The first request that already holds main is taken as it is: no merge commit, and it is on origin already.
        fast = not landed and git("merge-base", "--is-ancestor", "HEAD", commit, cwd=tree, check=False).returncode == 0
        paths, sided = ([], []) if fast else conflicts(commit, tree, sided=True)
        if any(not text_only(path) for path in paths):
            returned.append({"request": name, "branch": branch, "commit": commit,
                             "why": f"merge conflict with main and the requests before it ({', '.join(paths[:5])})"}); continue
        if sided:
            skipped.append({"request": name, "branch": branch, "commit": commit,
                            "why": one_sided_advice(sided, {"commit": commit})}); continue
        if paths:
            message += f"\n\nThe conflict in {', '.join(paths)} (text only) is resolved as the integrator recorded it."
        message += f"\n\n{TRAILER}" if TRAILER else ""
        at = git("rev-parse", "HEAD", cwd=tree)
        merged = git("merge", "--ff-only", "-q", commit, cwd=tree, check=False) if fast else git(*RERERE, "merge", "--no-ff", "-q", "-m", message, commit, cwd=tree, check=False)
        if merged.returncode != 0:
            if not paths or git("diff", "--name-only", "--diff-filter=U", cwd=tree):
                git("merge", "--abort", cwd=tree, check=False)
                if not paths:
                    returned.append({"request": name, "branch": branch, "commit": commit, "why": "merge failed: " + merged.stderr.strip()[:200]}); continue
                # A conflict in text only is the integrator's to resolve, keeping both sides: the request stays queued.
                skipped.append({"request": name, "branch": branch, "commit": commit, "at": at,
                                "why": f"a conflict in text only ({', '.join(paths)}): `scripts/land.sh resolve {name}`"}); continue
            git("commit", "-q", "-m", message, cwd=tree)
        landed.append({"request": name, "branch": branch, "commit": commit})
    head = git("rev-parse", "HEAD", cwd=tree)
    # Published already when the candidate is one request's own commit, taken as it is.
    published = next((e["branch"] for e in landed if e["commit"] == head), None)
    state = {"base": base, "candidate": head, "published": published, "landed": landed, "returned": returned,
             "skipped": skipped, "superseded": superseded, "built": datetime.datetime.now(datetime.timezone.utc).isoformat()}
    state_path().write_text(json.dumps(state, indent=1))
    print(f"candidate {state['candidate'][:12]} on main {base[:12]}")
    for entry in landed: print(f"  merged    {entry['branch']} {entry['commit'][:12]} ({entry['request']})")
    for entry in returned: print(f"  returned  {entry['branch']}: {entry['why']} ({entry['request']})")
    for entry in skipped: print(f"  skipped   {entry['branch']}: {entry['why']} ({entry['request']})")
    if published:
        print(f"the candidate is {published} as it is, on origin already")
    elif args.push and landed:
        # The integrator's own branch, rebuilt from main each round: only it uses this branch, so it is replaced.
        git("push", "-q", "-f", "origin", f"{state['candidate']}:refs/heads/{CANDIDATE_BRANCH}")
        state["published"] = CANDIDATE_BRANCH
        state_path().write_text(json.dumps(state, indent=1))
        print(f"pushed to {CANDIDATE_BRANCH}")


# --- The gate over Effector's machines ---------------------------------------------------------------------------

# Machines of docs/effector.md, section 1: who runs the work there, and what an operation sets up first.
MACHINES = {
    "i9": {"agent": "i9_4e6882212251", "run_as": None,
           "env": "export NO_PROXY=127.0.0.1,localhost,::1 no_proxy=127.0.0.1,localhost,::1"},
    "pcu": {"agent": "PCU_585240b00e8a", "run_as": "un", "env": ""},
    # The maintainer's gate machines of 2026-10-28 (docs/effector.md, section 1): the agent runs as un, in sh.
    "acc1": {"agent": "acc-1_e9f12f8b0550", "run_as": None, "env": ""},
    "acc2": {"agent": "acc-2_a01a5832facb", "run_as": None, "env": ""},
    # x32-128 (i9-14900K, 2026-11-03, the maintainer): the agent runs as gater, in sh; clones under its home.
    "x32": {"agent": "x32-128_f5832ee52625", "run_as": None, "env": "", "home": "/home/gater"},
    # Ubuntu 26.04, the agent runs as gater (000-KRN-0439, 000-KRN-0485). TMPDIR lies in the home: /tmp is in memory there,
    # and AppArmor lets swtpm write into the home alone.
    "uni9": {"agent": "un-i9_5c30140bf806", "run_as": None, "env": "export LC_ALL=C.UTF-8", "home": "/home/gater", "tmp": "$HOME/tmp"},
    "dev26": {"agent": "dev-ubuntu26_76f5ad8dacc7", "run_as": None, "env": "export LC_ALL=C.UTF-8", "home": "/home/gater", "tmp": "$HOME/tmp"},
    "ms7808": {"agent": "un-MS-7808_791569e096e0", "run_as": None, "env": "export LC_ALL=C.UTF-8", "home": "/home/gater", "tmp": "$HOME/tmp"},
}
# Lanes: one queue of the track on one machine ("x32-2": its second clone there, docs/effector.md, section 3, rule 1).
BUILDS = {"x86": ["build (x86)", "build (x86 test programs)"], "aarch64": ["build (aarch64)"]}
# A pool holds no list per lane: each lane, as it frees, takes the group worth the most to it from one queue, and builds
# a part's image the first time it takes one of its groups (the maintainer's ask, 2026-10-29). The parts each machine
# runs (docs/effector.md, section 1): the host part on x32-128 (sshd and Python 3.11 for the host tests and
# the models), aarch64 nowhere on i9 (WSL2) and nowhere on PCU, whose clean aarch64 build took up to an hour (r246b,
# r250); PCU builds x86 and runs its short groups (the maintainer, 2026-12-19, 000-KRN-0419).
POOL_PARTS = {"i9": {"x86"}, "acc1": {"x86", "aarch64"}, "acc2": {"x86", "aarch64"}, "pcu": {"x86"},
              "x32": {"host", "x86", "aarch64"}, "uni9": {"x86", "aarch64"}, "dev26": {"x86", "aarch64"}, "ms7808": {"x86", "aarch64"}}
# Two lanes on x32-128 (32 threads, PL1 = PL2 = 200 W), each its own clone; the Ryzen's were retired on 2026-12-20
# (000-KRN-0422).
# un-MS-7808 and dev-ubuntu26 since their groups and hour of load of 2026-12-31 and root's look (the maintainer, 2027-01-01,
# 000-KRN-0485).
POOLS = {
    "pool": ["i9", "acc1", "acc2", "pcu", "x32", "x32-2", "ms7808", "dev26"],
    "pool-no-i9": ["acc1", "acc2", "pcu", "x32", "x32-2", "ms7808", "dev26"],
}
BUILT_BY = {"host": "x86", "x86": "x86", "aarch64": "aarch64"}  # the image a part's groups read
# A clean build of each image (and the x86 test programs), 2026-12-30 and 31, both lanes' at once on x32-128 (000-KRN-0487);
# a machine not named here takes acc-1's.
BUILD_SECONDS = {"i9": {"x86": 1200}, "acc1": {"x86": 1650, "aarch64": 1430}, "acc2": {"x86": 1970, "aarch64": 1700},
                 "x32": {"x86": 920, "aarch64": 800}, "pcu": {"x86": 5800}, "uni9": {"x86": 1200, "aarch64": 1330},
                 "dev26": {"x86": 3100, "aarch64": 2700}, "ms7808": {"x86": 3110, "aarch64": 2900}}
build_seconds = lambda lane, arch: BUILD_SECONDS.get(lane.split("-")[0], {}).get(arch, BUILD_SECONDS["acc1"][arch])
DEFAULT_SECONDS = 600
# Seconds each group took on acc-1, acc-2 and x32-128 on 2026-12-29 to 31, the median; the groups split by 000-KRN-0487 by
# their suites' times on un-i9. A gate's records replace them, but only records of the same set of groups (estimates), so a
# gate after groups are added or split plans from these (000-KRN-0364).
SECONDS = {
    "NRL checks": 75, "POSIX and cross-toolchain on x86": 28, "host tests": 590, "host tests, crates": 128,
    "models (TLC)": 205, "network driver without legacy": 7, "x86: 16 CPUs": 116, "x86: AVX state": 121,
    "x86: AVX state, one CPU": 72, "x86: Linux programs under linuxrt": 74, "x86: NVMe boot disk": 187,
    "x86: RAM above 4 GiB": 1812, "x86: Secure Boot with our keys": 22, "x86: TLS and Effector": 1600,
    "x86: TSC measured again": 50, "x86: USB image": 238,
    "x86: a developer's release through the Effector agent": 305,
    "x86: a release that loses the server, rolled back": 824, "x86: an update from the previous release": 356,
    "x86: boot, display, shell, memory, clock": 1697, "x86: files and block writes": 1560,
    "x86: git, builds and portable programs": 142, "x86: keys, shell, tools": 1586, "x86: network": 1480,
    "x86: network benchmark": 72, "x86: no PIT": 140, "x86: one CPU": 304, "x86: padded vector area": 176,
    "x86: power lost during an update": 278, "x86: protection probes": 54, "x86: reproducible build": 750,
    "x86: scheduling, isolation, heap": 268, "x86: services, storage, audio": 2094,
    "x86: the cable with no words": 1169, "x86: the communication clients and the agents": 463,
    "x86: the documents of write": 1387, "x86: the editor, tables and readers": 1134,
    "x86: the updater and an update through the link": 2032, "x86: the watchdog": 517,
    "x86: the window manager": 1386, "x86: x2APIC": 308, "aarch64: 16 CPUs": 178, "aarch64: GICv2 with GICv2m": 1231,
    "aarch64: NVMe boot disk": 205, "aarch64: RAM, ACPI and PCI above 4 GiB": 239, "aarch64: TLS and Effector": 1370,
    "aarch64: USB image": 237, "aarch64: a developer's release through the Effector agent": 224,
    "aarch64: a release that loses the server, rolled back": 816,
    "aarch64: an update from the previous release": 1044, "aarch64: an update through the link": 1162,
    "aarch64: boot and fault containment": 171, "aarch64: files and the block store": 1322,
    "aarch64: git, builds and portable programs": 233, "aarch64: network": 1000, "aarch64: network above 4 GiB": 1011,
    "aarch64: power lost during an update": 2061, "aarch64: programs, shell and four CPUs": 764,
    "aarch64: the board from a device tree, under U-Boot": 124, "aarch64: the cable with no words": 869,
    "aarch64: the communication clients and the agents": 516, "aarch64: the link": 393,
    "aarch64: the updater and the modes": 1620, "aarch64: tools": 428,
}


def recorded(work):
    """The results of each gate's record in $LAND_WORK, oldest first: [(expected, [result])]."""
    out = []
    for record in sorted(pathlib.Path(work).glob("gate-*.json"), key=lambda p: p.stat().st_mtime):
        try:
            data = json.loads(record.read_text())
        except (OSError, ValueError):
            continue
        if isinstance(data, dict) and "results" in data:
            passed = [r for r in data["results"] if r.get("state") == "PASS" and r.get("seconds") and r.get("lane", "-") != "-"]
            out.append((data.get("expected", []), passed))
    return out


def paces(work):
    """{machine: factor}: how long each takes for a group beside the median of all, over the groups that it and another
    have passed in the last PACE_GATES gates' records; PACE where fewer than PACE_GROUPS tell it (000-KRN-0483). Not all
    records: the suites grow, so a machine with new ones alone would look slow (000-KRN-0485)."""
    times, builds = {}, {b for names in BUILDS.values() for b in names}
    for _, results in recorded(work)[-PACE_GATES:]:
        for r in results:
            if r["group"] not in builds and r["seconds"] >= PACE_SECONDS:
                times.setdefault(r["group"], {}).setdefault(r["lane"].split("-")[0], []).append(r["seconds"])
    ratios = {}
    for machines in times.values():
        if len(machines) > 1:
            own = {machine: statistics.median(taken) for machine, taken in machines.items()}
            for machine, taken in own.items():
                ratios.setdefault(machine, []).append(taken / statistics.median(own.values()))
    return {**PACE, **{machine: round(statistics.median(found), 2) for machine, found in ratios.items() if len(found) >= PACE_GROUPS}}


def build_times(work):
    """{machine: {image: seconds}} of the last build of each in the gates' records; one that found its tree built says
    nothing (000-KRN-0483)."""
    last = {}
    for _, results in recorded(work):
        for r in results:
            if r["group"].startswith("build") and r["seconds"] >= PACE_SECONDS:
                last.setdefault(r["lane"].split("-")[0], {})[r["group"]] = r["seconds"]
    return {machine: {arch: sum(done[name] for name in names) for arch, names in BUILDS.items() if all(name in done for name in names)}
            for machine, done in last.items()}


def estimates(work, expected):
    """{group: seconds}: SECONDS, then the passes recorded by each gate in $LAND_WORK of these very groups, oldest first
    (a group that keeps its name after a split is not timed by its former suites)."""
    seconds = dict(SECONDS)
    for groups, results in recorded(work):
        if set(groups) == set(expected):
            seconds.update({r["group"]: r["seconds"] for r in results})
    return seconds


# The quick checks a pool runs before any other group a lane can take: each takes minutes and fails a round that would
# otherwise run two hours first (round 229's NRL checks); then the longest first (000-KRN-0419).
FIRST = ("network driver without legacy", "NRL checks", "models (TLC)")
# How long a machine takes for a group beside the others, until the gates' records say it (`paces`, 000-KRN-0483): PCU's
# 4 CPUs, and two of the machines of 000-KRN-0485 (un-i9 is as fast as acc-1).
PACE = {"pcu": 1.6, "ms7808": 1.4, "dev26": 1.55}
PACE_GATES, PACE_GROUPS, PACE_SECONDS = 8, 5, 60  # a pace needs this many groups of the last gates, each at least so long
LOOK_AGAIN = 60  # s until a lane that left what remains to a faster one looks again

# Groups a machine does not take in the pool (000-KRN-0227): the network, TLS and Effector suites, one group then, failed on x32-128 beside
# its other lane in rounds 105, 106 and 107, each time at a different timed wait, and passed there alone each time.
# i9 (000-KRN-0296): under TCG the guest's TSC is WSL2's raw TSC, which is not its clock, so the groups that hold the
# guest's clock to the host's (timed_check, clock_suite) fail there at times.
# PCU: no aarch64 group since 000-KRN-0419 (000-KRN-0331 kept the link's two off it before); its 4 CPUs take no 16-CPU
# guest, and the update from the previous release builds that release too: 4197 s there held round 257's gate for 21
# minutes (000-KRN-0439). It has no python3-virt-firmware, which the Secure Boot group needs: the group failed there in 2 s
# and held round 260's pool for 18 minutes (000-KRN-0452). play reads its large cover there for longer than the
# sound it plays (000-KRN-0439). un-MS-7808's sound breaks up in `rec` in the same way (000-KRN-0485).
# The two x86 groups that put a whole release through the emulated cable (000-KRN-0485): each byte leaves the guest many times,
# which these two machines' processors make dear. un-MS-7808 had not put 62 MB in 2400 s, where x32-128 takes 729 to 1146;
# dev-ubuntu26 passed the cable in 2568 s, where x32-128 takes about 1230.
# The reproducible build is two clean builds one after the other: 2437 to 3307 s on acc-1 and acc-2, the longest group of a
# gate once the others are split, so it goes to a machine that builds in a third of that (000-KRN-0487).
KEPT_OFF = {"x86: network": {"x32", "i9"}, "x86: TLS and Effector": {"x32", "i9"}, "x86: TSC measured again": {"i9"}, "x86: 16 CPUs": {"pcu"},
            "x86: an update from the previous release": {"pcu"}, "x86: reproducible build": {"pcu", "acc1", "acc2", "dev26", "ms7808"},
            "x86: Secure Boot with our keys": {"pcu"}, "x86: services, storage, audio": {"pcu", "ms7808"},
            "x86: the updater and an update through the link": {"dev26", "ms7808"}, "x86: the cable with no words": {"dev26", "ms7808"}}


def pool_end(queue, lanes, seconds, pace):
    """When the pool would end if the work left were shared out exactly: {lane: when it is free} in, the same clock out."""
    left = sum(seconds.get(group, DEFAULT_SECONDS) for _, group in queue)
    rate = lambda lane: 1 / pace.get(lane.split("-")[0], 1)
    working, speed, done = sorted(lanes, key=lanes.get), 0, 0
    end = 0
    for index, lane in enumerate(working):
        speed, done = speed + rate(lane), done + lanes[lane] * rate(lane)
        end = (left + done) / speed
        if index + 1 == len(working) or end <= lanes[working[index + 1]]:
            break
    return end


def pick(queue, lane, ready, seconds, broken=(), lanes=None, pace=None):
    """The (part, group) `lane` takes next from `queue`: a quick check of FIRST, else the longest it can run, so the long
    groups start first and the short ones fill the ends (in simulation this beat preferring a part already built, by 2 to
    3 minutes). An image whose build failed on the lane (`broken`) leaves its groups to the other lanes; a group KEPT_OFF
    its machine goes to another. With `lanes`, {lane: when it is free}, and each machine's `pace`: one that it would end
    later than the whole pool, its build included, is left to a faster lane, if one is there to run it (000-KRN-0483)."""
    machine = lane.split("-")[0]
    runs = lambda entry, other: entry[0] in POOL_PARTS[other] and other not in KEPT_OFF.get(entry[1], ())
    able = [entry for entry in queue if runs(entry, machine) and BUILT_BY[entry[0]] not in broken]
    first = [e for e in able if e[1] in FIRST]
    if first:
        return min(first, key=lambda e: FIRST.index(e[1]))
    if lanes and able:
        pace = PACE if pace is None else pace
        own, end = pace.get(machine, 1), pool_end(queue, lanes, seconds, pace)
        cost = lambda e: (0 if BUILT_BY[e[0]] in ready else build_seconds(lane, BUILT_BY[e[0]])) + seconds.get(e[1], DEFAULT_SECONDS) * own
        faster = {other.split("-")[0] for other in lanes if pace.get(other.split("-")[0], 1) < own}
        able = [e for e in able if lanes[lane] + cost(e) <= end or not any(runs(e, other) for other in faster)]
    return max(able, key=lambda e: (seconds.get(e[1], DEFAULT_SECONDS), e[1]), default=None)


def online_lanes(lanes, endpoints):
    """`lanes` whose machine Effector lists as online, and {lane: last seen} for the others: a lane on a machine that is
    off would wait in its queue for hours with its tree (round 47, acc-1 and acc-2 off since 20:07)."""
    seen = {e.get("id") or e.get("agent_id"): e for e in endpoints}
    off = {lane: seen.get(MACHINES[lane.split("-")[0]]["agent"], {}).get("last_seen", "never") for lane in lanes
           if not seen.get(MACHINES[lane.split("-")[0]]["agent"], {}).get("online")}
    return [lane for lane in lanes if lane not in off], off


def machine_loads(lanes, endpoints):
    """{machine: "16 cores, 3% busy"} for each machine the lanes run on, as Effector last heard: a busy one is shared with
    another track's work, which slows every lane there (the maintainer's ask, 2026-10-30: check the machines before a gate)."""
    seen = {e.get("id") or e.get("agent_id"): e for e in endpoints}
    out = {}
    for machine in dict.fromkeys(lane.split("-")[0] for lane in lanes):
        load = (seen.get(MACHINES[machine]["agent"]) or {}).get("load") or {}
        busy = load.get("load_percent", load.get("cpu_percent"))
        out[machine] = f"{load.get('cpu_cores', '?')} cores, " + (f"{busy:.0f}% busy" if isinstance(busy, (int, float)) else "load unknown")
    return out


def lane_minutes(results):
    """{lane: (minutes, groups)} the gate's lanes worked, builds included: how evenly the pool shared the machines out."""
    out = {}
    for r in results:
        if r.get("lane", "-") == "-":
            continue
        minutes, groups = out.get(r["lane"], (0.0, 0))
        out[r["lane"]] = (minutes + r.get("seconds", 0) / 60, groups + 1)
    return {lane: (round(minutes), groups) for lane, (minutes, groups) in out.items()}


def simulate(lanes, queue, seconds, pace=None):
    """{lane: [group]} and the minutes until the last ends, as a pool would run `queue` if every estimate held."""
    pace = PACE if pace is None else pace
    queue, free = list(queue), {lane: 0.0 for lane in lanes}
    ready, taken = {lane: set() for lane in lanes}, {lane: [] for lane in lanes}
    # The lanes of one machine build every image they may read before either's suites (000-KRN-0397).
    for machine in {lane.split("-")[0] for lane in lanes}:
        shared = [lane for lane in lanes if lane.split("-")[0] == machine]
        if len(shared) > 1:
            archs = {BUILT_BY[part] for part, _ in queue if part in POOL_PARTS[machine]}
            for lane in shared:
                ready[lane] = set(archs); free[lane] = max(sum(build_seconds(l, a) for a in archs) for l in shared)
    while queue:
        lane = min((l for l in lanes if pick(queue, l, ready[l], seconds, lanes=free, pace=pace)), key=lambda l: (free[l], lanes.index(l)), default=None)
        if lane is None:
            break
        part, group = pick(queue, lane, ready[lane], seconds, lanes=free, pace=pace)
        queue.remove((part, group))
        if BUILT_BY[part] not in ready[lane]:
            ready[lane].add(BUILT_BY[part]); free[lane] += build_seconds(lane, BUILT_BY[part])
        free[lane] += seconds.get(group, DEFAULT_SECONDS) * pace.get(lane.split("-")[0], 1)
        taken[lane].append(group)
    return taken, round(max(free.values(), default=0) / 60), queue


def ci_groups(tree):
    """{part: [group]} as `scripts/ci_local.sh --list` names them on this tree."""
    parts = {}
    for part in ("host", "x86", "aarch64"):
        out = subprocess.run(["bash", "scripts/ci_local.sh", "--list", "--only", part], cwd=tree, capture_output=True, text=True, check=True)
        parts[part] = [line for line in out.stdout.splitlines() if line.strip()]
    return parts


def builds_for(parts, part_of, done=()):
    """The build groups a lane runs before groups of these parts: the x86 image and test programs, the aarch64 image.
    The host part needs the x86 image too: its host tests read the image's ELF files (tests/runtime.rs)."""
    parts = set(parts) | ({"x86"} if "host" in parts else set())
    return [(part_of[b], b) for part in ("x86", "aarch64") if part in parts for b in BUILDS[part] if b in part_of and b not in done]


def runs_for(entries):
    """The groups a lane passes to `--group`: one whose name holds an earlier one's already ran with it."""
    done, runs = [], []
    for part, group in entries:
        if any(earlier in group for earlier in done):
            continue
        done.append(group); runs.append((part, group))
    return runs


def parse_summary(text):
    """[(PASS|FAIL, seconds, group)] from the table `scripts/ci_local.sh` prints at its end."""
    return [(state, int(secs), name) for state, secs, name in SUMMARY.findall(text)]


def verdict(expected, results):
    """Green when every expected group passed last and failed at most once (one run again, docs/effector.md)."""
    problems = []
    for group in expected:
        states = [r["state"] for r in results if r["group"] == group]
        if not states:
            problems.append(f"{group}: not run")
        elif states[-1] != "PASS":
            problems.append(f"{group}: {states[-1]}")
        elif states.count("FAIL") > 1:
            problems.append(f"{group}: failed {states.count('FAIL')} times")
    return not problems, problems


class Effector:
    FINAL = {"completed", "failed", "timeout", "expired", "cancelled", "rollback", "run_as_unavailable",
             "interactive_session_unavailable", "denied"}

    def __init__(self):
        key_file = os.environ.get("EFFECTOR_KEY_FILE")
        if not key_file or not pathlib.Path(key_file).is_file():
            raise SystemExit("EFFECTOR_KEY_FILE must name the file that holds your Effector API key (docs/effector.md, section 2)")
        self.key_file = pathlib.Path(key_file)

    def call(self, method, path, body=None, headers=None, attempts=8):
        data = None if body is None else json.dumps(body).encode()
        request = urllib.request.Request(EFFECTOR + path, data=data, method=method)
        request.add_header("X-API-Key", self.key_file.read_text().strip())
        request.add_header("Content-Type", "application/json")
        for name, value in (headers or {}).items():  # a reservation's session and PIN: never printed
            request.add_header(name, value)
        for attempt in range(attempts):
            try:
                with urllib.request.urlopen(request, timeout=60) as reply:
                    return json.load(reply)
            except urllib.error.HTTPError as error:
                if error.code < 500 or attempt == attempts - 1:
                    raise SystemExit(f"Effector {method} {path.split('?')[0]}: HTTP {error.code}")
            except (urllib.error.URLError, ConnectionError, TimeoutError, OSError):
                if attempt == attempts - 1:
                    raise
            time.sleep(min(2 ** attempt, 60))  # a POST carries its idempotency key, so a repeat is safe

    def endpoints(self):
        reply = self.call("GET", "/api/v1/endpoints")
        return reply.get("endpoints", []) if isinstance(reply, dict) else reply

    def active(self, machine):
        reply = self.call("GET", f"/api/v1/operations?agent_id={machine['agent']}&status=active")
        return reply.get("operations", []) if isinstance(reply, dict) else reply

    @staticmethod
    def lease_headers(lease):
        return {"X-Effector-Reservation-Session": lease[0], "X-Effector-Reservation-Pin": lease[1]}

    def reserve(self, machine):
        """A lease of one of `machine`'s queues, (session, PIN), or None where none is free (HTTP 423) or the call fails.
        Asked once: a repeat could take a second queue."""
        try:
            reply = self.call("POST", "/api/v1/terminal-reservations", {"agent_id": machine["agent"], "duration_minutes": LEASE_MINUTES},
                              {"X-SST-Actor": f"{TRACK} landing gate"}, attempts=1)
        except (Exception, SystemExit):
            return None
        session = (reply.get("reservation") or {}).get("session_id") if isinstance(reply, dict) else None
        return (session, reply["pin"]) if session and reply.get("pin") else None

    def renew(self, machine, lease):
        """True when the lease runs another LEASE_MINUTES; its commands' deadlines move with it."""
        try:
            self.call("PATCH", "/api/v1/terminal-reservations", {"agent_id": machine["agent"], "duration_minutes": LEASE_MINUTES},
                      self.lease_headers(lease), attempts=3)
            return True
        except (Exception, SystemExit):
            return False

    def release(self, machine, lease):
        try:
            self.call("DELETE", "/api/v1/terminal-reservations", {"agent_id": machine["agent"]}, self.lease_headers(lease), attempts=3)
        except (Exception, SystemExit):
            pass  # it expires by itself

    def sent(self, machine, command, key):
        """The operation sent to `machine` before under `key` with this very command, or None. A gate started again reads its
        results so: Effector may refuse to repeat an operation's key (HTTP 500, 000-KRN-0455)."""
        try:
            reply = self.call("GET", f"/api/v1/operations?agent_id={machine['agent']}&limit=300", attempts=3)
        except (Exception, SystemExit):
            return None
        ops = reply.get("operations", []) if isinstance(reply, dict) else reply
        return next(({"id": op["id"]} for op in ops if op.get("idempotency_key") == key and
                     (op.get("parameters") or {}).get("command") == command), None)

    def run(self, machine, command, timeout, reason, key, queue_ttl=6 * 3600, lease=None):
        body = {"agent_id": machine["agent"], "kind": "exec", "command": command, "timeout_seconds": timeout, "reason": reason,
                "idempotency_key": key, "queue_ttl_seconds": queue_ttl, **({"run_as": machine["run_as"]} if machine["run_as"] else {})}
        op = before = self.sent(machine, command, key)
        if op is None:
            try:
                op = self.call("POST", "/api/v1/operations", body, **({"headers": self.lease_headers(lease)} if lease else {}))
            except (Exception, SystemExit):  # sent all the same when the answer to an earlier attempt was lost
                op = before = self.sent(machine, command, key)
                if op is None:
                    raise
        oid = op.get("id") or op.get("operation_id")
        if before:
            print(f"{time.strftime('%H:%M:%S')} effector: operation {oid} ({reason[-60:]}) was sent before: followed", flush=True)
        while op.get("status") not in self.FINAL:
            time.sleep(5)
            try:
                op = self.call("GET", f"/api/v1/operations?id={oid}")
            except (Exception, SystemExit) as error:  # the operation runs on; a poll that fails is said, never silent (000-KRN-0402)
                print(f"{time.strftime('%H:%M:%S')} effector: a poll of operation {oid} ({reason[-60:]}) failed: {error}", flush=True)
        result = op.get("result") or {}
        return op.get("status"), result.get("exit_code"), (result.get("stdout") or "") + (result.get("stderr") or "")


class Gate:
    def __init__(self, commit, tag, effector, out, exact=False):
        self.commit, self.tag, self.effector, self.out = commit, tag, effector, out
        self.results, self.lock, self.trees = [], threading.Lock(), set()
        self.exact = exact  # the tree's ci_local.sh takes `--group =NAME` for that group alone
        # {machine: its pool lanes still building first} and the condition they wait on (000-KRN-0397).
        self.building, self.built = {}, threading.Condition(self.lock)
        # {lane: (session, PIN)}: the queue each lane holds, kept in `leases_path` (mode 0600) so that a gate started again
        # renews it; renewed every RENEW_SECONDS until `stopped` (000-KRN-0419).
        self.leases, self.leases_path, self.stopped, self.fresh = {}, None, threading.Event(), set()
        # The stop on a confirmed failure (000-KRN-0419): a group that fails holds the pool; it runs again on a machine where
        # nothing else runs, as soon as there is one (000-KRN-0487), and a second failure ends the gate red. `busy` counts the
        # operations running, `running` those of each machine, `failed` the groups waiting for their run alone, `ready`
        # each lane's images built.
        self.held = threading.Condition(self.lock)
        self.hold, self.red, self.busy, self.failed, self.done, self.ready, self.reruns = False, None, 0, [], False, {}, 0
        self.running = {}
        self.rerun_lane = None
        self.treeless = set()  # the pool's lanes that took groups in an earlier run and have no tree yet (000-KRN-0455)
        # {machine: factor} and {lane: when it is free}, for `pick` (000-KRN-0483).
        self.pace, self.free = dict(PACE), {}

    def lane(self, name):
        machine, _, n = name.partition("-")
        suffix = f"-{n}" if n else ""
        home = f"{MACHINES[machine].get('home', '/home/un')}/mind-core/{TRACK}{suffix}"
        return MACHINES[machine], f"{home}/gcu_undocumented_func", f"{MACHINES[machine].get('tmp', '/tmp')}/mind-{TRACK}{suffix}"

    def prelude(self, name):
        machine, clone, tmp = self.lane(name)
        return (f"{machine['env']}\nexport TMPDIR={tmp} GIT_TERMINAL_PROMPT=0; mkdir -p \"$TMPDIR\"\n"
                f". \"$HOME/.cargo/env\" 2>/dev/null\n")

    def submit(self, machine, command, timeout, reason, key, queue_ttl=6 * 3600, lane=None):
        lease = self.lease_of(lane) if lane else None
        try:
            if lease:
                return self.effector.run(machine, command, timeout, reason, key, queue_ttl, lease=lease)
            return self.effector.run(machine, command, timeout, reason, key, queue_ttl)
        except (Exception, SystemExit) as error:  # counted as a group not run, not as a pass
            return "error", None, str(error)

    def save_leases(self):
        if self.leases_path is None:
            return
        fd = os.open(self.leases_path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        with os.fdopen(fd, "w") as out:
            json.dump(self.leases, out)

    def lease_of(self, name):
        """The reservation lane `name` sends its work under: the one it holds, one an earlier run of this gate kept if it
        renews, else a new one; None without a queue to reserve (its work then ends at its own timeout)."""
        if not hasattr(self.effector, "reserve"):
            return None
        with self.lock:
            lease = self.leases.get(name)
            if lease and name in self.fresh:
                return tuple(lease)
        machine = self.lane(name)[0]
        if not (lease and self.effector.renew(machine, tuple(lease))):  # a lease an earlier run of this gate kept
            lease = self.effector.reserve(machine)
            if lease is None:
                self.log(f"{name}: no queue of {machine['agent']} reserved; its work ends at its own timeout")
        with self.lock:
            if lease:
                self.leases[name] = list(lease); self.fresh.add(name)
            else:
                self.leases.pop(name, None)
            self.save_leases()
        return tuple(lease) if lease else None

    def drop_lease(self, name):
        """Lane `name` has no more work: its queue goes back to the machine."""
        with self.lock:
            lease = self.leases.pop(name, None); self.fresh.discard(name)
            self.save_leases()
        if lease and hasattr(self.effector, "release"):
            self.effector.release(self.lane(name)[0], tuple(lease))

    def renew_leases(self):
        """Every RENEW_SECONDS, each lease held runs another LEASE_MINUTES, until the gate ends."""
        while not self.stopped.wait(RENEW_SECONDS):
            with self.lock:
                held = dict(self.leases)
            for name, lease in held.items():
                if not self.effector.renew(self.lane(name)[0], tuple(lease)):
                    self.log(f"{name}: its reservation was not renewed; its running work keeps its deadline, its next takes a new one")
                    with self.lock:
                        if self.leases.get(name) == lease:
                            self.leases.pop(name, None); self.fresh.discard(name)
                            self.save_leases()

    def release_leases(self):
        self.stopped.set()
        for name in list(self.leases):
            self.drop_lease(name)

    def log(self, text):
        with self.lock:
            print(f"{time.strftime('%H:%M:%S')} {text}", flush=True)

    def earlier(self, name):
        """IDs of another run's operations still queued or running in this lane's clone. Stopping a gate here leaves its
        operations running there: round 56 checked out its tree under round 55's and read their results as its own."""
        mark = re.compile(rf"^{TRACK} landing gate (\S+): .* on {re.escape(name)}$")
        try:
            ops = self.effector.active(self.lane(name)[0])
        except (Exception, SystemExit) as error:
            self.log(f"{name}: its active operations not listed ({error}); the tree goes ahead")
            return []
        return [op.get("id") for op in ops if (m := mark.match(op.get("reason") or "")) and m[1] != self.tag]

    def tree(self, name):
        machine, clone, _ = self.lane(name)
        waited = False
        while ids := self.earlier(name):
            if not waited:
                self.log(f"{name}: waits for an earlier run's operations in its clone to end: {', '.join(ids)}")
                waited = True
            time.sleep(60)
        command = self.prelude(name) + (
            f"[ -d {clone}/.git ] || {{ mkdir -p {os.path.dirname(clone)} && git clone -q {URL} {clone}; }} || exit 3\n"
            f"cd {clone} || exit 3\ngit merge --abort 2>/dev/null; git reset -q --hard\n"
            f"git fetch -q origin && git checkout -q --detach {self.commit} || exit 4\n"
            # The volume roots the build fills are ignored by git: a file an earlier candidate built would stay in them.
            f"rm -rf usb_root aarch64_root\necho \"TREE $(git rev-parse HEAD)\"\n")
        # A tree that waits half an hour leaves the lane out: its machine is off or another track holds it.
        status, code, output = self.submit(machine, command, 900, f"{TRACK} landing gate {self.tag}: the tree on {name}",
                                           f"land-{self.tag}-{name}-tree", queue_ttl=1800, lane=name)
        ok = status == "completed" and code == 0 and f"TREE {self.commit}" in output
        self.log(f"{name}: tree {'ready' if ok else f'FAILED ({status}, exit {code})'}")
        if ok:
            self.trees.add(name)
        return ok

    def group(self, name, part, group, n, alone=False):
        """Runs `group` on lane `name`: its rows, or None when the gate turned red before it could start. A pool's group
        waits while a failed one is held for its run alone; that run itself is `alone`."""
        machine, clone, _ = self.lane(name)
        logs = f"{machine.get('home', '/home/un')}/mind-core/{TRACK}/logs/{self.tag}/{name}-{n:02d}"
        command = self.prelude(name) + (
            f"cd {clone} || exit 3\n[ \"$(git rev-parse HEAD)\" = \"{self.commit}\" ] || {{ echo \"TREE MOVED\"; exit 5; }}\n"
            # Only the SSH client's host tests need sshd; a machine without it (i9) still runs the host part's other groups.
            + (f"[ -x \"${{MIND_SSHD:-/usr/sbin/sshd}}\" ] || export MIND_SSHD=/bin/true\n" if part == "host" and not group.startswith("host tests") else "")
            # A build runs below the suites' priority: on a machine with two lanes it would starve the other's QEMU (2026-10-30, i9).
            + ("nice -n 10 " if group in {b for names in BUILDS.values() for b in names} else "")
            + bounded(f"scripts/ci_local.sh --only {part} --group \"{'=' if self.exact else ''}{group}\" > \"$TMPDIR/land-group.out\" 2>&1",
                      GROUP_LIMIT, group, "$TMPDIR/land-group.limit")
            + f"grep -E '^(PASS|FAIL) +[0-9]+s ' \"$TMPDIR/land-group.out\"\n"
            # The suites' own logs too: ci_local.sh copies them only when it reaches its end (000-KRN-0210).
            f"mkdir -p {logs}; cp \"$TMPDIR/land-group.out\" \"$TMPDIR\"/mind-ci-local/*.log \"$TMPDIR\"/mind-core-*.log {logs}/ 2>/dev/null\n"
            f"if grep -q '^FAIL ' \"$TMPDIR/land-group.out\" || [ -e \"$TMPDIR/land-group.limit\" ]; then f=$(ls \"$TMPDIR\"/mind-ci-local/01-*.log 2>/dev/null | head -1);"
            f" echo \"--- {logs}\"; tail -n 20 \"$f\" 2>/dev/null | cut -c1-300; fi\ntrue\n")
        key = f"land-{self.tag}-{name}-{n:02d}-" + hashlib.sha256(command.encode()).hexdigest()[:12]  # a changed command is a new operation
        with self.held:
            if not alone:
                self.held.wait_for(lambda: not self.hold or self.red)
                if self.red:
                    return None
            self.busy += 1; self.running[name.split("-")[0]] = self.running.get(name.split("-")[0], 0) + 1
        try:
            status, code, output = self.submit(machine, command, GRACE, f"{TRACK} landing gate {self.tag}: {group} on {name}", key, lane=name)
        finally:
            with self.held:
                self.busy -= 1; self.running[name.split("-")[0]] -= 1
                self.held.notify_all()
        rows = parse_summary(output)
        if not rows:
            rows = [("ERROR", 0, group)]
            self.log(f"{name}: {group}: no result ({status}, exit {code}): {output[-500:]}")
        with self.lock:
            for state, secs, ran in rows:
                self.results.append({"group": ran, "state": state, "seconds": secs, "lane": name})
        for state, secs, ran in rows:
            self.log(f"{name}: {state} {secs}s {ran}" + ("" if state == "PASS" else f"\n{output[-1500:]}"))
        return rows

    def lane_run(self, name, entries, start=1, alone=False):
        if name not in self.trees and not self.tree(name):
            with self.lock:
                self.results.extend({"group": g, "state": "ERROR", "seconds": 0, "lane": name} for _, g in entries)
            return
        broken = set()  # parts whose build failed here: their groups would test the clone's previous image
        builds = {b: part for part, names in BUILDS.items() for b in names}
        for n, (part, group) in enumerate(entries if self.exact else runs_for(entries), start):
            if part in broken or (group in builds and builds[group] in broken):
                with self.lock:
                    self.results.append({"group": group, "state": "ERROR", "seconds": 0, "lane": name})
                self.log(f"{name}: not run, its build failed here: {group}")
                continue
            rows = self.group(name, part, group, n, alone) or []
            if group in builds and any(state != "PASS" for state, _, _ in rows):
                broken.add(builds[group])

    def pool(self, lanes, queue, part_of, seconds, taken_path):
        """Each lane takes groups from the one queue until none it can run is left (`pick`). What each took is kept in
        `taken_path`, so a gate started again on the same candidate gives each lane the same groups first, in the same
        order: their operations' keys match, and Effector answers with the results it holds."""
        taken = json.loads(taken_path.read_text()) if taken_path.exists() else {}
        # A lane of an earlier gate that is not in this one (its machine off) gives its groups back (000-KRN-0418, r249b).
        taken = {lane: groups for lane, groups in taken.items() if lane in lanes}
        queue = [e for e in queue if not any(e[1] in groups for groups in taken.values())]
        self.treeless = {lane for lane in lanes if taken.get(lane) and lane not in self.trees}
        for machine in {lane.split("-")[0] for lane in lanes}:
            shared = [lane for lane in lanes if lane.split("-")[0] == machine]
            if len(shared) > 1:
                self.building[machine] = set(shared)
        archs = {lane: {BUILT_BY[part] for part, _ in queue if part in POOL_PARTS[lane.split("-")[0]]} for lane in lanes}
        self.free = {lane: time.monotonic() + sum(build_seconds(lane, arch) for arch in archs[lane]) for lane in lanes}
        confirm = threading.Thread(target=self.confirm, args=(lanes, part_of))
        confirm.start()
        threads = [threading.Thread(target=self.pool_lane, args=(lane, queue, part_of, seconds, taken, taken_path)) for lane in lanes]
        for thread in threads: thread.start()
        for thread in threads: thread.join()
        with self.held:
            self.done = True
            self.held.notify_all()
        confirm.join()
        if self.red:  # the verdict names them "not run"
            self.log(f"not run, the gate stopped red at {self.red}: {len(queue)} groups")
            return
        for part, group in queue:  # no lane could run it, or every lane that could lost its tree
            self.results.append({"group": group, "state": "ERROR", "seconds": 0, "lane": "-"})
            self.log(f"not run, no lane took it: {group}")

    def report(self, part, group, lane):
        """A group of the pool failed on `lane`: no group starts until it has run again alone (`confirm`)."""
        with self.held:
            self.failed.append((part, group, lane)); self.hold = True
            self.held.notify_all()
        self.log(f"{lane}: {group} failed; no group starts until it runs again alone (000-KRN-0419)")

    def again_lane(self, part, group, ran, lanes):
        """Where a failed group runs again: a build on another lane that builds its image (the one it failed on may be
        the cause), any other group on the rerun lane where it can run there, else where it ran."""
        arch = next((a for a, names in BUILDS.items() if group in names), None)
        able = lambda lane: (arch in {BUILT_BY[p] for p in POOL_PARTS[lane.split("-")[0]]}) if arch else part in POOL_PARTS[lane.split("-")[0]]
        if arch:
            others = [lane for lane in [self.rerun_lane, *lanes] if lane and lane != ran and lane in self.trees and able(lane)]
            return others[0] if others else ran
        return self.rerun_lane if self.rerun_lane in self.trees and able(self.rerun_lane) else ran

    def quiet_lane(self, lanes):
        """Where the first failed group can run again now with nothing beside it: `again_lane` once no operation runs; before
        that a lane whose machine runs nothing and is no slow one (its pace below 1.5), the rerun lane first and the one it
        failed on last. None while there is none. A build waits for the whole pool, as before."""
        part, group, ran = self.failed[0]
        if self.busy == 0:
            return self.again_lane(part, group, ran, lanes)
        if any(group in names for names in BUILDS.values()):
            return None
        fits = lambda lane: (lane in self.trees and not self.running.get(lane.split("-")[0]) and part in POOL_PARTS[lane.split("-")[0]]
                             and lane.split("-")[0] not in KEPT_OFF.get(group, ())
                             and self.pace.get(lane.split("-")[0], 1) < 1.5)
        return next((lane for lane in [self.rerun_lane, *(lane for lane in lanes if lane != ran), ran] if lane and fits(lane)), None)

    def confirm(self, lanes, part_of):
        """While the pool runs: each failed group runs again, alone on its machine (`quiet_lane`), and no other group starts
        until it has; a second failure ends the gate red, so that a round's red costs minutes, not the rest of the gate (the
        maintainer, 2026-12-19). What runs elsewhere meanwhile goes on to its end."""
        while True:
            with self.held:
                self.held.wait_for(lambda: self.quiet_lane(lanes) if self.failed else self.done)
                if not self.failed:
                    return
                lane = self.quiet_lane(lanes)
                part, group, ran = self.failed.pop(0)
            red = None
            built = {r["group"] for r in self.results if r["lane"] == lane and r["state"] == "PASS"}
            arch = next((a for a, names in BUILDS.items() if group in names), None)
            entries = builds_for({part}, part_of, built) if arch else builds_for({part}, part_of, built) + [(part, group)]
            self.log(f"{lane}: {group} runs again, alone")
            self.lane_run(lane, entries, start=90 + 5 * self.reruns, alone=True); self.reruns += 1
            last = [r["state"] for r in self.results if r["group"] == group and r["lane"] == lane]
            if not last or last[-1] != "PASS":
                red = group
            elif arch:
                self.ready.setdefault(lane, set()).add(arch)
            with self.held:
                if red:
                    self.red = red
                elif not self.failed:
                    self.hold = False
                self.held.notify_all()
                if not red and self.failed:
                    continue
            self.log(f"{red} failed again: the gate stops red (000-KRN-0419)" if red else "the failed groups passed alone; the pool goes on")
            if red:
                return

    def build(self, name, arch, part_of, ready, broken, n):
        """Builds `arch`'s image on lane `name` unless it is built or failed there; the lane's next group number."""
        if arch in ready or arch in broken:
            return n
        for _, build in builds_for({arch}, part_of):
            rows = self.group(name, part_of[build], build, n); n += 1
            if rows is None:  # the gate turned red
                return n
            if any(state != "PASS" for state, _, _ in rows):
                broken.add(arch)
                self.report(part_of[build], build, name)
                return n
        ready.add(arch)
        return n

    def built_first(self, name, wait):
        """Lane `name` has built what it builds first, or has no tree; with `wait`, it waits until its machine's other
        lanes have too (BUILDS_WAIT at most)."""
        machine = name.split("-")[0]
        with self.built:
            self.building.get(machine, set()).discard(name)
            self.built.notify_all()
            if wait and not self.built.wait_for(lambda: not self.building.get(machine), timeout=BUILDS_WAIT):
                self.log(f"{name}: starts its groups while {', '.join(sorted(self.building[machine]))} still build")

    def pool_lane(self, name, queue, part_of, seconds, taken, taken_path):
        try:
            self.pool_lane_work(name, queue, part_of, seconds, taken, taken_path)
        finally:
            with self.held:
                self.free.pop(name, None)
                self.held.notify_all()
            self.drop_lease(name)

    def pool_lane_work(self, name, queue, part_of, seconds, taken, taken_path):
        machine = name.split("-")[0]
        standing = False
        try:
            standing = name in self.trees or self.tree(name)
        finally:
            with self.held:
                if not standing:  # what it took in an earlier run of this gate goes back to the others (000-KRN-0455)
                    queue.extend((part_of[group], group) for group in taken.pop(name, []))
                    taken_path.write_text(json.dumps(taken, indent=1))
                self.treeless.discard(name)
                self.held.notify_all()
        if not standing:
            self.built_first(name, wait=False)
            return
        mine, ready, broken, n = list(taken.get(name, [])), self.ready.setdefault(name, set()), set(), 1
        if machine in self.building:
            # A machine with two lanes: each builds every image it may read first, and none runs a suite there until the
            # other has built too, so that no build runs beside the other lane's QEMU (000-KRN-0397, rounds 243d and 243e).
            with self.lock:
                parts = {part for part, _ in queue if part in POOL_PARTS[machine]} | {part_of[group] for group in mine}
            for arch in ("x86", "aarch64"):
                if any(BUILT_BY[part] == arch for part in parts):
                    n = self.build(name, arch, part_of, ready, broken, n)
            self.built_first(name, wait=True)
        while True:
            with self.held:
                self.held.wait_for(lambda: not self.hold or self.red)
                if self.red:
                    return
            if mine:
                group = mine.pop(0)
                part = part_of[group]
            else:
                with self.held:
                    now = time.monotonic()
                    free = {lane: now if lane == name else max(now, at) for lane, at in self.free.items()}
                    entry = pick(queue, name, ready, seconds, broken, free, self.pace)
                    if entry is None:
                        if not self.treeless and pick(queue, name, ready, seconds, broken) is None:
                            return
                        # A lane without its tree may give its groups back, and a faster lane that is to take what is left
                        # here may be lost or late: looked at again each LOOK_AGAIN.
                        self.free[name] = now
                        self.held.wait(timeout=LOOK_AGAIN)
                        continue
                    queue.remove(entry)
                    part, group = entry
                    self.free[name] = now + (0 if BUILT_BY[part] in ready else build_seconds(name, BUILT_BY[part])) + seconds.get(group, DEFAULT_SECONDS) * self.pace.get(machine, 1)
                    taken.setdefault(name, []).append(group)
                    taken_path.write_text(json.dumps(taken, indent=1))
            arch = BUILT_BY[part]
            n = self.build(name, arch, part_of, ready, broken, n)
            if arch in broken:  # its groups here would test the clone's previous image: another lane takes this one
                with self.lock:
                    taken[name].remove(group)
                    queue.append((part, group))
                    taken_path.write_text(json.dumps(taken, indent=1))
                self.log(f"{name}: its {arch} build failed here; {group} goes back to the queue")
                continue
            rows = self.group(name, part, group, n); n += 1
            if rows is None:  # the gate turned red before it started: it goes back unrun
                with self.lock:
                    queue.append((part, group))
                return
            if any(state != "PASS" for state, _, _ in rows):
                self.report(part, group, name)

    def save(self, expected, problems):
        self.out.write_text(json.dumps({"commit": self.commit, "tag": self.tag, "green": not problems, "problems": problems,
                                        "expected": expected, "results": self.results}, indent=1))


def cmd_gate(args):
    state = load_state()
    commit = state["candidate"]
    tree = WORK / "candidate"
    if git("rev-parse", "HEAD", cwd=tree) != commit:
        raise SystemExit(f"{tree} is not at the candidate {commit[:12]}")
    parts = ci_groups(tree)
    part_of = {group: part for part, groups in parts.items() for group in groups}
    lanes = args.lanes.split(",") if args.lanes else None
    expected = [g for groups in parts.values() for g in groups]
    exact = "--group =NAME" in (tree / "scripts/ci_local.sh").read_text()  # the candidate's own ci_local.sh
    builds = {b for names in BUILDS.values() for b in names}
    pool_lanes = [lane for lane in POOLS[args.preset] if not lanes or lane in lanes]
    queue = [(part_of[g], g) for g in expected if g not in builds]
    seconds = estimates(WORK, expected)
    pace = paces(WORK)
    for machine, times in build_times(WORK).items():
        BUILD_SECONDS.setdefault(machine, {}).update(times)
    print("paces: " + ", ".join(f"{machine} {pace.get(machine, 1):.2f}" for machine in dict.fromkeys(lane.split("-")[0] for lane in pool_lanes)))
    taken, minutes, left = simulate(pool_lanes, queue, seconds, pace)
    for lane, groups in taken.items():
        print(f"{lane} (estimated): " + "; ".join(groups))
    print(f"pool {args.preset}: about {minutes} minutes if the estimates hold" + (f"; no lane runs {left}" if left else ""))
    if args.dry_run:
        return
    published = state.get("published")
    # The machines fetch the candidate by its hash: the branch holds it at its tip or under a later push (round 41).
    if not published or git("fetch", "-q", "origin", published, check=False).returncode != 0 or \
            git("merge-base", "--is-ancestor", commit, "FETCH_HEAD", check=False).returncode != 0:
        raise SystemExit(f"the candidate {commit[:12]} is not on origin: run `scripts/land.sh candidate --push`")
    tag = args.tag or "land-" + commit[:8]
    out = WORK / f"gate-{commit[:12]}.json"
    effector = Effector()
    gate = Gate(commit, tag, effector, out, exact)
    gate.rerun_lane, gate.pace = args.rerun_lane, pace
    # The lanes' reservations: those an earlier run of this gate kept are renewed, not taken again (000-KRN-0419).
    gate.leases_path = WORK / f"gate-{commit[:12]}-leases.json"
    try:
        gate.leases = json.loads(gate.leases_path.read_text()) if gate.leases_path.exists() else {}
    except ValueError:
        gate.leases = {}
    threading.Thread(target=gate.renew_leases, daemon=True).start()
    try:
        green, problems = run_gate(args, gate, effector, pool_lanes, queue, part_of, seconds, expected, commit)
    finally:
        gate.release_leases()
    gate.save(expected, problems)
    print(f"gate {tag} on {commit[:12]}: {'GREEN' if green else 'RED'}; record {out}")
    if gate.red:
        print(f"  stopped at {gate.red}, which failed again alone")
    for problem in problems:
        print(f"  {problem}")
    sys.exit(0 if green else 1)


def run_gate(args, gate, effector, pool_lanes, queue, part_of, seconds, expected, commit):
    """The gate's groups, then each failed or unrun group once more, alone: (green, problems)."""
    endpoints = effector.endpoints()
    pool_lanes, off = online_lanes(pool_lanes, endpoints)
    for lane, seen in off.items():
        gate.log(f"{lane}: its machine is off (last seen {seen}); the other lanes take its groups")
    for machine, load in machine_loads(pool_lanes, endpoints).items():
        gate.log(f"{machine}: {load}")
    gate.pool(pool_lanes, queue, part_of, seconds, WORK / f"gate-{commit[:12]}-taken.json")
    gate.log("lanes: " + "; ".join(f"{lane} {m} min, {n} groups" for lane, (m, n) in sorted(lane_minutes(gate.results).items())))
    _, problems = verdict(expected, gate.results)
    if gate.red:  # confirmed in the pool: nothing more runs
        return verdict(expected, gate.results)
    # A group that failed runs once more, alone, before the gate is called red (docs/effector.md, section 1).
    again = [g for g in expected if any(p.startswith(g + ":") for p in problems)]
    for i, group in enumerate(again, gate.reruns):
        part = part_of[group]
        ran = next((r["lane"] for r in gate.results if r["group"] == group and r["lane"] in pool_lanes), None)
        lane = args.rerun_lane or ran or next(l for l in pool_lanes if part in POOL_PARTS[l.split("-")[0]])
        built = {r["group"] for r in gate.results if r["lane"] == lane and r["state"] == "PASS"}
        gate.lane_run(lane, builds_for({part}, part_of, built) + [(part, group)], start=90 + 5 * i, alone=True)
    return verdict(expected, gate.results)


# --- Main and the answers ----------------------------------------------------------------------------------------

TEXT_DIRS = ("issues/", "issues-done/", "issues-human/", "issues-critica/", "issues-critica-done/", "docs/", "knowledge/", "constitution/")
TEXT_FILES = {"AGENTS.md", "CONTRIBUTING.md", "TRACKS.md", "README.md", "ROADMAP.md", "ROADMAP_RU.md", "SECURITY.md", "CODE_OF_CONDUCT.md"}


def text_only(path):
    """Whether a changed file is one of AGENTS.md's text-only files, which need no gate."""
    if path in TEXT_FILES:
        return True
    if path.startswith("issues-audit/") and "/repro/" not in path:
        return path.endswith(".md")
    return path.startswith(TEXT_DIRS) and path.endswith((".md", ".done"))  # a closed issue is Markdown under .done


def cmd_push(_args):
    state = load_state()
    commit, base = state["candidate"], state["base"]
    record = WORK / f"gate-{commit[:12]}.json"
    if not record.exists() or not json.loads(record.read_text()).get("green"):
        raise SystemExit(f"no green gate recorded for {commit[:12]} ({record})")
    git("fetch", "-q", "origin", "main")
    main = git("rev-parse", "origin/main")
    tree = WORK / "candidate"
    if main != base:
        if git("merge-base", "--is-ancestor", base, main, check=False).returncode != 0:
            raise SystemExit("main was rewritten since the candidate was built")
        changed = git("diff", "--name-only", base, main).splitlines()
        code = [path for path in changed if not text_only(path)]
        if code:
            raise SystemExit(f"main moved with code since the candidate ({', '.join(code[:5])}): build and gate a new one")
        if git("merge-base", "--is-ancestor", main, "HEAD", cwd=tree, check=False).returncode != 0:
            # Text only: merged in without a gate (AGENTS.md, section 4).
            message = f"Merge main ({main[:12]}, text only) into the landing candidate" + (f"\n\n{TRAILER}" if TRAILER else "")
            if git("merge", "--no-ff", "-q", "-m", message, main, cwd=tree, check=False).returncode != 0:
                raise SystemExit(f"main's text conflicts with the candidate: resolve the merge in {tree}, commit it and run push again")
        head = git("rev-parse", "HEAD", cwd=tree)
        # The gated tree may gain text only, from the merge or from the integrator's hand after a conflict.
        if git("merge-base", "--is-ancestor", commit, head, cwd=tree, check=False).returncode != 0:
            raise SystemExit(f"{tree} no longer holds the candidate {commit[:12]}: build a new one")
        code = [path for path in git("diff", "--name-only", commit, head, cwd=tree).splitlines() if not text_only(path)]
        if code:
            raise SystemExit(f"the merge in {tree} changes code ({', '.join(code[:5])}): build and gate a new candidate")
        commit = head
    git("push", "origin", f"{commit}:refs/heads/main")
    state["landed_as"] = commit
    state_path().write_text(json.dumps(state, indent=1))
    print(f"main = {commit[:12]}: " + ", ".join(e["branch"] for e in state["landed"]))


def cmd_announce(args):
    state = load_state()
    landed_as = state.get("landed_as")
    extra = dict(item.split("=", 1) for item in args.ret)
    # Without a landing only the requests named here are returned: the others stay queued for the next round.
    lines = [f"**Landed:** `{e['request']}` — `{e['branch']}` {e['commit'][:12]}" for e in state["landed"]] if landed_as else []
    lines += [f"**Returned:** `{e['request']}` — {e['why']}" for e in state["returned"]]
    lines += [f"**Returned:** `{name}` — {why}" for name, why in extra.items()]
    lines += [f"**Superseded:** `{name}` — a newer request of its branch" for name in state["superseded"]]
    if not lines:
        raise SystemExit("nothing to announce")
    now = datetime.datetime.now(datetime.timezone.utc)
    name = f"LANDING/{now:%Y-%m-%dT%H%M}Z-{TRACK}-{'landed' if landed_as else 'round'}-{state['candidate'][:8]}.md"
    head = (f"# {'Landed in `main` ' + landed_as[:12] if landed_as else 'A landing round without a landing'}\n\n"
            f"**From:** {TRACK} · **To:** ALL · **Written:** {now:%Y-%m-%d %H:%M} UTC · **Concerns:** the landing queue, "
            f"candidate {state['candidate'][:12]} on `main` {state['base'][:12]}\n\n")
    msgs = worktree("messages", f"origin/{MESSAGES}")
    git("fetch", "-q", "origin", MESSAGES, cwd=msgs)
    git("checkout", "-q", "--detach", f"origin/{MESSAGES}", cwd=msgs)
    path = msgs / name
    path.parent.mkdir(exist_ok=True)
    path.write_text(head + "\n".join(lines) + "\n")
    git("add", name, cwd=msgs)
    git("commit", "-q", "-m", f"{TRACK} → ALL: landing round {state['candidate'][:12]}" + (f"\n\n{TRAILER}" if TRAILER else ""), cwd=msgs)
    for _ in range(3):
        if git("push", "-q", "origin", f"HEAD:{MESSAGES}", cwd=msgs, check=False).returncode == 0:
            print(f"announced in {name}")
            return
        git("fetch", "-q", "origin", MESSAGES, cwd=msgs)
        git("rebase", "-q", f"origin/{MESSAGES}", cwd=msgs)  # only this unpushed message moves; never forced
    raise SystemExit("could not push the answer")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("queue")
    candidate = sub.add_parser("candidate")
    candidate.add_argument("--exclude", action="append", default=[], metavar="BRANCH")
    candidate.add_argument("--push", action="store_true")
    gate = sub.add_parser("gate")
    gate.add_argument("--preset", choices=sorted(POOLS), default="pool")
    gate.add_argument("--lanes", help="only these lanes, comma-separated (acc1, acc2, pcu, x32, x32-2)")
    gate.add_argument("--rerun-lane", help="where a failed group runs again (default: where it failed)")
    gate.add_argument("--tag")
    gate.add_argument("--dry-run", action="store_true")
    resolve = sub.add_parser("resolve")
    resolve.add_argument("--done", action="store_true")
    resolve.add_argument("request")
    sub.add_parser("push")
    announce = sub.add_parser("announce")
    announce.add_argument("--return", dest="ret", action="append", default=[], metavar="REQUEST=REASON")
    args = parser.parse_args(argv)
    {"queue": cmd_queue, "candidate": cmd_candidate, "resolve": cmd_resolve, "gate": cmd_gate, "push": cmd_push,
     "announce": cmd_announce}[args.command](args)


if __name__ == "__main__":
    main()
