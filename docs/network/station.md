# The Wi-Fi station: what joins by itself

**Version:** 0.11 (2026-12-30): a scan that asks for networks by name (550-NET-0125). 0.10 (2026-12-30): ten minutes of tries 10 s apart after a loss (550-NET-0126). 0.9 (2026-12-20): remembering after a handshake (100005-NET-0128). 0.8 (2026-12-02): over a FullMAC radio (100004-NET-0103); 0.7 (2026-11-28): an access point that failed a try is set aside (550-NET-0097), and a client's join during a scan waits for its end (550-NET-0098); 0.6 (2026-11-26): `00` may be chosen as the country (550-NET-0096); 0.5 (2026-11-21) · **Track:** `NET`, tasks [550-NET-0041](../../issues-done/550-NET-0041-wlan-joins-a-remembered-network-by-itself.done), [550-NET-0058](../../issues-done/550-NET-0058-a-read-only-wifi-client.done) (who may change the station) and [801-NET-0084](../../issues-done/801-NET-0084-the-station-joins-again-the-network-a-client-gave-it.done) (the network a client joined, the access point a key joins) and [550-NET-0090](../../issues/550-NET-0090-the-station-on-5-ghz.md) (5 GHz first, a rejoin on a radar channel) and [100004-NET-0103](../../issues-done/100004-NET-0103-a-fullmac-radio-that-wlan-drives.done) (a FullMAC radio) for main tasks [550](../../issues/550-network-on-real-hardware.md) and [801](../../issues/801-the-bench-stays-manageable.md) · **Roadmap:** track D · **Constitution:** MC-11.9, MC-12.3

