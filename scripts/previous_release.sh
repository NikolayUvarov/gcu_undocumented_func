#!/usr/bin/env bash
# 801-UPD-0038 and 0040 (801 S4): the release `main` held before this tree, built in a worktree of its own, updates itself
# to this tree's release through its own updater (tests/qemu_smoke.py --suites previous). Usage: previous_release.sh [x86_64|aarch64].
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
arch=${1:-x86_64}
case $arch in
    x86_64) harness=(--qemu qemu-system-x86_64 --firmware "${OVMF:-/usr/share/ovmf/OVMF.fd}") ;;
    aarch64) harness=(--arch aarch64) ;;
    *) echo "previous_release.sh: x86_64 or aarch64, not $arch"; exit 2 ;;
esac
# main before this tree's change: the merge base with origin/main; for main itself, the commit before it.
git fetch -q origin main 2>/dev/null || true
base=$(git merge-base HEAD origin/main)
[[ $base == "$(git rev-parse HEAD)" ]] && base=$(git rev-parse HEAD^1)
tmp=${TMPDIR:-/tmp}
# One previous tree for each architecture, moved on to each new base, so that its build goes on from the last one: a build
# from nothing was 3068 of the group's 3472 s on acc-2, after any commit to main (000-KRN-0487).
out=$tmp/mind-previous-$arch
git worktree prune
if [[ ! -e $out/.git ]] || ! git -C "$out" checkout -q --detach --force "$base"; then
    git worktree remove --force "$out" 2>/dev/null || rm -rf "$out"
    git worktree add -q --detach "$out" "$base"
fi
echo "THE PREVIOUS RELEASE ($arch): $(git log -1 --format='%h %s' "$base")"
# The build below the suites' priority: beside another gate lane at full priority it starved that lane's QEMU (000-KRN-0349).
if ! (cd "$out" && ARCH=$arch nice -n 10 ./02_build.sh) > "$tmp/mind-previous-$arch-build.log" 2>&1; then
    tail -30 "$tmp/mind-previous-$arch-build.log"
    echo "FAIL: the previous release ($base) did not build for $arch"
    exit 1
fi
exec python3 tests/qemu_smoke.py "${harness[@]}" --suites previous --previous-tree "$out"
