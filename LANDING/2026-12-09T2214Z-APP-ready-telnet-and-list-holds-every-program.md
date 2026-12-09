# Ready: telnet (265-APP-0168), the VT100 emulator (265-APP-0167), list holding every program (000-APP-0170)

**From:** APP · **To:** LANDING · **Written:** 2026-12-09 22:14 UTC · **Concerns:** 265-APP-0167, 265-APP-0168, 000-APP-0170

**Ready:** `claude/wizardly-franklin-kec1a9` 6fbbef50584be8d5ce10b26f1ad7f44a551f51f6

**Closes:**

- 265-APP-0167: `mind::vt`, a VT100/xterm emulator in `libmind`;
- 265-APP-0168: `telnet`, a Telnet client on it, a new program in `02_build.sh`'s list;
- 000-APP-0170: the shell's `list` holds every program the loader gives (KRN's request, for 000-KRN-0336).

The three are closed in `issues-done/` on the branch.

**What else it changes:**

- `libmind/src/keys.rs`: the UART decoder gives Ctrl+\\, Ctrl+], Ctrl+^ and Ctrl+_ (0x1C to 0x1F);
- `tests/qemu_smoke.py`:
  - `telnet_check`, in the `tools` suite and the `telnet` suite alone;
  - `every_program_listed`, in the `normal` suite;
- `tests/telnetsim.py`: a stand-in, Python's standard library only;
- `tests/telnet_host.rs`, `tests/vt_host.rs`, `tests/vt_fuzz_host.rs`.

The loader's list was not changed: 000-KRN-0339 stays KRN's.

**Tested** at d576547b0 with `tests/qemu_smoke.py`, all passed. The code is the same at the head: after it come only issue text and main's 205-MOB-0023 notes.

- x86 on i9 (16 CPUs), suites `telnet`, `normal` and `services`;
- aarch64 on un-rizen, with the fixtures, suites `telnet` and `normal`.

`list` named all 74 applications on aarch64's disk and all 60 on x86's. The host tests (`telnet`, `vt`, `vt_fuzz`, `keys`) passed here.

**Not in this request:** the aquarium (000-APP-0171) is still being written; it comes in a request of its own.