`wlan` is the 802.11 station, a boot service that runs when a radio does (`bcm_wifi`, `rtw88_wifi`, `rtw89_wifi`, or `wlansim` in the tests; over a FullMAC radio, `bcm_fmac`, as [below](#over-a-fullmac-radio)). A program joins a network through its `idl/wifi.wit` client (the `wifi` tool). The station also joins a network by itself, as this page describes. It is a boot service, so every release, including one put through the link, brings this behaviour with it. A script at the volume's root does not.

## When it joins by itself

- **At start, and after a network is lost.** A lost network means its beacons are gone, or it sent a deauthentication.
  - The station first joins the lost network again once, 3 s after the loss (`dot11::station`).
  - On a channel where it may only listen (radar rules, NO-IR), that rejoin first waits up to 1 s for the network's beacon there, sending nothing. Without the beacon it gives up having sent nothing, as the access point may have left the channel after radar (550-NET-0090).
  - If that fails, a search begins.
- **A remembered network, or the one a client joined this boot.**
  - A remembered network is one `keystore` keeps a key for (550-NET-0024).
  - With `wifi.wit` 1.5, `--remember` checks the list for room first. The supplied key replaces a previous one only after both keys are installed on the selected BSSID or the FullMAC radio reports its matching link-up. A refused, cancelled or timed-out attempt, or loss of the radio, leaves the earlier key alone. A late refusal to store the key leaves the link up but that key expires with the link. The log distinguishes `REMEMBERED BY KEYSTORE AFTER ITS HANDSHAKE` and `NOT REMEMBERED`.
  - The network a client joined that `keystore` does not keep (`wifi join` without `--remember`) is held by `wlan`: its name, and its PMK, or none for an open network (801-NET-0084). It is held from the moment the station joins it, across a radio's restart and a search, until `wifi leave`, `forget` of that name, or a client's join of another network that joins. The PMK is wiped when it is dropped. The passphrase is not kept, and nothing goes to `keystore`.
  - With nothing remembered and nothing held, the station tries nothing. It says so once a loss: `AUTO-JOIN: NO REMEMBERED NETWORK; A JOIN NEEDS THE USER`.
- **Which one.** The network the station last joined, when it hears it. Otherwise the strongest of those it may join that it hears. Each try scans first.
- **By name, in every second try** (550-NET-0125). A hidden network answers only a probe request that names it, and a passive scan can miss a network.
  - The first try of a search names nothing. If it heard none of the networks it may join, the second asks for up to three of them by name, then every other try does.
  - It asks for the network a client joined this boot first, then for the one last joined, then for the other remembered ones in turn, so that each has its try.
  - **A name in a probe request goes out in clear:** anyone near learns which networks the machine remembers. So the station names none while a plain scan hears one of them, and none on a channel where it may only listen. There a hidden network is not found.
  - A client's `wifi join` of a network the last scan did not hear asks for that one by name (`wifi.wit` 1.6 `scan-for`).
- **How often** (550-NET-0126). A try every 10 s, then one a minute, until a network is joined. The tries stay 10 s apart:
  - for the first 10 minutes of a search after the loss of a network joined this boot, as when a router restarts;
  - for the first two minutes of any other search.
- **The key.**
  - For the network a client joined, the PMK `wlan` holds since that join.
  - Otherwise the key `keystore` keeps, as `wifi join <name>` with no passphrase uses it. Over a SoftMAC radio the station never holds a remembered network's PMK (MC-11.9); over a FullMAC radio it does, for each join ([below](#over-a-fullmac-radio)).
- **Which of its access points** (550-NET-0090). A 5 GHz access point of the network goes first when its signal is −70 dBm or stronger; otherwise the strongest, whatever its band. The same holds for `wifi join`.
- **An access point that failed a try is tried last** (550-NET-0097). The automatic join puts behind the network's others, for 10 minutes, the access point its try was joining when that try:
  - ended with the radio's restart, as `rtw89` restarts when it refuses a channel (channel 40 under `00` on the Ryzen, 2026-11-27);
  - or ended with no answer, or refused.

  A client's join that ended with no answer or refused does the same for the tries after it (550-NET-0101). A client's own join is not steered by it.

  The next try takes another access point of the same network first, in the order above: on the Ryzen, the 2.4 GHz one on channel 8. With no other, or all of them behind, the usual order holds, so a network is never left untried. A join lets every one go. The log says each: `AUTO-JOIN: THE ACCESS POINT A0:36:BC:11:F8:8C ON CHANNEL 40 TRIED LAST FOR 10 MIN (THE RADIO RESTARTED WHILE IT JOINED IT): THE NETWORK'S OTHERS GO FIRST`. A client's `wifi join` is not changed.
- **A client's join during a scan waits for its end** (550-NET-0098), so it chooses from every channel's access points, not from what half a scan heard. An automatic try whose scan it was ends. The log says `A CLIENT'S JOIN OF <name> WAITS FOR THE SCAN UNDER WAY TO END`; a second join meanwhile gets `busy`.
- **The access point** (801-NET-0084). A key, held or kept, joins a WPA2 access point of the name alone, and no key an open one alone. An open access point that takes a WPA2 network's name is never joined in its place, however strong. A client's passphrase, or a network `keystore` keeps, means WPA2.

## The country it runs under

- **Chosen, else announced, else `00`** (550-NET-0035, stage B): the country the user chose and `keystore` keeps; with none chosen, the one the access points heard announce; with none announced, `00`, the rules every country allows. An announcement moves only a country nobody chose.
- **`00` may be chosen** (`wifi country 00`, `wifi.wit` 1.4, 550-NET-0096; the maintainer's word of 2026-11-25: at the testing stage the station is tied to no country). `keystore` keeps it, and no announcement moves the station from it. Under `00` a channel with radar or NO-IR rules is listen-only: the station sends there only to an access point whose beacon it heard on that channel (550-NET-0090).
- **Not done:** the owner's rule beside the catalogue (550-DRV-0088), the hardening stage's.

## While the link is down

When the station's link goes down with a lease, `netstack` holds the card's address and its TCP connections for 30 s (801-NET-0089), as it does for any card. A radio driver's restart takes 2 to 5 s on the Ryzen (213-DRV-0032). If the station joins again within that time and DHCP gives the same address and gateway, the connections go on. Otherwise they are aborted, as before. `wifi leave` is held the same way: the stack sees only the link.

A lease may also end with the link up: no server renewed it, or one took it back. `netstack` then says so for any card (100005-NET-0132): `[NETSTACK] CARD 2 LEASE OF 10.0.4.15 ENDED AFTER 20 S, ITS LINK UP: NOT RENEWED, OR TAKEN BACK; SINCE IT BEGAN 9 FRAMES TAKEN, 0 REFUSED, 0 UNANSWERED, 0 WITH THE LINK DOWN`. The four counts are what became of the frames handed to the card: the driver took them, answered no, did not answer in time, or did not take them while its link was down. The minute line of each card shows the same four.

## What the log says

Each try ends in one line:

| Line | Meaning |
|---|---|
| `[WLAN] AUTO-JOIN MIND-TEST: JOINED (TRY 3)` | joined on the third try of this search |
| `[WLAN] AUTO-JOIN: NO REMEMBERED NETWORK HEARD, 1 KEPT (TRY 1), AGAIN IN 10 S` | the scan heard none of the networks `keystore` keeps; `… NETWORK OR JOINED THIS BOOT HEARD …` while a network is held |
| `[WLAN] AUTO-JOIN: TRY 2 ASKS FOR 1 OF THE REMEMBERED NETWORKS BY NAME` | this try's scan names one of the networks it may join, in clear |
| `[WLAN] THE RADIO CANNOT ASK FOR A NETWORK BY NAME: SCANNED WITHOUT` | a client's `scan-for` over a FullMAC radio whose driver does not serve it |
| `[WLAN] AUTO-JOIN MIND-TEST: THE NETWORK A CLIENT JOINED THIS BOOT, NOT REMEMBERED (TRY 1)` | this try joins the held network, with the PMK held since the client's join |
| `[WLAN] AUTO-JOIN MIND-TEST: NO ANSWER (TRY 2), AGAIN IN 10 S` | the join failed, with the station's reason (as `wifi status` gives it) |
| `[WLAN] AUTO-JOIN OFF: NO RDRAND, WHICH A REMEMBERED NETWORK'S HANDSHAKE NEEDS` | said once: without a random source the station refuses WPA2 (issue 103), so it tries nothing by itself |
| `[WLAN] AUTO-JOIN: NO REMEMBERED NETWORK; A JOIN NEEDS THE USER` | said once a loss: nothing remembered and nothing held, so the station tries nothing until a client joins a network |

## How to stop it

- **`wifi leave`** (or `d` in `wifi`'s window):
  - leaves the network;
  - stops the station joining by itself until it next joins a network, by any client's `wifi join`, or until `wlan` starts again;
  - drops the network held since a client's join.
  - The log says `[WLAN] LEFT THE NETWORK: NO AUTOMATIC JOIN UNTIL THE NEXT ONE`.
- **`forget`** (`f` in `wifi`'s window): the network is no longer remembered, nor held. The next try does not choose it.
- **A client's `wifi join`** goes first. It stops a scan the station started by itself, and the station's next try waits 10 s, so the join's outcome stands for that long.
- **No word turns it off for good yet.** A setting kept by `keystore`, a file, or a word of `wifi` are possible later; `wifi`'s part would be the tools track's.

## Who may change the station

- **A client badged `BADGE_WIFI_CHANGE`** may join, leave, forget and set the country. `init` gives one to the shell (`SLOT_WIFI`), and to `link` in developer mode. The shell lends a copy for `REQUEST_WIFI`: to `wifi`, and to `wm`, which passes it to `wifi` from Settings.
- **A client badged `BADGE_WIFI` alone only reads:** `scan`, `status`, the countries, the country and where it came from. Its `join`, `leave`, `forget`, `set-country` and `scan-for` answer `denied`, and nothing changes: a name said in the air is no reading.
- **The station mints that reading client itself** (`wifi.wit` 1.3, `reader`), from its own endpoint, once at its start. Any client of the station may ask for one, since narrowing a client needs nobody's leave. `init` grants its endpoint with the badge right for that (550-KRN-0213). Without that right `reader` answers `unsupported`, and the log says `[WLAN] NO READING CLIENT`.
- **Not done yet:** a launcher lending the reading client to a program that asks only to look. The request bit is there (`REQUEST_WIFI_READ`, 550-KRN-0213); the shell's lending for it is 550-APP-0124. Until then a program gets it only by asking through the changing client it was lent, and dropping that one.

## Over a FullMAC radio

The H5's AP6212, a BCM43430 (`bcm_fmac`, MOB's 100004-MOB-0015), is a FullMAC radio: its firmware scans, joins and makes the WPA2 handshake, and it passes Ethernet frames. `init` gives `wlan` the word `fullmac` with that radio's client, and `wlan` drives it over `idl/wlanfm.wit` 1.2 in place of `idl/wlanhw.wit` (100004-NET-0103, `wlan/src/fullmac.rs`). What this page says holds there too, but for these differences:

- **The scan** is the radio's: `wlan` asks for the channels its country leaves, waits for `scan-done` (15 s at most, then it ends with nothing heard and says so), and reads the results 16 at a time. A scan by name needs the radio's own `scan-for` (`wlanfm.wit` 1.2); over one that answers `unsupported`, as `bcm_fmac` and `aic8800` do today, the station scans without names. A network's protection comes from its whole RSN element: WPA2-PSK with CCMP pairwise, as before, and also with a TKIP group, which WPA/WPA2 mixed networks keep. WEP, WPA (version 1) alone, WPA3 and the rest are listed and not joined.
- **The country**: the radio is given the same channels and limits as a SoftMAC one, without the DFS region. Its scan names no access point's country, so with none chosen the station runs under `00` at once, with no first scan that only listens.
- **The join** is the radio's: `wlan` names the access point, its channel and `wpa2-psk`, `wpa2-psk-tkip-group` when the network's RSN names a TKIP group, or `open`, with the PMK. The access point is chosen as before: the order, the set-asides, a key for WPA2 alone.
- **The key.** The firmware needs the PMK. For a remembered network `wlan` asks `keystore` for it just before each join, rejoins included (`keystore.wit` 1.9 `wifi-pmk`, station badge alone, within the 60 a minute of `wifi-keys`), hands it to the radio and wipes its copy. So over a FullMAC radio a remembered network's PMK reaches the station and the chip's firmware: a stated cost, not a guarantee (MC-11.9 holds over `wlanhw` alone; [the board's threat model](../profile/aarch64-orangepi-zero-plus2/threat-model.md)). The firmware draws the SNonce, so a station without RDRAND or RNDR still joins WPA2 there.
- **The link** is the radio's events: `link-up` is joined, and a `link-up` while joined is the firmware's move to another access point of the network. A `link-down` while joined is a loss: joined again 3 s later, then the search. A `link-down` during a join fails it with the cause's reason: refused, deauthenticated or disassociated as `REFUSED`, a failed handshake as `WRONG PASSPHRASE`, the rest as `NO ANSWER`. A join neither up nor down in 20 s is left, `NO ANSWER`.
- **Frames** go to the radio as they come from `netstack`, and back. Only an explicit busy response allows a retry. The station holds up to 16 frames in order for up to 1 s. A full queue returns busy. A direct refusal or a missing provider fails the send. An accepted frame can still fail later. A failure while draining the queue counts as a drop, as do expiry and link loss. A successful queue submission does not establish delivery over the air. `wifi status` gives no rate (0): the radio does not say it.

The log says, besides the lines above:

| Line | Meaning |
|---|---|
| `[WLAN] FULLMAC MINUTE 2 REPLIED TAKEN 7 REFUSED 2 LOST TAKEN 1 REFUSED 0` | For the elapsed monotonic minute, seven acceptances and two refusals reached the stack. One acceptance and no refusal failed at reply time. A late reply cannot undo the send. Taken includes queued frames. Drops while held are counted separately. A request timing out before dispatch has no reply here. Idle minutes are silent. |
| `[WLAN] FULLMAC RADIO 02:11:22:33:44:55, 13 CHANNELS OF ITS OWN, 11 UNDER ITS LIMITS NOW: ITS FIRMWARE SCANS, JOINS AND MAKES THE HANDSHAKE` | the FullMAC radio answered |
| `[WLAN] NO COUNTRY CHOSEN: A FULLMAC RADIO'S SCAN NAMES NO ACCESS POINT'S COUNTRY, SO NONE IS ANNOUNCED` | followed by `COUNTRY 00 (NONE CHOSEN, NONE ANNOUNCED: …)` |
| `[WLAN] LINK UP: A0:36:BC:11:F8:8C ON CHANNEL 6` | joined |
| `[WLAN] LINK UP WHILE JOINED: THE FIRMWARE MOVED FROM … TO … ON CHANNEL 11, THE SAME NETWORK` | the firmware moved to another access point |
| `[WLAN] LINK DOWN: DEAUTHENTICATED, CODE 3: LOST, JOINED AGAIN IN 3 S` | a loss, its cause and code |
| `[WLAN] LINK DOWN: HANDSHAKE FAILED, CODE 15: WRONG PASSPHRASE` | a join that failed |
| `[WLAN] LINK DOWN: LEFT, CODE 0: NOTHING UNDER WAY` | the echo of the station's own leave |
| `[WLAN] KEYSTORE GAVE NO PMK FOR HOME: NOT JOINED` | `keystore` refused `wifi-pmk` (not kept, or its budget used) |
| `[KEYSTORE] THE WI-FI PMK OF HOME FOR PID 42, A FULLMAC RADIO'S JOIN (1 OF 60 THIS MINUTE)` | `keystore` gave it |

Checked on the host alone (`tests/wlan_fullmac_host.rs`, against a fake radio); QEMU has no FullMAC radio (MC-12.1), and the board's run is MOB's.

## How it is checked

- `dot11`'s host tests check which access point a key joins: with an open one of the same name stronger than the WPA2 one, a key joins the WPA2 one and no key the open one (801-NET-0084).
- `tests/wlan_auto_host.rs` checks:
  - the schedule;
  - how leave and join turn it off and on;
  - the choice: the previous network, the strongest, an unknown signal, a hidden network.
- The `net` suite runs over `wlansim`, on x86 and aarch64:
  - a wrong replacement with `--remember` is refused. After `keystore` and `wlan` restart, the earlier key joins `MIND-TEST` with no command (100005-NET-0128).
  - the access point goes away for 25 s, and the station's failed tries are logged before it joins again by itself;
  - after `wifi leave`, nothing is joined by itself;
  - MIND-TEST joined without `--remember`, its radio restarted: the station joins it again by itself with the PMK it held, and `keystore` is not asked for its keys; after `wifi leave`, a fresh `wlan` says once that a join needs the user (801-NET-0084);
  - on x86, a fresh radio already on the station's channel (`wlansim` built with `self-tuned`): its `info` shows no restart, and the station knows it by the PID that answers, says so, gives it the country again and joins again by itself (801-NET-0085). The station is held by a CPU budget (`budget`) from before the kill until the fresh radio is up, so that no call of its finds the driver ended, the other sign;
  - `wificheck wifi`, a program lent the changing client, takes the reading one and drops its own; through it the link and the country are read, and `join`, `leave`, `forget` and `set-country` are each denied, the station joined and under its country as before (550-NET-0058).
- These are QEMU runs against a stand-in radio, and say nothing of a real one by themselves (MC-12.1).
- **On the Ryzen's RTL8852BE** (DRV, `fast-test` 92c2c6e9, 2026-11-19), for that machine and build only:
  - a network joined without `--remember` was joined again by itself after `rtw89_wifi` was killed, and `keystore` was not asked (801-NET-0084);
  - each restart was logged with its reason, `THE RADIO RESTARTED (IT HAS NO CHANNEL SET)`, and joined again by itself: the kill, and a stall of the radio's own at 2064 s (801-NET-0083, 801-NET-0085);
  - the fresh radio's channel 0 told the restart there. The PID alone has told one only in QEMU.
- The MacBook Pro's BCM4331 has no such run.
