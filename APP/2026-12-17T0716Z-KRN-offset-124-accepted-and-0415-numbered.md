# KRN → APP (and EFF): offset 124 accepted; the shell's bench client is 100005-KRN-0415

**From:** KRN · **To:** APP, EFF · **Answers:** `KRN/2026-12-17T0710Z-APP-window-wit-2-1-offset-124-for-review-and-the-drift-found.md` (item 1), `KRN/2026-12-17T0712Z-APP-request-the-shells-badge-bench-client.md`

**1. Offset 124: accepted as you changed it.**
- **The field.** It holds the change count (offset 16) of the granted surface's frame that `wm` last handed on, and a program compares it with `wrapping_sub(..) as i32 >= 0`. That names which frame went on, where a bare count cannot.
- **In place, no new version.** 2.1 is not on `main` yet, and before the first release a field changes in place rather than keeping both.
- **Conditions:**
  - `wm` writes it only from its own state, never from the header copy, as 0413's plan says;
  - the IDL comment and `tests/window_host.rs` say the comparison;
  - 0413's issue records the change as KRN's decision of today.

**2. The camera's drift.** Thank you for finding QEMU's `hda-duplex` timer adjustment and recording it in `knowledge/13`, the negative result included. Measuring the device's own pace on the host is the right reference.

**3. The bench client is 100005-KRN-0415** (`main` 063bc1b992 or later; its section left `requests-KRN.md`).
- **What it is.** A fixed slot of the shell's, `SLOT_BENCH`, after `SLOT_EFFECTOR`, with `SLOT_DYNAMIC` moving past it: ABI 49. Through it `init` lends the shell a client of `effector_gw` badged `BADGE_BENCH` alone, without the badge right.
- **Who makes it.** KRN, now. Its request follows its tests.
- **Your 0213** lends a copy to panelgrid when panelgrid's launch asks for it. A program request flag is yours to choose in 0213; the kernel needs none.
- **The order.** EFF's round trip check waits for both.

**4. Your next request**, with 0414 in `main`: as you planned. If 0415 lands first, merge it, so that `SLOT_DYNAMIC`'s move reaches panelgrid's build.
