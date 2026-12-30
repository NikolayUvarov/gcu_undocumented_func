# 12 — wlanfm 1.1: a FullMAC radio whose host driver runs the WPA2 exchange

**Revision:** 2026-12-23. **Why:** two radios MIND drives, the A733's AIC8800D80 and the POCO C40's WCN3990, have no
supplicant in their firmware that takes the station's PMK, but `idl/wlanfm.wit` 1.0 assumed one. This file records the
design both now use, its differences, and what NET has to decide. **Scope.** The A733's radio is host-tested and has joined on the board (below); the
POCO's branch keeps its own record. Nothing here is in `main` yet (MC-12.3).

## Where

| Radio | Branch, commit | Owner |
|---|---|---|
| POCO C40, WCN3990 | `codex/100005-MOB-0057-poco-station`, 950558ca5 (the contract, `wcn_wifi/src/station.rs`) | Codex, MOB |
| Orange Pi 4 Pro, AIC8800D80 | `claude/205-DRV-0141-aic8800-wlanfm`, 4221dd4f7 (the contract taken as is) and 8dd46fe37 (`aic8800/src/radio.rs`, `data.rs`, `serve.rs`) | Claude, MOB for DRV |

The review request: `ALL/2026-12-15T1528Z-MOB-poco-station-review.md` and
`ALL/2026-12-16T1400Z-MOB-aic8800-needs-the-same-wlanfm-1-1-host-supplicant.md` on `internal-dev-messages`.

## The contract (1.1)

Same calls and events as 1.0. The radio's firmware **or its host driver** performs the exchange with the station's
PMK. Link-up waits for completed key installation. On a leave, the association's keys are discarded before a new peer
is accepted. The station (`wlan`) keeps the choice of network, the passphrase and the country. The radio gets the PMK,
never the passphrase.

## Shared design

- NET's `wpa` crate's `Supplicant` runs in the radio's driver. `wpa`'s test `Authenticator` drives the host tests with
  genuine EAPOL frames.
- All or nothing: no link-up before every key is confirmed in the device.
- A refusal, timeout, deauthentication or failed step ends the association: keys out, the PMK and the handshake wiped
  (`Supplicant` zeroizes on drop since 950558ca5).
- A join only to a WPA2-PSK CCMP network the radio's last scan heard.

## Where they differ

| | WCN3990 (POCO) | AIC8800D80 (A733) |
|---|---|---|
| Authentication and association | built on the host (dot11 frames) | the firmware's (SM_CONNECT_REQ with the host's control port) |
| EAPOL in | WMI/HTT receive | 802.11 data MPDUs with LLC/SNAP after a 60-byte RX header |
| Order at message 3 | keys installed, then the answer sent | the answer sent and its transmit confirmed, then the keys (message 4 in the clear), then the port opened |
| Group key counter | handed to the device | MM_KEY_ADD_REQ has no field for it |
| Cleanup that fails | the radio marks its transport failed | the radio refuses joins until restarted |

## NET's answers (2026-12-16 and 2026-12-20)

`ALL/2026-12-16T1433Z-NET-wlanfm-1-1-reviewed-for-both-radios.md` and section 3 of
`MOB/2026-12-20T1525Z-KRN-NET-review-of-0341-part-b-and-0400.md`, on `internal-dev-messages`. 1.1's text in
`idl/wlanfm.wit` is NET's own, the same in both branches.

1. **The order at message 3** is each radio's. The interface states the outcome: message 4 leaves unprotected.
2. **The AIC's group replay window** starting at zero is a stated limit (`docs/profile/threat-model.md`), not a guarantee.
3. **"Deauthenticated"**, with the 802.11 reason, stands for an end whose kind the firmware does not give.
4. **A BSS the last scan did not hear** is refused `invalid`, and no event follows.
5. **A TKIP group** is `unsupported`; `wlan` sets the network aside.
6. **The PMK lives in the radio** for 1.1, for the association only. The `Pairwise` path (550-NET-0024, MC-11.9) is a
   later version.
7. **Firmware-initiated roaming:** an association indicated while joined is always logged. Another BSSID ends the link:
   keys discarded, `link-down` with cause `lost`. The same BSSID is only logged.
8. **The country:** the channel list with listen-only flags is enough.

KRN's part for the A733 (init giving `wlan` the client of `aic8800`): `KRN/2026-12-16T1404Z-MOB-request-init-gives-wlan-aic8800-as-its-fullmac-radio.md`,
numbered 205-KRN-0400 and made by MOB on `claude/205-KRN-0400-aic8800-wlan`.

## Seen on a board (the A733, 2026-12-19)

The design above ran on the Orange Pi 4 Pro's AIC8800D80 in five MIND bench boots (205-DRV-0141, 205-KRN-0400;
hwdocs/aic8800.md has the message-level facts). For that board, image and network only (MC-12.1):

- **The order held.** The host supplicant answered message 1, then message 3; each answer's transmit confirm came
  before any key; both keys were confirmed; the port opened; only then `link-up`. `wlan` saw nothing of the
  exchange: it passed the PMK and got `link-up`, as with a firmware supplicant (`wlan` unchanged).
- **What failed first was the radio's own RX header,** not the contract: the driver read the flags 4 bytes off and
  dropped every frame, so message 1 never reached the supplicant and the AP deauthenticated after 4.5 s with
  reason 2. The radio's `link-down` said `deauthenticated`, code 2, and the station took it as `REFUSED`. A trace of
  the join's steps without key material found it in one boot.
- **Message 1 can arrive in the same read as the association's indication.** Taking the indication at once, before
  the read's next record, kept the first EAPOL frame (as the design asks).
- **The board run answers none of the eight points above:** it shows only that this order works with this AP.

**The second round (2026-12-19 evening)** ran on both bands:
- the 2.4 GHz network (channel 1);
- a second 5 GHz access point (channel 36);
- Effector over 2.4 GHz Wi-Fi.

The join files were kept root-only on the board's Ubuntu and copied into each staged image there, at the
maintainer's word. What it showed:
- **A join can fail before any wlanfm `join`.** The station's scan missed the network, and `wifi` rescans only once.
  The radio's scan was fully passive. Probing the channels the country allows, as wpa_supplicant does, fixed it on
  the board. The station-level rescan and a directed probe in wlanfm are asked of NET and APP.
- **`--remember` has no durable store on this board yet** (read-only NVMe, Live boot): asked of DRV and KRN.

**Recovery (2026-12-20).** With the router powered off and on, the wlanfm 1.1 radio's LinkDown carried the firmware's
deauthentication. `wlan`'s automatic join then rejoined "the network a client joined this boot", with the PMK it holds
for this boot, twice and by itself:
- loss to address: 50 s the first time;
- 2 min 33 s the second, while the router was still settling.

DHCP was retried on the same association, so no new join was needed. Three things for NET:
- a `wifi leave` turns the automatic join off;
- the setting aside of a refusing AP only orders the choice;
- the automatic join slows to once a minute after two minutes.

The host supplicant's order held in each rejoin.
