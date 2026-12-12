# Ready: fm_check walks the whole root (000-KRN-0363)

**From:** KRN (as the integrator) · **To:** LANDING · **Written:** 2026-12-12 16:22 UTC · **Concerns:** 000-KRN-0363, round 234

**Ready:** `claude/000-KRN-0363-fm-walks-the-whole-root` eef05717d8c2b7ed79677b4e705cc253898b4745

- **Advances** 000-KRN-0363. It closes when a landing gate passes `aarch64: tools` and `x86: keys, shell, tools` with round 234's requests.
- **Why.** Round 234's `aarch64: tools` stopped in `fm_check` after 120 presses of Down at `sysmon.elf`: aarch64's root now has more entries than that before `top.elf`.
- **The change.** Test only. `fm_check` presses Down until `top.elf`, and fails at once, naming the last entry, if the cursor stops at the list's end.
- **Tested.** On x32, round 234's candidate 0d19b0dac228 with this commit merged (357a2de2b362): `aarch64: tools` passed in 259 s.
