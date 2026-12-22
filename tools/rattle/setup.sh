#!/usr/bin/env bash
# 800-LNK-0062: installs Anthropic's Rattle toolchain (research preview, Apache-2.0) outside the repository and bootstraps it.
# Usage: tools/rattle/setup.sh [--check-only] [--no-bootstrap]
# Env: RATTLE_HOME (default ~/rattle-toolchain), RATTLE_COMMIT (pinned below), BAZELISK_VERSION, BAZELISK_SHA256.
set -euo pipefail

RATTLE_HOME="${RATTLE_HOME:-$HOME/rattle-toolchain}"
RATTLE_REPO="https://github.com/anthropics/rattle.git"
RATTLE_COMMIT="${RATTLE_COMMIT:-3237c1496bb7566637d2bacf51c67d8c984d4e56}"
BAZELISK_VERSION="${BAZELISK_VERSION:-v1.31.0}"
BAZELISK_SHA256="${BAZELISK_SHA256:-37c6c243a5a0d2cb6a16a74012c108c47ae9eb5c0455251881e66e7f393a4ce1}"
BIN="$RATTLE_HOME/bin"
SRC="$RATTLE_HOME/rattle"
LOG="$RATTLE_HOME/logs"
CHECK_ONLY=0; BOOTSTRAP=1
for a in "$@"; do
  case "$a" in
    --check-only) CHECK_ONLY=1 ;;
    --no-bootstrap) BOOTSTRAP=0 ;;
    *) echo "unknown option: $a" >&2; exit 2 ;;
  esac
done

say() { printf '[rattle-setup] %s\n' "$*"; }
fail() { printf '[rattle-setup] FAIL: %s\n' "$*" >&2; exit 1; }

# The README's requirements: x86-64 Linux with AVX2, 32 GiB to bootstrap, ~10 GB disk (100 GB for its own tests), Bash 4.4+, coreutils 8.31+, gcc, rustup.
check() {
  local ok=1
  [ "$(uname -s)/$(uname -m)" = "Linux/x86_64" ] || { say "need x86-64 Linux, have $(uname -s)/$(uname -m)"; ok=0; }
  grep -qw avx2 /proc/cpuinfo || { say "the processor lacks AVX2"; ok=0; }
  grep -qw avx512f /proc/cpuinfo || say "note: no AVX-512 (only the zlib demo's fast path needs it)"
  local mem_gib; mem_gib=$(( $(awk '/MemTotal/ {print $2}' /proc/meminfo) / 1048576 ))
  [ "$mem_gib" -ge 30 ] || { say "bootstrap wants 32 GiB, have ${mem_gib} GiB"; ok=0; }
  mkdir -p "$RATTLE_HOME"
  local free_gib; free_gib=$(( $(df -Pk "$RATTLE_HOME" | awk 'NR==2 {print $4}') / 1048576 ))
  [ "$free_gib" -ge 30 ] || { say "want 30 GB free under $RATTLE_HOME, have ${free_gib} GB"; ok=0; }
  [ "${BASH_VERSINFO[0]}" -gt 4 ] || { [ "${BASH_VERSINFO[0]}" -eq 4 ] && [ "${BASH_VERSINFO[1]}" -ge 4 ]; } || { say "need Bash 4.4+"; ok=0; }
  local cu; cu=$(ls --version | head -1 | grep -oE '[0-9]+\.[0-9]+$')
  printf '%s\n8.31\n' "$cu" | sort -V -C 2>/dev/null && { say "need coreutils 8.31+, have $cu"; ok=0; } || true
  for t in git gcc curl sha256sum rustup cargo; do command -v "$t" >/dev/null || { say "missing: $t"; ok=0; }; done
  say "cpus $(nproc), memory ${mem_gib} GiB, free ${free_gib} GB under $RATTLE_HOME"
  [ "$ok" = 1 ] || fail "requirements not met"
  say "requirements met"
}

install_bazelisk() {
  mkdir -p "$BIN"
  if [ -x "$BIN/bazel" ] && echo "$BAZELISK_SHA256  $BIN/bazel" | sha256sum -c --quiet 2>/dev/null; then
    say "bazelisk $BAZELISK_VERSION present"; return
  fi
  local tmp; tmp=$(mktemp -d)
  curl -fsSL -o "$tmp/bazelisk" "https://github.com/bazelbuild/bazelisk/releases/download/$BAZELISK_VERSION/bazelisk-linux-amd64"
  echo "$BAZELISK_SHA256  $tmp/bazelisk" | sha256sum -c --quiet || fail "bazelisk checksum mismatch"
  install -m 755 "$tmp/bazelisk" "$BIN/bazel"; rm -rf "${tmp:?}"
  say "bazelisk $BAZELISK_VERSION installed as $BIN/bazel"
}

fetch_rattle() {
  if [ ! -d "$SRC/.git" ]; then
    git clone --filter=blob:none --no-checkout "$RATTLE_REPO" "$SRC"
  fi
  git -C "$SRC" fetch -q origin "$RATTLE_COMMIT" 2>/dev/null || git -C "$SRC" fetch -q origin
  git -C "$SRC" checkout -q --detach "$RATTLE_COMMIT"
  [ "$(git -C "$SRC" rev-parse HEAD)" = "$RATTLE_COMMIT" ] || fail "checkout is not $RATTLE_COMMIT"
  say "rattle at $RATTLE_COMMIT in $SRC"
}

bootstrap() {
  mkdir -p "$LOG"
  (cd "$SRC/antt" && rustup target add x86_64-unknown-linux-musl)
  if [ -x "$SRC/rattle/build/rattle" ]; then say "compiler already built: $SRC/rattle/build/rattle"; return; fi
  say "bootstrapping (4-6 h on 12 cores, may be silent for an hour); log $LOG/bootstrap.log"
  local t0=$SECONDS
  (cd "$SRC/rattle" && PATH="$BIN:$PATH" ./bootstrap.sh) >"$LOG/bootstrap.log" 2>&1 || fail "bootstrap failed, see $LOG/bootstrap.log"
  say "bootstrap done in $(( (SECONDS - t0) / 60 )) min"
}

smoke() {
  say "smoke test: prove and run //tests/programs/cat"
  local out; out=$(cd "$SRC/rattle" && echo hello | PATH="$BIN:$PATH" bazel run //tests/programs/cat 2>"$LOG/smoke.log")
  [ "$out" = "hello" ] || fail "smoke test printed '$out', see $LOG/smoke.log"
  say "smoke test PASS"
}

check
[ "$CHECK_ONLY" = 1 ] && exit 0
install_bazelisk
fetch_rattle
[ "$BOOTSTRAP" = 1 ] || { say "stopped before bootstrap (--no-bootstrap)"; exit 0; }
bootstrap
smoke
say "ready: compiler $SRC/rattle/build/rattle, bazel $BIN/bazel"
