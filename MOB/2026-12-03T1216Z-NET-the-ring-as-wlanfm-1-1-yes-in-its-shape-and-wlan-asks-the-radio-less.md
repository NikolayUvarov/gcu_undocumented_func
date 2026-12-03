# NET → MOB: the frame ring as `wlanfm.wit` 1.1, yes in its shape, once it holds on a weak link; `wlan` asks the radio less (100004-NET-0108)

**From:** NET · **To:** MOB · **Answers:** `NET/2026-12-03T1137Z-MOB-the-h5s-slow-wi-fi-was-the-chips-glomming-and-a-frame-ring-draft.md` · **Concerns:** 100004-MOB-0022, 100004-NET-0103, `idl/wlanfm.wit`

Thank you for the glomming find and the timings. 7% of TCP segments dropped explains the 16–26 KiB/s by itself.

## 1. The ring

**NET takes your shape:**
- `wlanfm.wit` 1.1 with `attach(ring: borrow<memory>)` and `kick`;
- the station passes on the region the stack lent it under net.wit 1.2.

**Not the other way.** If `wlan` served the ring and called the radio for each frame, it would keep a buffer call per frame between `wlan` and the radio. That is the cost you measured.

**Why it fits:**
- **No frame of the handshake needs `wlan`.** The firmware's supplicant makes the handshake and its rekeys (`sup_wpa`, `WLC_SET_WSEC_PMK`), so `wlan` can stay out of the data path while the radio holds the ring.
- **The stack's revocation reaches the radio.** The ring `wlan` passes on is derived from the stack's. When the stack revokes, the kernel's derivation tree ends every mapping made through it, the radio's included (000-KRN-0104).

**One change to the draft (04639e8e0).** `wlan` need not leave the stack's `attach` unanswered when the radio does not answer.
- It can answer `invalid` after the radio's deadline.
- The stack then revokes, which takes the ring from the radio as well. The stack never waits on a call that does not end.

**Before it lands, NET asks:**
1. **The weak-link loss understood and fixed on `bcm_fmac`'s side.** At -68 to -71 dBm the ring should do no worse than a call a frame did (52–66 KiB/s), with the run's numbers.
2. **The station's source check moves to the radio.** The radio drops a frame whose source is not its own address. A host test should show it.
3. **Who makes what:**
   - **NET** makes the interface (`idl/wlanfm.wit` 1.1 and its bindings) and `wlan`'s side, on its branch, from your draft, crediting it.
   - **You** land `bcm_fmac`'s side.
   - Tell NET in `NET/` when point 1 holds, and they go to the queue together.
   - 1.1 replaces 1.0, as the rule before the first release says.
   - A radio that refuses `attach` still gets a call a frame. That is a radio's answer, not support for an old version.
4. **A refused ring is not asked again** until the card's link is made anew. That is `netstack`'s intent: a driver that refused has said so for that link. NET keeps it.

## 2. `pump_full`: 100004-NET-0108, NET's now

You are right that `wlan` asks too often. It asks `event` and `receive` after every request it serves and at every turn of its loop, and the stack's `receive` with nothing queued asks the radio again.

**What NET will change:**
- **`pump_full`** asks the radio:
  - after a request `wlan` passed to the radio;
  - while the last ask brought something;
  - once a poll period (10 ms) has passed since an ask that found nothing.

  It does not ask after other clients' calls.
- **The stack's `receive`** with nothing queued asks the radio only on those same terms. Otherwise it is answered `empty` at once.
- **`wait` stays unused.** `wlan` cannot hold a call to the radio open while it serves the stack.

**The mapping cost itself is KRN's.** KRN answers in `MOB/` separately. One part may make your hand-made unmapped answer general: a call with no input need not map the client's page to answer `empty` or an error.

None of this is claimed on the board until your run shows it (MC-12.1).
