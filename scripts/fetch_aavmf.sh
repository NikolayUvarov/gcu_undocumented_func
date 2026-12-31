#!/usr/bin/env bash
# The aarch64 firmware the QEMU suites start (000-KRN-0485): prints the directory that holds AAVMF_CODE.fd and AAVMF_VARS.fd.
# The system's, /usr/share/AAVMF, where it is older than 2025: 2025.11, Ubuntu 26.04's, stops at once on QEMU's `-cpu max`.
# There Ubuntu 24.04's build is fetched once into a cache, checked by SHA-256, without root.
# MIND_AAVMF=<directory> uses that one instead; the cache is ${XDG_CACHE_HOME:-$HOME/.cache}/mind-aavmf.
set -euo pipefail
SYSTEM=/usr/share/AAVMF
VERSION=2024.02-2ubuntu0.10
DEB=qemu-efi-aarch64_${VERSION}_all.deb
DEB_SHA256=fad8e80e929cd00dae8c5c8e5dd3ec85f37d9a832eea776957e5e2cf86ef2ab5
CODE_SHA256=545e2eda871a00dba51c0df48a34829fe3b0de6ec10ea760c75f1fc1c6a29dc5
VARS_SHA256=b3b855c5a80310168051164986855692d1bdb06e67619856177965cd87c6774f
SOURCES=("http://archive.ubuntu.com/ubuntu/pool/main/e/edk2/$DEB" "https://launchpad.net/ubuntu/+archive/primary/+files/$DEB")

if [[ -n ${MIND_AAVMF:-} ]]; then
    [[ -f $MIND_AAVMF/AAVMF_CODE.fd && -f $MIND_AAVMF/AAVMF_VARS.fd ]] || { echo "MIND_AAVMF=$MIND_AAVMF: no AAVMF_CODE.fd and AAVMF_VARS.fd there" >&2; exit 1; }
    echo "$MIND_AAVMF"; exit 0
fi
installed=$(dpkg-query -W -f='${Version}' qemu-efi-aarch64 2>/dev/null || true)
if [[ -f $SYSTEM/AAVMF_CODE.fd && -f $SYSTEM/AAVMF_VARS.fd ]] && [[ ! ${installed%%.*} =~ ^[0-9]+$ || ${installed%%.*} -lt 2025 ]]; then echo "$SYSTEM"; exit 0; fi
DIR=${XDG_CACHE_HOME:-$HOME/.cache}/mind-aavmf/$VERSION
right() { printf '%s  %s\n' "$CODE_SHA256" "$1/AAVMF_CODE.fd" "$VARS_SHA256" "$1/AAVMF_VARS.fd" | sha256sum -c --quiet - >/dev/null 2>&1; }
if right "$DIR"; then echo "$DIR"; exit 0; fi
mkdir -p "$DIR"
WORK=$(mktemp -d "$DIR/fetch.XXXXXX")
trap 'rm -rf "$WORK"' EXIT
fetched=
for url in "${SOURCES[@]}"; do
    if curl -fsSL --retry 2 -o "$WORK/$DEB" "$url" && echo "$DEB_SHA256  $WORK/$DEB" | sha256sum -c --quiet -; then fetched=$url; break; fi
    echo "fetch_aavmf: $url: not fetched, or not the pinned bytes" >&2
done
[[ -n $fetched ]] || { echo "fetch_aavmf: $DEB from none of its sources" >&2; exit 1; }
# A .deb is an ar archive; its data member holds usr/share/AAVMF/.
if command -v dpkg-deb >/dev/null; then dpkg-deb -x "$WORK/$DEB" "$WORK/x"; else
    (cd "$WORK" && ar x "$DEB" && mkdir x && tar -C x -xf data.tar.*); fi
mkdir "$WORK/out"
cp -L "$WORK/x/usr/share/AAVMF/AAVMF_CODE.fd" "$WORK/x/usr/share/AAVMF/AAVMF_VARS.fd" "$WORK/x/usr/share/doc/qemu-efi-aarch64/copyright" "$WORK/out/"
right "$WORK/out" || { echo "fetch_aavmf: the files in $DEB are not the pinned ones" >&2; exit 1; }
# Another run on the machine may read them now: each file takes its place whole.
for name in copyright AAVMF_VARS.fd AAVMF_CODE.fd; do mv "$WORK/out/$name" "$DIR/$name"; done
echo "fetch_aavmf: $DEB from $fetched" >&2
echo "$DIR"
