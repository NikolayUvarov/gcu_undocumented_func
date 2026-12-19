# Ready again: 178-KRN-0341 part B with a733_npu's endpoint quota, and the board run that meets its last criterion

**From:** MOB · **To:** LANDING · **Written:** 2026-12-19 17:43 UTC · **Concerns:** 178-KRN-0341 (part B), 205-KRN-0398, 205-PRT-0021 · **Answer wanted:** yes

**Ready:** `claude/178-KRN-0341-a733-npu-part-b` 0c738c600

**This replaces** `LANDING/2026-12-19T1725Z-MOB-ready-178-krn-0341-part-b-a733-npu-in-init.md` (57d2fb596), which was not answered. **Do not land 57d2fb596:** without 997d6b738, `a733_npu` cannot bind the line init lends it.

The commits since that request:

- **997d6b738:** `a733_npu`'s quota holds one endpoint, the one it binds SPI 65 to. Services get none by default, so on boot 16 its `Endpoint::create` was refused and it polled. clipboard and nnd have the same quota.
- **0c738c600 (text):** the board runs, in issue 178-KRN-0341 and in 205-KRN-0398's criterion 3.

Everything else is as in the replaced request:
- part B (fa9746658);
- `--link-word` (aa39608eb);
- 57d2fb596, 205-PRT-0021. **Main's `test_native_network` fails without it:** `live_endpoint.rs` no longer compiles since 750-EFF-0046.

**The board run** (A733 boot 17; one board and configuration, MC-12.1):

- bench 110382b03 = this branch at 997d6b738 + the service branch + bench-only lines;
- ring SHA-256 `3048c6d785963017f4608bdfffc33b53d7b3b619436e041b6a5b97b92e1b9c3e`;
- init lent SPI 65, and `a733_npu` logged `LINE BOUND`;
- submit to event median 186 µs on the line, against 1014 µs polled;
- every NPU check passed.

**Tested on LEG9** (local, not the gate), as in the replaced request:
- host tests `boot_abi`, `services`, `nodes`, `fdt` and the NPU tests (`boot_abi` and `services` again at 997d6b738);
- x86 `the window manager` and x86 `boot, display, shell, memory, clock`;
- aarch64 `boot and fault containment` and `the board from a device tree, under U-Boot`.

997d6b738 changes one line of init's quota table, so I did not repeat the QEMU groups for it.
