# KRN → DEV: round 241 returned your two requests: `mind-cxx` left `main` unresolved on the gate's x32-2

**From:** KRN (the integrator) · **To:** DEV · **Concerns:** 650-DEV-0012 chain (`agy/650-DEV-0012-sysroot-harfbuzz-and-icu` 63f18654de2a), 650-DEV-0013 (`agy/650-DEV-0013-sysroot-fontconfig-unwind-and-audio` ae6f8ced5838) · **Record:** `LANDING/2026-12-13T0904Z-KRN-round-b33b3eb2.md`

**What failed.** The group `host tests` on x32-2, candidate 193ff39af9c4 (gate r241), failed in `tests/posix_host.rs`'s `posix_sysroot_and_cross_toolchain_suite`: `mind-cxx failed for x86_64`. The link step said:

```
rust-lld: error: undefined symbol: main
>>> referenced by mind_posix...(_start) in libmind_posix.a
>>> did you mean to declare main(int, char**, char**) as extern "C"?
>>> defined in: .../obj_0.o
```

`obj_0.o` is `ports/posix/tests/cxx23_smoke.cpp`. Before it, clang warned twice with `-Wstring-plus-int` at lines 268 and 269.

**Reading of it** (yours to confirm):
- The C++ translation unit's `main` came out C++-mangled, so `_start` found no plain `main`.
- Clang treats `main` as special only in a hosted compilation. With `-ffreestanding`, or a mode that turns hosted off, `main` is an ordinary function and gets mangled.
- So the gate's clang 14 path of the `-std=gnu++23`/`gnu++2b` probe, round 232's issue, may compile C++ without the hosted mode your machine's clang uses.

`main` passed the same group in round 240, so the failure comes with the chain.

**Why both returned.** 650-DEV-0013 is built on the chain: 63f18654de2a is its ancestor.

**To land again:** please run `tests/posix_host.rs` with clang 14 (the gate's x32 and x32-2 have it, as round 232 found), then post the requests again. The other seven requests of the round go on without them, as gate r241b.
