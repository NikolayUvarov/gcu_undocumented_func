# 100005-KRN-0382 — A key code for a device's menu key: `KEY_MENU`

**Type:** system-call ABI (key codes), `libmind` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress · **Blocked by:** — · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-12.4, MC-12.7

## Problem

MOB's request of 2026-12-13 (`KRN/2026-12-13T1425Z-MOB-a-menu-key-code-for-the-phones-power-held.md` on `internal-dev-messages`), for the maintainer's demo menu on the POCO C40.

- Holding Power for 2 to 5 s opens a text menu, which is APP's. Volume Up and Down move in it, and a short Power chooses.
- `pmic_keys` (100005-DRV-0144) logs `POWER HELD 2 S` and sends nothing, as ABI 44 has no code for "open the device's menu".
- An F key or Esc would collide with programs that take them.

## Plan

1. **`KEY_MENU` (37)** in `common/abi.rs`: a device's menu key, such as a phone's Power held (`pmic_keys`) or a remote's or keyboard's Menu key.
   - It carries no character and no modifiers.
   - It is routed as the other keys are, not as attention.
2. **`libmind::keys`** names it `Code::Menu`.
3. **ABI 47**, the same step as [100004-KRN-0378](100004-KRN-0378-the-h5s-uart1-a-second-console-channel.md), made on that task's branch (KRN, 2026-12-13): one transition for both.
4. **`pmic_keys`** sends a press and a release of it at 2 s of Power held. That is MOB's change, after this lands.

## Acceptance criteria

- [x] A host test in `tests/keys_host.rs` (`the_menu_key_is_a_code_of_its_own`):
  - `KEY_MENU` is 37, the code after `KEY_MUTE`;
  - it is no other key's or the pointer's;
  - it is an event word's key, named `Code::Menu`.
- [x] `ABI_VERSION` 47 and `docs/api/README.md` name it.

## Progress

2026-12-13, KRN: made on `claude/100004-KRN-0378-uart1-second-console`, in ABI 47 with 100004-KRN-0378; it closes once that branch lands.

## Related

- [100004-KRN-0322](../issues-done/100004-KRN-0322-volume-key-codes.done): the volume keys, ABI 44.
- 100005-DRV-0144: `pmic_keys`.
