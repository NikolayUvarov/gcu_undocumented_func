#!/usr/bin/env python3
"""Every QEMU suite of tests/qemu_smoke.py is run by a group of the gate, or is named here with the reason why not
(000-ASR-0018). A suite nobody runs keeps passing in its author's words while the code under it changes.

A suite counts as run when a group names it, or when each of the checks its branch calls is called on the way of a suite
that a group names (`sshd` is within `tls`, `phone` within `tablet`). Read from the sources; nothing is started.
"""
from pathlib import Path
import ast
import re

ROOT = Path(__file__).resolve().parents[1]
# The scripts the gate's groups are written in, and those that a group starts.
GROUPS = ("scripts/ci_local.sh", "scripts/previous_release.sh", "scripts/rattle_programs.sh")
# Suite: why no group runs it. A suite that a group runs, or that is gone, must not stand here.
BY_HAND = {
    "effector-direct": "18 minutes under TCG, 11 of them one file of 100 MiB (750-EFF-0046)",
    "effector-live": "needs a real Effector server and its owner's configuration (750-EFF-0012)",
    "latency": "a measurement, compared by a person (205-APP-0193)",
    "mrc": "fails since ABI 58: the compiler and what it builds name ABI 57 (DEV asked, 2026-12-31); its place is the group of mgit and mbuild",
    "reef": "a measurement of 30 minutes and more (000-APP-0171)",
    "serialload": "loads the machine on purpose, which would fail the other lanes' groups (000-KRN-0188)",
    "ttsneural": "needs the model disk of the neural voice, which is not in the repository (252-APP-0128)",
}


def suite_names(test):
    """The names that `suite == "x"` and `suite in ("x", "y")` compare with, in the condition `test`."""
    names = set()
    for node in ast.walk(test):
        if isinstance(node, ast.Compare) and isinstance(node.left, ast.Name) and node.left.id == "suite" and isinstance(node.ops[0], (ast.Eq, ast.In)):
            names |= {c.value for c in ast.walk(node.comparators[0]) if isinstance(c, ast.Constant) and isinstance(c.value, str)}
    return names


def checks_of(source):
    """(suite: the functions its branch or its row of the table names, function: the functions it names)."""
    tree = ast.parse(source)
    functions = {node.name: node for node in tree.body if isinstance(node, ast.FunctionDef)}
    checks = {name for name in functions if name.endswith(("_suite", "_check"))}
    named = lambda node: {n.id for n in ast.walk(node) if isinstance(n, ast.Name) and n.id in checks}
    suites = {}
    for node in ast.walk(functions["main"]):
        if isinstance(node, ast.If):
            calls = set().union(*map(named, node.body))
            for suite in suite_names(node.test):
                suites.setdefault(suite, set()).update(calls)
        # The table of the suites that take a running machine and nothing else: {"normal": normal_suite, ...}[suite](vm).
        if isinstance(node, ast.Subscript) and isinstance(node.value, ast.Dict) and isinstance(node.slice, ast.Name) and node.slice.id == "suite":
            for key, value in zip(node.value.keys, node.value.values):
                suites.setdefault(key.value, set()).update(named(value))
    return suites, {name: named(functions[name]) - {name} for name in checks}


def gate_names(scripts):
    """The suites the groups' commands name; a comment names none."""
    lines = [line for script in scripts for line in script.split("\n") if not line.lstrip().startswith("#")]
    return {name for given in re.findall(r"--suites[ =]([a-z0-9_,-]+)", "\n".join(lines)) for name in given.split(",")}


def reached(starts, calls):
    seen, todo = set(), list(starts)
    while todo:
        name = todo.pop()
        if name not in seen:
            seen.add(name)
            todo += calls[name]
    return seen


def findings(source, scripts, by_hand):
    suites, calls = checks_of(source)
    gate = gate_names(scripts)
    run = reached(set().union(*(suites.get(name, set()) for name in gate)), calls)
    left = {name for name, own in suites.items() if name not in gate and not (own and own <= run)}
    return ([f"{name}: a group names it, and qemu_smoke.py has no such suite" for name in sorted(gate - set(suites))]
            + [f"{name}: no group of scripts/ci_local.sh runs it, and tests/gate_suites_test.py does not say why" for name in sorted(left - set(by_hand))]
            + [f"{name}: named in BY_HAND, but {'a group runs it' if name in suites else 'there is no such suite'}" for name in sorted(set(by_hand) - left)])


def self_test():
    source = '''
def a_suite(vm): shared_check(vm)
def b_suite(vm): pass
def shared_check(vm): deep_check(vm)
def deep_check(vm): pass
def lone_check(vm): pass
def main():
    for suite in suites:
        if suite == "deep":
            deep_check(1)
        if suite in ("lone", "pair"):
            lone_check(1)
        if suite == "bare":
            print(1)
        {"a": a_suite, "b": b_suite}[suite](vm)
'''
    groups = ['"one|$X86 --suites a,b"\n# "two|$X86 --suites lone"']
    lone = [f"{n}: no group of scripts/ci_local.sh runs it, and tests/gate_suites_test.py does not say why" for n in ("bare", "lone", "pair")]
    assert findings(source, groups, {}) == lone, findings(source, groups, {})
    assert findings(source, groups, {"bare": "", "lone": "", "pair": ""}) == []
    assert findings(source, ['"one|$X86 --suites a,b,pair,bare"'], {}) == []  # `lone` is what `pair` runs
    assert findings(source, ['"one|$X86 --suites=a,b,pair,bare,typo"'], {"a": "", "gone": ""}) == [
        "typo: a group names it, and qemu_smoke.py has no such suite", "a: named in BY_HAND, but a group runs it", "gone: named in BY_HAND, but there is no such suite"]


def main():
    self_test()
    source = (ROOT / "tests/qemu_smoke.py").read_text(encoding="utf-8")
    found = findings(source, [(ROOT / name).read_text(encoding="utf-8") for name in GROUPS], BY_HAND)
    assert not found, "\n".join(found)
    print(f"PASS: each of the {len(checks_of(source)[0])} QEMU suites is run by a group of the gate, but {len(BY_HAND)} run by hand: {', '.join(BY_HAND)}")


if __name__ == "__main__":
    main()
