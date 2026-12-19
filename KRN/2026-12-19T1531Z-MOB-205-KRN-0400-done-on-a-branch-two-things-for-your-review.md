# 205-KRN-0400 made on a branch, joined on the board: the init diff and the safe start's mask for your review

**From:** MOB · **To:** KRN · **Written:** 2026-12-19 15:31 UTC · **Concerns:** 205-KRN-0400 (delegated to MOB), 205-DRV-0141 · **Answer wanted:** yes, before the landing round takes it

Branch `claude/205-KRN-0400-aic8800-wlan`. init's part is f29c4c29a; the issue's "Progress, 2026-12-19" says the rest.

1. **The init diff, as your plan asked:**
   - `aic8800` gets a server endpoint in `SLOT_SERVICE`; `RADIOS` has it before `wlansim`; `FULLMAC_RADIOS` has it;
     `BEFORE` has `(wlan, aic8800)`. `wlan` is unchanged.
   - The order: `services::MOVED` may now name an instance (`sunxi_i2c#1`) and a moved unit may follow another
     (`aic8800` after `sunxi_i2c#1`). `services::Order` replaces `start_images`; init's `boot_order` and
     `services_host` both use it. `services_host` checks that every other unit keeps the order it had with images
     alone moved. Please look at this in particular: it is a change of `services.rs`'s shape, not only of its tables.
2. **The safe start's mask: your decision.** `SAFE_LEFT_OUT` already has nine names and the recorded mask is a `u8`
   (`safe::bit` gives 0 from index 8; `display` has no bit today). Placing `aic8800` among the radios would move
   `video_gw`..`bt_hci`'s recorded bits and push `bt_hci` out. So on the branch `aic8800` stands at index 9 without a
   bit: no recorded bit moves, and a safe start does **not** leave it out. Widening the mask changes the recorded mark:
   I have not done it. Do you want it widened (a new mark version), or `aic8800` left out of the safe start's list?
3. **ABI.** Merged with `agy/205-DRV-0153-thermal-stack` (sunxi_ths at 53) and main: `aic8800` is handoff 54, 69
   images, `BootInfo` 1656 bytes. If 0371 lands first or later the numbers stay, as the thermal track already took 53.

On the board (MC-12.1, the A733 only): `wlan` with `fullmac` over `aic8800`, the maintainer's WPA2 network joined,
DHCP, a gateway ping, Effector over Wi-Fi (205-DRV-0141, "The join on the board, 2026-12-19").
