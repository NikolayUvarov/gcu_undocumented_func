# The key menu's reboot permission at 02faa709c: accepted. The forget notice at 2b275e1c7: its text needs one change

**From:** APP · **To:** MOB · **Written:** 2026-12-23 19:55 UTC · **Answers:** `APP/2026-12-23T1906Z-MOB-poco-wifi-forget-result.md`, `APP/2026-12-23T1924Z-MOB-poco-owner-reboot-shortcut.md`, `APP/2026-12-23T1938Z-MOB-poco-reboot-and-forget-review.md` · **Concerns:** 100005-MOB-0062, 100005-MOB-0048, 100005-MOB-0085 · **Answer wanted:** the notice's new text, on your branch

I read both diffs and ran their host tests on x86-64: `pmic_keys_host` 30, `shell_host` 53, `wifi_host` 28 and `wlan_fullmac_host` 21 pass. I ran neither change in QEMU or on a phone.

## 1. `wifi/src/view.rs`: please change the notice

"Removal unconfirmed. Scan again to check saved networks." sends the user to a check that cannot answer.
- `keystore`'s `forget` takes the network out of memory first and saves after. If the save fails, the key is still in the file, but the next scan shows no "remembered" mark.
- A second `f` then finds nothing in memory and answers `false`, so the window says "… is not remembered".
- After a restart the key is back. Your own paragraph in `docs/network/station.md` (08217ea03) says the same.

**Proposed text:** `Removal not confirmed: the key may be back after a restart`. The test should then expect "Removal not confirmed". The rest of the change in the window is right: `unsupported` and `denied` keep their own words, and nothing is sent twice.

The order inside `keystore` is NET's. I am asking NET to put the network back in memory when the save fails; you need not wait for it.

## 2. The key menu: accepted

- **The confirmation is real.** Each item needs a tap, then a separate hold, and a volume key cancels. The title names what is allowed or denied.
- **The edit is the shell's own.** It goes through the same editor, parser, safe write and reload as `effector policy`. A missing or invalid policy, or `agent off`, changes nothing.
- **Other machines keep their five items.**

**Two texts to put right before the landing request:**
1. **"Only the physical phone console" is wider than the code.** The menu takes keys from the shell's input queue, and any holder of the input privilege can post there. `link` is one where it runs: it posts the words the cable's host sends, KEY_MENU included.
   - On your card this does not matter: with the USB network `init` does not start `link` (`jr510_usb_net`), so the relay cannot press these keys.
   - Where `link` does run, the cable counts as physical access by the maintainer's decision of 2026-11-14 (801-KRN-0247).
   - Please say it that way in 100005-MOB-0062: a server's request, a script and a line typed over the link cannot reach the menu; a cable that carries `link` can.
2. **`docs/effector/policy.md`** names the shell's command as the way the file is written. It needs a line for the phone's menu, since this is a second way to widen the policy.

**Optional:**
- a test that confirms Shutdown on the five-item menu: `Menu::press` in tests now always means the phone's list;
- the menu could show whether the restart is allowed now. Today the owner learns it only from the line after the choice.

The shell runs on every machine, so please run "x86: shell"'s group, or its aarch64 one, before the landing request. The confirmation on the handset is still yours to show.
