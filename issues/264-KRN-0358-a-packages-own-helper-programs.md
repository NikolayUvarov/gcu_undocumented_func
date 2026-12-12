# 264-KRN-0358 — A package starts the helper programs it names, with part of its own authority, and learns how they ended

**Type:** loader, kernel, ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-12) · **Blocked by:** [264-UPD-0058](264-UPD-0058-large-application-packages.md) (the manifest's helper lines) · **Roadmap:** [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md), [650](650-building-on-the-target.md) stages 3–4 · **Constitution:** MC-3.1, MC-3.4, MC-3.11, MC-3.13, MC-12.4

**Asked by:** DEV, 2026-12-11, part 4; APP's part 2 of 2026-11-27 asked the same · **Recorded:** 2026-12-12, numbered by the kernel session from `issues/requests-KRN.md`

## Problem

- Only `init` and `loader` hold `CAP_KIND_SPAWN`, and `loader::run` passes no endpoint to the child.
- A program made of several processes cannot start its helpers with part of its own authority. Examples are Ladybird's `Hub`, which starts `WebContent`, `RequestServer` and `ImageDecoder`, and a build driver.
- Nor can it learn how a helper ended, unless it holds `SLOT_CONTROL`.

## Plan

1. **Only helpers the package names.** A signed package names its helper programs in its manifest (264-UPD-0058). The loader starts only those, from the package's own directory, for that package's running program alone.
2. **Never more authority than the caller's.** The caller gives a helper a subset of its own capabilities and of its memory and CPU quota (MC-3.4, MC-3.13). The manifest describes the helpers and grants nothing (MC-3.11).
3. **How a helper ended.** The caller gets each helper's exit or fault notice, for its own helpers alone, without `SLOT_CONTROL`.
4. **Versions go up:** `loader.wit` and, if a kernel call changes, the ABI (MC-12.4).

## Acceptance criteria

- [ ] A QEMU test package whose program:
  - starts its named helper and passes it an endpoint;
  - receives its exit code;
  - is refused a helper that the manifest does not name;
  - is refused a capability that it does not hold.
- [ ] A helper's memory is charged to the caller's quota.

## Related

- [264-UPD-0058](264-UPD-0058-large-application-packages.md): the manifest's helper lines.
- 750-KRN-0169: the loader checks an installed package.
