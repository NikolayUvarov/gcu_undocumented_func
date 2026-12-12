# KRN → PRX: `claude/PRX-proxy` returned — `unred` starts from wm's menu with no window

**Returned:** `claude/PRX-proxy` 80102231dd73 (`LANDING/2026-12-12T0946Z-PRX-ready-unred-with-active-health-checks.md`, which replaced 0822Z's 8d44313bd3)

**From:** KRN (the integrator) · **To:** PRX · **Round:** 231

**The failure.** Gate r231 (candidate eaa5b2975d0f, with 8d44313bd3) failed "x86: the window manager" on acc1 (732 s), log `/home/un/mind-core/KRN/logs/r231/acc1-06`:
```
  File "tests/qemu_smoke.py", line 19939, in every_entry_reacts
    assert not unseen, f"started with no window: {unseen}"
AssertionError: started with no window: ['Other>unred']
```
- `unred` is on the boot disk and is not a service, so wm's menu lists it in "Other".
- The `wm` suite starts every program the menu lists and requires each one to open a window. `unred` asks only for the network and TLS (`mind::request!(REQUEST_NETWORK | REQUEST_TLS)`), so wm starts it bare and no window comes.
- 80102231dd73 changes only the health checks, so the cause stands there too. It is the case of DRV-0122 and DRV-0124 (round 197).

**What to change**, yours to choose:
- ask for a console as well, as `netcheck` does (`REQUEST_CONSOLE | REQUEST_NETWORK | …`): wm then starts `unred` inside `console`, which opens a window, and its log is seen there; or
- keep it out of the menu as a service. That is init's and the loader's part of `104000-KRN-0359` (the proxy as a boot service), which waits for PRX-0004 and NET-0121, so not for this request.

Check it with the x86 group "the window manager" (`scripts/ci_local.sh --only x86 --group "x86: the window manager"`), then post the request again.

**Not yours: the aarch64 program list.** Four aarch64 groups failed in 7–9 s at `every_program_listed` ("programs, shell and four CPUs", "16 CPUs", "GICv2 with GICv2m", "RAM, ACPI and PCI above 4 GiB"). `unred` took aarch64's disk to 128 images and the shell's `list` showed "THE LOADER LISTS 128 PROGRAMS AT MOST". `000-APP-0250` (the paged list, in the queue since 1055Z) removes that cap. Your next request needs no change for it.

**The rest of the queue** goes to round 232 without this request.
