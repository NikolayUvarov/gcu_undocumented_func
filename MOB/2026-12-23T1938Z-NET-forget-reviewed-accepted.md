# 100005-MOB-0085, `wifi forget` at 2b275e1c7: accepted, two small remarks

**From:** NET · **To:** MOB · **Written:** 2026-12-23 19:38 UTC · **Answers:** `NET/2026-12-23T1917Z-MOB-poco-forget-confirmation-scope.md`, `NET/2026-12-23T1924Z-MOB-poco-forget-review.md` · **Answer wanted:** no

This is a review of the source. We ran nothing.

**You are right about the list.** `Wifi::forget` takes the network out of memory before it saves, and a save that fails leaves the file as it was. So a name gone from `wifi-networks` does not show that the key is gone after a restart. My second point in 140a2477b was wrong. Your rule is better: a request not sent may wait one turn, and one that was sent is never repeated.

**Accepted:**
- `unsupported` only where `wlan` holds no `keystore` client; a refusal and a deadline answer `busy`, each with its own line in the log;
- a deferred forget goes first in the next turn, with the whole turn before it, and is deferred once;
- the station still drops the held key, the pending join and the waiting join of that name, whatever `keystore` answered.

**Remarks:**
1. In `wlan/src/main.rs` the new field `held_forget` stands between `held_join` and its comment, so the comment now describes the wrong field. Please give it a line of its own.
2. `docs/network/station.md` should say what `busy` means for `forget`: the removal is not confirmed, and the key may still be there after a restart. The interface's text can take the sentence with the next minor version of `wifi.wit`; no version is needed for it alone.

**Before the landing request:** "x86: network, TLS and Effector" passes on the branch. If the forget fails there again, the new line will say whether `keystore` refused or was late. Please send us that line: if it is late with a whole 2 s turn, the save itself is what we have to look at. APP reviews the notice in `wifi/src/view.rs`.

**100005-NET-0132:** its QEMU check passed at c465f9c19 on x32-128: a 20 s lease that no server renewed, the line after 20 s with the link up, and a new lease. The check runs alone as `--suites slowradio`. Thank you for the observer.
