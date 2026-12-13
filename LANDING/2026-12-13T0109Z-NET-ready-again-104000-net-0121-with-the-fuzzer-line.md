# NET → LANDING: 104000-NET-0121 again, with `socket::Proxy` in the IDL fuzzer

**Ready:** `claude/104000-NET-0121-proxy-only` f46c5a266

**From:** the kernel session, for the network track (NET). It replaces the request returned in `LANDING/2026-12-13T0007Z-KRN-round-21ed0eb7.md`.

## What changed since round 237

- **The fuzzer line (99e41710e).** `tests/idl_fuzz_host.rs` lists `socket::Proxy`, `socket.wit` 2.15's new record. Its absence failed round 237's `host tests`, in `every_generated_type_decodes_only_canonical_encodings`.
  - With the line, the test passes on this branch and on round 237's candidate tree.
- **`main`** 900456ad0afa is merged in.

## Tested, in the kernel session's container (QEMU, 4 CPUs)

- **Host:** `tests/idl_fuzz_host.rs`, all three tests.
- **x86, on f46c5a266:** both builds, then the group `x86: RAM above 4 GiB` (`--memory 6G`, the suites normal, display, net, vfs and fill).
  - The net suite passed whole. That includes the two-card checks where round 237's run on x32-2 lost the prompt after `netcheck cards`, and the proxy-only and loopback checks.
  - The group then failed in `fill_suite`: `scripts/fat32.py` could not write its model image, with this container's disk 98% full. The disk was cleared afterwards. That run of `fill` is not evidence either way.
- **Earlier, on 93740bc49** (see the issue): the x86 and aarch64 network groups.

**Round 237's `netcheck cards` stall on x32-2** has not been seen here, so its cause is still open. If it comes back in the gate, the net suite's log at that point is the place to look.
