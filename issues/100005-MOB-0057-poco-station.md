# 100005-MOB-0057 — POCO C40 host-managed station behind wlanfm

**Type:** driver · **Owner:** MOB, delegated NET station boundary only · **Priority:** P1 · **Status:** in progress (2026-12-29, B149 installed with USB unplugged, AP rejoin open) · **Blocked by:** physical AP disappearance and rejoin · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-11.9, MC-12.1, MC-12.3, MC-12.4

## Problem

The WCN3990 survey hears access points. The old interface assigned the handshake to firmware. The radio needs a host supplicant and explicit peer and key completion before a station can use its data path.

## Plan

Keep the selection, country and passphrase at wlan. Use the NET dot11 and wpa implementations inside the radio for an explicitly selected WPA2-PSK CCMP peer. Test the association and key completion path against the local test access point before enabling device transport.

## Acceptance criteria

- Require a matching scanned BSS on an allowed channel. No association for unsupported security.
- Complete open-system authentication, association and the WPA2 exchange for that peer. No link before the pairwise and group installations and successful reply.
- Handle denial, timeout, rekey, leave, failed cleanup and fresh rejoin. Retire keys when the session ends.
- Connect the checked path to real WMI and HTT with station-only grants. Confirm data, DHCP and a pinned Effector session on POCO. Keep passive Live builds passive until then.

## Progress

At 950558ca5 both driver targets built. The host simulated AP authenticated, associated, checked the response, rekeyed and disconnected. Failed device acknowledgements and invalid message integrity never produced a link. Four station tests, 49 WPA and dot11 cases and 113 related radio and IDL tests passed. These are host results only. The POCO service reports a count of candidates and does not transmit.

The separate b7f09f18d bench ran from RAM on 2026-12-15. Three surveys found 13, 11 and 9 BSS including 11, 9 and 8 compatible candidates. The volume-matched log showed the agent starting and reporting NoNetwork. Stock fastboot returned on the timer and after log collection. [Firmware peer diagnostics](../issues-done/100005-MOB-0058-poco-peer.done) confirmed two local mappings and both removals on b76ce60d4. Active management frames, data DMA and peer key completion are outstanding.

### WMI management exchange (2026-12-15)

The shared station now builds WMI management sends from the selected peer and waits for both a matching firmware descriptor and the corresponding AP response. The final 2 KiB of the CE grant is reserved for the full management frame. Neither a CE completion nor an HTC credit returns this space. An outstanding descriptor at disconnect invalidates the session until reset. IDs are never reused during the same firmware session. Wire reference: the [ath10k management layouts](https://github.com/torvalds/linux/blob/v6.12/drivers/net/wireless/ath/ath10k/wmi-tlv.h#L2675-L2682) and [send command](https://github.com/torvalds/linux/blob/v6.12/drivers/net/wireless/ath/ath10k/wmi-tlv.c#L3083-L3159) already covered in THIRD_PARTY.

The passive service reports the WMI and HTT management flags and peer confirmation at W7. Check this line on the POCO before choosing the transport. WMI submission requires service 76. No fallback to unconfirmed sends. The device still needs the authorised station endpoint, active tuning and CE submission, peer association confirmation, key installation with acknowledgements and real HTT data. No device association, DHCP or wireless Effector claim.

On LEG9, 9521c2457 built both release targets. Its own branch ran 187 host cases after the fast-test merge 8d375153c. Nine station cases cover both response orders, short and long frames, single and bundled completions, stale IDs, bad status, refusal, timeouts, key failures and rejoin. The remaining 178 cover dot11 and WPA (49), WCN and QCOM (92), FullMAC (13), JR510 nodes (10) and IDL (14). These are host results. No radio was used.

### W7 on the POCO and W8 peer and key confirmation (2026-12-15)

On the separate Live volume mob57-w7-live01 (abe575cf1 including the management change from 9521c2457), the POCO logged WMI READY with DMS MATCH at 7.978 s. Management TX over WMI and peer confirmation were advertised. Management TX over HTT was unavailable. Passive survey completed at 9.284 s with nine BSS, eight compatible WPA2 CCMP candidates. This is a passive observation. It did not exercise any send.

The W8 station now negotiates supported rates, submits PEER_ASSOC and requires the matching vdev and AP on PEER_ASSOC_CONF before VDEV_UP. Pairwise and group CCMP installation each require a matching success event. It holds the signed final EAPOL reply until both have succeeded, also waiting for completion on a group rekey. A lost confirmation forces reset. Peer, key and data completion still need handset evidence. Station grants, active channel and peer setup, CE and HTT handling and the wlan connection remain required before a network test.

The combined WMI peer and key changes at 2bb5e4c4c built for both targets on LEG9. All 188 affected host cases passed after fast-test 8dcb26816. The rekey test now checks that the reply stays queued until the firmware confirms the new group key.

The driver side of W8 expects in-order HTT 3.109 indications and reuses only completed, validated and cleared RX slots. It checks the mapped peer, original 802.11 header, Ethernet decapsulation, CCMP result and packet number before admitting ordinary data. Initial EAPOL goes only to the supplicant. The passive diagnostics share the descriptor checks but never repost or deliver a packet. At 659b356d4 both release targets built and 194 host cases passed after fast-test 01c289f06.

### CE transport for the opt-in station (2026-12-15)

The driver can hand one completed passive session to a station. It checks CE indices, starts the allowed channel, waits for the vdev reply and tracks the HTT peer IDs. WMI messages use CE3 with credit return on CE2. CE1 carries maps, removals, security reports, TX completions and pending RX. The CE4 transmitter from 248988b56 uses its own 54–62 KiB region. The post-survey transition configures that bank after the existing RX ring. This order, the firmware event layouts, key retirement by peer deletion and vdev stop, and real data still need verification on the POCO. An unsuccessful transition needs a new firmware session. No active command is issued by the passive service. Station client integration and device testing remain open.

### Country, power and repeat scan on the station branch (2026-12-15)

The CE transport at 62f007c4e built for both targets and passed 197 host cases after fast-test febecc5ff. Those checks include synthetic MMIO, credit and descriptor rollover, two peer IDs, CE1 delivery while waiting for TX status, and poisoning on failure. The passive binary has no station client yet.

The station permits passive scans on a subset of the four surveyed channels. A successful repeat publishes one scan-done event. The world profile (00) cannot transmit. The UZ trial requires firmware regulatory service 117 and a successful UZ channel-list reply, a compatible 20 MHz rule and a positive transmit limit from the station. A first trial is capped at 5 dBm or less. The operating-channel TPC report must match the expected single-chain profile before enabling hardware acknowledgements. The [WMI wire fields](https://android.googlesource.com/kernel/msm.git/+/7297e6bb4ffac9a2b91e42dc98511878e3eeeeb3/drivers/staging/fw-api/fw/wmi_unified.h) and [ath10k power units](https://github.com/torvalds/linux/blob/v6.12/drivers/net/wireless/ath/ath10k/mac.c) informed these checks. No regulatory response, applied EIRP or on-air traffic has been measured on the POCO. Check the service flag, country reply and power report on the handset before considering activation.

On LEG9, 18fa3f88e passed 199 affected host cases after fast-test c42cef1af. The stricter 691e19799 passed 200 after 8cc7cea98, including refusal after a missing country reply and both aligned and unpadded frames. Both release targets built. These results concern the transport. The separate service integration and Live profiles need their own checks.

For an opt-in receive-only run after a UZ reply, check_power requests the current frequency and power settings with hardware acknowledgements disabled, then stops the vdev. It creates neither an HTT bank nor a peer. A diagnostic result never substitutes for the fresh power check during a join. Do not conflate the regulatory service bit, acceptance of a country, a target-reported power value, and a measurement of radiated power.

At 966166983, both release targets built on LEG9. The branch passed 201 host cases after fast-test 83e375615. The additional probe case checks success, a missing reply and an excessive reported limit, always with hardware ACK disabled, followed by stop and no peer creation. On this transport-only branch the passive service does not call station_parts and the compiler reports that method and its queue as unused. The [station service](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/4c6757380/wcn_wifi/src/station_service.rs) is separate work under 100005-MOB-0065. These are host results only.

### W8 passive power diagnostic (2026-12-15)

The separate power8 Live build 1d78afc63 reached WMI READY with WMI management, peer confirmation and REGDB advertised. The POCO saw nine BSS and eight WPA2 CCMP candidates. Firmware acknowledged UZ with one 2.4 GHz rule and the probe requested a 5 dBm cap on channel 8. The 100-byte TPC header reported 2447 MHz, mode 1 and zero chains, rates, regulatory power and limit. The driver returned Transport. This trace does not identify the trailing array and is insufficient for transmit permission.

The transport now reports the fixed and total lengths, pdev, flags, rate table tag and length, refusal reason and stop acknowledgement. No rate or packet contents are logged. A missing, malformed or unrecognised table remains an error, as does an empty report. The next passive run must distinguish these cases before attributing the refusal to a particular firmware behaviour.

At f17e2b5b4 both targets built on LEG9 and 203 cases passed on the branch after fast-test f73092b75. These tests cover the 100-byte JR510 header, truncated messages, pdev mismatch, missing and empty tables, wrong tags and stop confirmation.

### Independent power indicators on a passive probe (2026-12-15)

The [TPC request](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/67eace76bc836e8c19e5cc87fc6d88ea1eb54cc5/fw/wmi_unified.h#7054) takes a pdev and a parameter. No peer is named. Whether firmware produces a usable table before association is unverified. The separate VDEV_GET_TX_POWER command has a wire layout but no matching advertised support bit in the [service list](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/67eace76bc836e8c19e5cc87fc6d88ea1eb54cc5/fw/wmi_services.h). Do not infer such support from sys_cap_info or issue the command blindly.

The next passive run reports the extended TPC service bitmap (ext bit 0 is service 192, bit 1 is 251), configured TX streams and the [maximum power from VDEV_START](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/67eace76bc836e8c19e5cc87fc6d88ea1eb54cc5/fw/wmi_unified.h#11730) in dBm. Zero in this field means unspecified. If the JR510 TPC report for the selected channel has zero chains, limit and rates with a missing or empty rate table, the passive probe also requests PDEV statistics only. It checks the [channel power field](https://android.googlesource.com/kernel/msm.git/+/7297e6bb4ffac9a2b91e42dc98511878e3eeeeb3/drivers/staging/qcacld-3.0/core/wma/src/wma_utils.c#2468) in [half-dBm units](https://android.googlesource.com/kernel/msm.git/+/7297e6bb4ffac9a2b91e42dc98511878e3eeeeb3/drivers/staging/qcacld-3.0/core/wma/src/wma_utils.c#2721). The original TPC rejection stands regardless of this reading. No statistics request is sent on association. Both paths keep hardware ACK disabled until the full power check has passed.

On LEG9, e283b9608 built for aarch64-unknown-none-softfloat and x86_64-unknown-none. The branch passed 206 host cases after fast-test 42ef5319f. The new tests cover service offsets, a missing TPC table with nine different statistics outcomes, and the absence of a statistics fallback during association. No handset reading from this revision is claimed.

### W8B on the POCO (2026-12-15)

The passive24-uz-power8 run reached WMI READY with DMS MATCH. It reported WMI management, peer confirmation and REGDB, no HTT management, 10 BSS and eight WPA2 candidates. Firmware confirmed UZ and reported a 5 dBm maximum at VDEV_START but zero configured TX streams. Neither enhanced TPC nor TPC statistics was advertised. Channel 8 gave a 112-byte report with a 100-byte header, pdev 0, mode 1 at 2447 MHz and zero gain, regulatory power, limit, chains, rates and flags. The final four bytes represent tag 0 and length 0. WrongTag caused the extra statistics request to be skipped. The stop was acknowledged.

The driver now distinguishes this exact terminal zero word from the required array tag 17. It retains Transport, requests PDEV statistics during the passive diagnostic only, and still waits for stop. A normal join remains ineligible. The start report includes the chain mask and RX streams to compare with TX. The W8B observation alone cannot establish whether firmware requires different stream configuration or withholds TPC tables on a receive-only channel.

At a199b036e both release targets built on LEG9. The branch ran 208 cases after fast-test 9e20d1e6c. A synthetic CE exchange reconstructed the logged W8B fields, exercised a valid PDEV answer and a timeout, and refused association without asking for statistics. Altered lengths, unexpected tags, other channels and nonzero TPC fields do not take the diagnostic shortcut.

### Explicit JR510 streams (2026-12-15)

The earlier VDEV_CREATE ended after the station address. It omitted the stream count and array. The driver now names one [2.4 GHz TX and RX record](https://android.googlesource.com/kernel/msm.git/+/7297e6bb4ffac9a2b91e42dc98511878e3eeeeb3/drivers/staging/qca-wifi-host-cmn/wmi/src/wmi_unified_tlv.c#84) with one stream in each direction, matching its WMI_INIT masks and the single supported band. The array uses the [variable-length WMI form](https://android.googlesource.com/kernel/msm.git/+/7297e6bb4ffac9a2b91e42dc98511878e3eeeeb3/drivers/staging/fw-api/fw/wmi_tlv_defs.h#2567). The [preferred stream fields in START](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/67eace76bc836e8c19e5cc87fc6d88ea1eb54cc5/fw/wmi_unified.h#10388) apply only in dual-band simultaneous mode and remain unset. No added scan channels or transmit permission. Compare the next passive run with W8B for configured streams, TPC rates, the independent channel statistic and acknowledged stop.

At 1cffbb203 both release targets built on LEG9. The branch passed 208 host cases after fast-test cfb065665. The updated startup test checks the actual CE3 submission of the 64-byte HTC frame, including the 2.4 GHz stream record. All short buffers and invalid station addresses were rejected. No hardware result for this change is claimed.

## Related

[NET request](requests-NET.md), [receive diagnostics](../issues-done/100005-MOB-0052-poco-htt-receive.done), [radio](../idl/wlanfm.wit).

## Isolated OFDM6 observation, 2026-12-17

For the passive channel-8 power bench only, compile wcn_wifi with
`MIND_POCO_RATE_PROBE=ofdm6`. After a single-chain START on PDEV 0, a
matching empty TPC report and matching PDEV statistic, query the maximum
and minimum for one 20 MHz OFDM rate. Record two raw words, a malformed
reply or a bounded timeout and wait for an independent STOP response.
This adds no permission to associate or send data. The normal join and
the ordinary power diagnostic send no extra request. Device support for
this PDEV command and the units on this firmware are unverified.

Wire references are Qualcomm's [PDEV GET TPC request and event](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/67eace76bc836e8c19e5cc87fc6d88ea1eb54cc5/fw/wmi_unified.h#24455)
and [TLV definitions](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/67eace76bc836e8c19e5cc87fc6d88ea1eb54cc5/fw/wmi_tlv_defs.h#3862).
Compare the log with the original ZeroTail and the matching statistics,
then verify recovery on the ordinary enrolled slot.

### Handset observation and follow-up, 2026-12-17

On the paired POCO, 1d30202fc started in RAM. The retained log matched
the staged volume and differed from its predecessor. The passive scan
returned six BSS, five WPA2 CCMP candidates. START and TPC reported zero
on 2447 MHz, one chain, maximum 5 dBm, a 112-byte ZeroTail and a
HalfDbm(10) statistic. OFDM6 reported WrongPdev. This build did not
record which nonzero ID came back. STOP succeeded. The ordinary B30
slot subsequently connected to Effector over USB.

The [Qualcomm identifier definitions](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/67eace76bc836e8c19e5cc87fc6d88ea1eb54cc5/fw/wmi_unified.h#2532)
distinguish SoC 0 and first peripheral 1. The passive check now records
an unexpected numeric identifier. Only a structurally complete OFDM6
reply identifying the first peripheral after the exact measured refusal
triggers one targeted table query. Its report is separate, requires an
explicit matching ID to count as complete and cannot authorize a join.
A late diagnostic reply cannot acknowledge STOP. No station path changed.

### Host test scheduling, 2026-12-17

The association refusal test intermittently timed out in set_country
while another simulated radio consumed its own timeout. Both used the
same process-wide tick counter. The host fixture now isolates the
clock per test thread. A regression advances a second device 4096 ticks
and checks that the first device advances one tick. Device deadlines
and the real driver clock are unchanged.

### First peripheral and empty table on the handset, 2026-12-17

The second volume-matched passive run (46ac1f9f6 with Live validation
at 01524aee9) saw six BSS and five WPA2 CCMP candidates. On UZ 2447 MHz
the START maximum was 5 dBm, mask 1 and the separate statistic 10 half-dBm.
GET_TPC addressed to the SoC reported PDEV 1. The follow-up table
addressed to PDEV 1 echoed that ID but still returned ZeroTail, zero
rates and zero bytes, like the original SoC query. STOP succeeded.
Changing the table destination alone does not supply the missing data.

Address the single OFDM6 query directly to PDEV 1 in the passive bench,
require the same ID in the response and report both raw words. Keep the
follow-up table strictly diagnostic. A missing or empty initial table
still denies the station. The raw words have no assumed unit and grant
no permission to transmit. No new commands in a normal join.

### Direct rate result and passive list control, 2026-12-17

The volume-matched 8f73379bd run returned PDEV 1 with both raw words
zero. The targeted table again reported zero rates. START, channel
statistics, six BSS, five WPA2 candidates and STOP matched the prior run.
B30 reconnected to the pinned service over USB after restoration.

The startup survey sends four passive channels with zero power. The
country response arrives later. For the next passive OFDM6 experiment
refresh the list after country confirmation, with just channel 8 and
the same bounded power fields as the receive-only START. Compare with
8f73379bd. A submitted list is not a firmware acknowledgement. No change
to a normal survey, join decision, passive flag or hardware ACK setting.

### Channel power control experiment, 2026-12-17

Use a separate power8 Live build with MIND_POCO_RATE_PROBE=ofdm6-low
to lower the host request to 2 dBm. Compare with ofdm6 on the same
channel and handset at the host ceiling of 5 dBm. Preserve the UZ
intersection and passive START in both runs. Look for 2 vs 5 in START
and 4 vs 10 half-dBm in the channel statistic. Neither field measures
radiated power. A stale response from either source must suppress
the rate query. Empty tables must still stop the radio and block join.

### Per-chain report on the passive W8 bench, 2026-12-17

B34 returned 2 dBm at START and 4 half-dBm in the PDEV channel
statistic. Both TPC tables remained empty and the OFDM6 words zero.
The 5 dBm observation above used Live. These are separate configurations.

Try one VDEV0 read on channel 8 after the UZ limit, passive list and
receive-only START. The explicit sd-power8 profiles vdev2 and vdev5
submit raw 4 or 10 to TX_PWRLIMIT only on a matching START. The setter
has no acknowledgement or explicit unit in the public header. Record
the raw input separately from the per-chain GET report in half-dBm.
Use GET only for the exact zero-tail case with a matching channel statistic.
Do not start a peer or enable hardware ACK, even on matching values.
Finish with STOP. Test stale START and statistics, wrong interface, malformed
replies, late events and missing STOP. The comparison does not authorize
transmission. Independent receiver measurements requested by NET remain open.

Wire reference for the command, parameter and event definitions is the
[Qualcomm FW API](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/67eace76bc836e8c19e5cc87fc6d88ea1eb54cc5/fw/wmi_unified.h)
and its [TLV table](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/67eace76bc836e8c19e5cc87fc6d88ea1eb54cc5/fw/wmi_tlv_defs.h).

### VDEV result and scope of firmware reports, 2026-12-17 UTC

Release 36 (028d1f1bd, handoff 56, slot B) ran on the POCO via the
USB relay. Chip 0x120, board 0xff, FW 0x342f0064. The passive survey
found 11 BSS and 9 WPA2 candidates. With UZ on 2447 MHz START reported
2 dBm, the channel statistic 4 half-dBm and zero TPC rates. VDEV0
SET_PARAM submitted raw 4. GET returned no event within 500 ms.
STOP was acknowledged at 17.454 s. No association or RF transmission
was requested. This result does not establish that the firmware ignores
the limit or that a query on an associated VDEV would time out.

The Qualcomm reference path takes a value named dbm in
[wlan_hdd_power.c](https://android.googlesource.com/kernel/msm/+/e38998faf70429357419a02f5850ceefe9e887b6/drivers/staging/qcacld-3.0/core/hdd/src/wlan_hdd_power.c#2340),
passes it through [SME](https://android.googlesource.com/kernel/msm/+/e38998faf70429357419a02f5850ceefe9e887b6/drivers/staging/qcacld-3.0/core/sme/src/common/sme_api.c#8266)
and [WMA](https://android.googlesource.com/kernel/msm/+/e38998faf70429357419a02f5850ceefe9e887b6/drivers/staging/qcacld-3.0/core/wma/src/wma_power.c#448)
on an UP interface. The GET unit alone cannot establish the SET unit.
Do not carry the raw value into a transmitting path.

Report [base service 50](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/67eace76bc836e8c19e5cc87fc6d88ea1eb54cc5/fw/wmi_services.h#97)
on the next run. COEX_SAR indicates advertised PDEV limit support.
It cannot replace independent receiver measurements, a valid TPC table
or an explicit confirmation. B36 predates that diagnostic.

### Same handset and SD, two passive caps, 2026-12-17 UTC

B38 confirmed at sequence 92. The signed handoff 56 build used fdc4f4423
(fast-test 8ef9426dc). Twenty touch tests, 54 WCN transport tests,
11 GLINK tests and 39 station library tests passed on the release branch.
AAVMF booted the trial and fell back on both an unconfirmed boot and
a modified payload. The paired handset returned the following on UZ
channel 8 with chip 0x120, board 0xff and firmware 0x342f0064.

| SD release | Host dBm | START dBm | PDEV statistic in half-dBm | Other observations |
| --- | ---: | ---: | ---: | --- |
| B34 | 2 | 2 | 4 | OFDM6 words 0 and 0, two empty tables |
| B36 | 2 | 2 | 4 | VDEV0 query timed out, no rate query |
| B38 | 5 | 5 | 10 | OFDM6 words 0 and 0, two empty tables |

B38 heard nine BSS including seven WPA2 candidates. The service map
did not advertise COEX_SAR. This does not establish whether a PDEV
limit acts on the air. All three STOPs were acknowledged. None of these
builds requested RF transmission or tested association. Do not enter
these statistics as receiver samples. Keep the station gate closed.

### Isolate the PDEV request on a passive channel (2026-12-17 UTC)

B34 and B38 changed the limit in three places at once. The PDEV
parameter, passive channel list and START description all requested
the same value. To distinguish their effects, select
`MIND_POCO_RATE_PROBE=pdev-step` on the separate channel-8 power
diagnostic. Require the confirmed UZ ceiling of 5 dBm, a matching
single-chain START, the known empty TPC shape and the first channel
report of 10 half-dBm. Only then resubmit the PDEV limit at 4 half-dBm,
leaving the list and running channel untouched. After 120 ms read one
more statistic, then require STOP. No VDEV parameter change or second
START. Keep both reports separate. No value from this diagnostic
can authorize a station or establish radiated power.

### PDEV reduction on the running channel, 2026-12-17 UTC

The paired POCO confirmed B40 at sequence 98, via USB only. Built from
820944437 with handoff 56 (fast-test a857c6c26). The release branch
passed 40 library, 54 WCN host, 20 touch and 11 GLINK tests. Both
signed packages passed AAVMF trial, unconfirmed and altered init
fallback, and filesystem checks on disposable volumes.

The firmware 0x342f0064 survey heard 13 BSS, ten with WPA2 CCMP.
On UZ 2447 MHz, single-chain START returned 5 dBm and the PDEV
statistic was 10 half-dBm. The driver lowered just the PDEV request
to 4 half-dBm. The second statistic was 4 half-dBm without another
channel list, START or VDEV change. Both records contained 240 data
bytes. The interface acknowledged STOP at 16.937 s. This isolates
the firmware statistic's response to a lower PDEV request, even
without advertised COEX_SAR. It does not measure radiated power.
The rate table still returned ZeroTail, the VDEV report remains
unverified and no association or transmission was requested.

### VDEV-only control and receiver readiness, 2026-12-17

The owner approved two series of 50 frames on UZ channel 8, 5 and
2 dBm, with the Orange Pi 4 Pro approximately three metres away.
No frames have been requested. The desktop was restored via A41
(sequence 101). The disconnected AIC SDIO adapter can receive in
monitor mode using a temporary type change, tuning the PHY directly
on 2447 MHz, HT20. All 80 ambient radiotap headers in the check
had the expected frequency and a signal field. This establishes
receiver availability only. No frame contents were recorded. The
adapter returned to managed mode, Ethernet remained the default.

On the passive power diagnostic select `MIND_POCO_RATE_PROBE=vdev-step`.
Repeat the B40 starting conditions, keeping PDEV fixed. Request raw
VDEV0 limits 4 and 2, read one statistic after each, then STOP.
These decrease under either candidate unit. Stop after the first
malformed, missing or unexpected report. Look for the difference
between 10/4/2, 10/8/4 and an unchanged 10/10/10 in half-dBm.
Do not infer absolute power, enable hardware ACK or send anything.

### VDEV unit on the paired handset, 2026-12-17 UTC

B42 (7658b6383, fast-test 5b735a942, sequence 104) heard ten BSS,
eight with WPA2 CCMP. Firmware 0x342f0064 reported the following
at 2447 MHz. START returned 5 dBm and mask 1 throughout this tune.

| VDEV0 parameter 0x38 | PDEV request in half-dBm | Channel statistic in half-dBm | Data bytes |
| --- | ---: | ---: | ---: |
| Before SET | 10 | 10 | 240 |
| 4 | 10 | 8 | 240 |
| 2 | 10 | 4 | 240 |

The channel statistic thus followed the VDEV request in whole dBm.
The command's input and the channel report use different units on
this firmware. Fix the passive GET diagnostic to send 2 and 5, instead
of 4 and 10, and check the exact command fields on the host. B36 had
a lower independent PDEV ceiling and never requested transmission.
The empty rate table remains a refusal. No frames were requested
on B42 either. STOP was acknowledged at 17.108 s. A43 restored the
desktop with sequence 107 and the USB default route. Both signed
trials passed the disposable AAVMF boot, rollback and fsck checks.
The B42 branch passed 41 library, 54 WCN, 11 GLINK and 20 touch tests.

## Independent comparison bench (2026-12-17)

NET's c606e0dc4 asks for a separate receiver because the statistic alone cannot establish an on-air change. The owner opted in to just two series at about 3 m, first 5 dBm and then 2 dBm on UZ 2447 MHz. The isolated B44 image consumes the single WCN transport, requires the paired WLFW identity, confirmed trial status, UZ rule, single-chain START, whole-dBm VDEV and management limits and matching half-dBm PDEV statistics before each series. The only requests have fixed test labels and the DMS address. No peer, key, Ethernet path or station endpoint. At most 50 submissions per level, one completion at a time, no retry on timeout or error. STOP must complete before changing cap. Neither a successful descriptor nor a statistic is a receiver sample.

The test endpoint and service are absent on subsequent boots. A fresh owner decision and a new pinned trial are required to repeat. The signed pair is checked separately from the passive, panel and station builds. Regular station policy still refuses the missing per-rate table. The comparison and networking remain open pending hardware results.

### B44 refused before transfer (2026-12-17 UTC)

B44 saw ten BSS and nine WPA2 CCMP candidates. At 16.817 s the disk confirmation was still missing. WCN exited before entering the comparison. Effector accepted the heartbeat at 21.319 s and BOOT1 was confirmed at 23.059 s, sequence 110. The second receiver matched zero test labels. No series began. Repeating a boot cannot spend the opt-in.

Move the wait before modem power-up in B46. Before the initial desktop delay, wait at most 50 s for that same trial to become confirmed. The updater may block during store retention (27.483 s in B42). Its later refusal of the older cable offer is separate from a disk confirmation failure. Permit this exact diagnostic only on the matching confirmed record with no staged update. Wrong metadata and failed reads abort immediately. Read the status again after survey, immediately before the comparison. No change to the two original caps or frame budget. No user credentials or station profile on this integration branch.

### B46, delay only the comparison (2026-12-17 UTC)

B46 confirmed on disk at 7.548 s (BOOT1 sequence 116), but the updater was retaining the release and replied at 35.512 s. All nine RPM votes succeeded. Starting MPSS polling at 41.528 s left GLINK and QRTR closed and WLFW in Init until timeout at 76.529 s. B44 had opened IPCRTR at 9.129 s. This is consistent with a missed early handshake, without identifying which side timed out. No survey or transfer in B46. No matching frames at the receiver. The two-series budget remains unused.

Keep early GLINK polling and the passive survey independent of confirmation. Wait only after acquiring the completed survey transport. Check that the modem still responds and the running trial is still confirmed before any comparison. This does not enable normal station traffic.

### First independent reception and incomplete comparison (2026-12-17 UTC)

Signed B48 (f623fe0f3, manifest prefix 58a25565fe44c375, BOOT1 sequence 122) confirmed at 7.595 s. With GLINK started early the paired POCO C40 reached WMI READY, DMS match and passive survey completion (11 BSS, 9 WPA2 CCMP candidates). The two status checks succeeded after survey at 36.241 s. The 5 dBm run submitted PDEV 10 half-dBm, VDEV0 5 dBm and a 5 dBm management ceiling. START reported 5 dBm, statistics 10 half-dBm in 240 bytes. At 36.373 s one submission, zero accepted completions, transport error and acknowledged STOP ended the run. No second frame or lower series. The AIC8800 on the stationary Orange Pi 4 Pro, roughly 300 cm away, received exactly test ordinal 0 on UZ 2447 MHz at -60 dBm, no duplicate. Receiver restored to managed mode. No addresses, payloads or personal networks retained.

This is one independently received management frame on WLFW 0x342f0064 (chip 0x120, board 0xff). The two-series criterion is **not met**. No median comparison, no calibrated power, no station access. The submitted release and test labels must not be reused automatically. A further run needs the owner's decision.

B48 did not record the event shape, so the precise failure is unknown. The host decoder supported 16 and 20 bytes. The [firmware definition](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/67eace76bc836e8c19e5cc87fc6d88ea1eb54cc5/fw/wmi_unified.h#7370) also defines a 40-byte body. The [TLV table](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/67eace76bc836e8c19e5cc87fc6d88ea1eb54cc5/fw/wmi_tlv_defs.h#4658) includes a trailing management header array. Permit the known extended length, empty optional metadata and at most one empty header array in its proper position. Unknown layouts, incorrect descriptors and nonzero completion statuses still abort the comparison. Record only protocol numbers, the reported descriptor and status or the stage that failed. These changes need a new hardware observation.

### Separate extended-report trial (2026-12-17 UTC)

After the incomplete B48 run the owner authorised further necessary tests
on both devices. Pin the next comparison to B50 with fresh labels and
the same two ceilings on UZ channel 8, 50 requests per ceiling at most.
Use the extended-report decoder and record only completion metadata.
Retain the ordinary USB control and stop on any failed completion.
Old versions, non-trial boots and mismatched slot records remain refused.

### B50 confirmed completions and partial samples (2026-12-17 UTC)

The paired B50 build 5dec7627a on the enrolled C40 confirmed BOOT1
sequence 128. Firmware 0x342f0064, chip 0x120, board 0xff. The passive
survey heard 11 BSS and identified 9 WPA2 CCMP candidates. On UZ channel 8
each series completed 50 submissions, with matching descriptors and zero
status. The last report in each was WMI 0x7006 with 48 bytes, descriptor 49.
Both STOPs completed. This establishes the extended decoder works on B50.
The event format on B48 was not recorded.

At the 5 and 2 dBm ceilings the VDEV readings submitted were 5 and 2,
START reported 5 and 2 dBm and the 240-byte statistics reported 10
and 4 half-dBm respectively. The stationary AIC8800 on the Orange Pi
4 Pro about 300 cm away recorded 44 and 46 distinct frames with medians
of -60 and -62 dBm. No duplicates or invalid readings. Incomplete at
both levels, so the checker rejected this run and no station is enabled.

For B52 use a fresh trial, the same limits and 50 requests each. Vary
the delay between submissions to avoid sampling the same portion of
periodic channel activity. Filter test frames in the receiver kernel and
count socket drops. Keep each run independent and never fill gaps from
another run. No credentials or station endpoint in the diagnostic.

### Receiver loss and sampling rule before B54 (2026-12-17 UTC)

In B52 (8d5018e75) both 50-frame series completed. UZ 2447 MHz,
WLFW 0x342f0064, same board and placement. The kernel filter on the
AIC8800 delivered 89 frames with zero socket drops, 44 and 45 distinct
ordinals, medians -59 and -63 dBm. No invalid reading or duplicate.
The incomplete record was refused. Socket statistics cannot exclude
loss in the radio, the driver or the medium.

For the new owner-approved B54 trial retain the requirement for 50 real
readings at each ceiling. Send at most 72 unique probes at 5 dBm, then
72 at 2 dBm with distinct echoed IDs and no retries. Select the first
50 received ordinals in transmission order per level before inspecting
signal. Refuse missing quota, invalid or duplicate samples, socket loss
or an incomplete series at the sender. Report the extra observations
separately. Never combine runs. Keep the normal station descriptor bound
at 50. This trial cannot make an association.

### Independent receiver result on the paired POCO (2026-12-17 UTC)

On the paired C40, signed B54 (890845c5994e, manifest prefix
07b1898641d97474) confirmed BOOT1 sequence 140. WLFW chip 0x120,
board 0xff, firmware 0x342f0064, UZ channel 8, 2447 MHz, 20 MHz.
The passive survey heard 12 BSS including 10 WPA2 CCMP candidates.
The stationary Orange Pi 4 Pro AIC8800 about 300 cm away accepted only
labelled B54 probe requests. The source matched the paired station.
The receiver returned to managed mode. Ethernet stayed the default.

| Limit (dBm) | PDEV and statistic (half-dBm) | START and VDEV (dBm) | Completed | Received | First 50 median (dBm) | All median (dBm) |
| --- | --- | --- | --- | --- | --- | --- |
| 5 | 10 | 5 | 72 | 64 | -59 | -59 |
| 2 | 4 | 2 | 72 | 61 | -63 | -63 |

Both 240-byte channel statistics matched. All WMI completions matched
in order, ending at descriptors 71 and 143 (event 0x7006, 48 bytes,
status 0). Both STOPs were acknowledged. Of 125 delivered samples,
none were invalid, duplicated or dropped at the socket. The first 50
received ordinals at each setting ended at 57 and 58 respectively,
counting from zero. No pooling across boots. The offline checker
measured a 4 dB drop, inside NET c606e0dc4's 1.5 through 4.5 dB range.

This observation is relative. It does not establish absolute power,
a working association, keys, HTT data, DHCP or a wireless heartbeat.
Keep the raw record and handset identity outside Git. Limit use of the
record to the measured firmware, unit, channel, country and ceiling.

### B54 station policy for the paired bench only

The private station build must set MIND_POCO_WCN_STATION=1,
MIND_POCO_USB_NET=1 and MIND_POCO_B54_UNIT to the locally verified
B54 source binding. Never publish the binding. The record above has
SHA-256 07ca3917698ce6015917ebc08c910366b85cddbe7cd1988bb690c0cced7dfed2.
Only use the bench build after verifying this record with poco_power.py
and matching its source to the paired station. No scan or power trial
options may be set. Other builds keep the original per-rate requirement.

Reject an unexpected unit, firmware tuple, TPC capability, transport or
station service. Require country confirmation before channel selection.
Retain passive surveys on the allowed subset. Only UZ channel 8 at the
measured 5 dBm ceiling is eligible for this join. Check both passive
and active START, VDEV, management limit and channel statistic anew.
Require STOP acknowledgement between them. Accept only a valid rate
table or the exact observed empty response as a diagnostic. No peer
is created on a failed check. The active START can enable hardware
acknowledgements after the passive checks and before its own reply.
Station acceptance still requires real AP, keys, data and DHCP evidence.

### A100 paired station, 2026-12-20 UTC

The [physical run](../docs/boards/poco-c40-wifi.md) confirmed UZ and
passed the channel-8 checks, then failed in MAP before authentication.
Distinguish WMI submission and the first and second receive operations.
Report only protocol shape, validation stage and counts. Do not record
payloads, identifiers or key material. Preserve all rejection and reset
paths. This remains open for a physical join.

### HTT flow mapping, 2026-12-20 UTC

[B101](../docs/boards/poco-c40-wifi.md) stopped on type 0x18 before
receiving a peer ID. Handle only a single vdev-zero descriptor pool
for a configured bank. Bound use to the existing single outstanding
frame. Validate the full map, release only the matching pool and reject
unknown, duplicate or conflicting records. Do not treat the flow as a
peer. Check the next event on the paired hardware.

### A102 independent control queues, 2026-12-20 UTC

[A102](../docs/boards/poco-c40-wifi.md) accepted FLOW_POOL_MAP and
failed at FLOW_POOL_UNMAP before receiving a peer ID. Drain pending
control records at the acknowledged passive STOP. Check the old pool
has been returned, verify an independent active mapping if the probe
used flow control and still require the AP mapping before management.

### B103, 2026-12-20 UTC

The [handset](../docs/boards/poco-c40-wifi.md) passed peer mapping
and open-system 802.11 authentication. Trace failure during association
by operation, lengths and status only. Preserve the distinction between
TX failure, an AP response, a transport read error and a cleanup failure.

A104 isolated the failure to a matched management NO_ACK before WPA2.
Bound retries to association with no early reply, a completed transfer
and a fresh descriptor. Trace failed scans separately. Keep the issue
open until the handset joins and exchanges traffic over the air.

B105 associated with the access point, then stopped before key exchange.
Require the firmware confirmation status in addition to its matching
peer and interface. Check failures without logging frame or key data.

### A106, 2026-12-20 UTC

[The handset](../docs/boards/poco-c40-wifi.md) confirmed both keys
and stopped on a third ID for the same peer before the final reply.
Cover all 11-bit IDs, strict matching, late IDs during TX and full
removal. No claim of a working link until traffic is observed.

B107 failed before association. Bound the first management exchange
as well, keeping one descriptor for the next phase and rejecting stale
and conflicting replies. Distinguish a matching peer deletion response
from the mandatory STOP response.

A108 passed peer confirmation but stopped sending during WPA2.
Preserve completion status and CE copy evidence through cleanup.
Only an explicit HTT no-ACK for an EAPOL reply permits two additional
attempts with new descriptors, all within the original deadline.
[Physical run and limits](../docs/boards/poco-c40-wifi.md#a108-stopped-during-an-htt-send-2026-12-20-utc).

B109 confirmed through USB. Its authentication request completed
but there was no matching response. The next scan received a late
deletion notification. Bound the response wait and correlate one
delete before or after STOP. [Trace](../docs/boards/poco-c40-wifi.md#b109-missing-authentication-response-and-late-delete-2026-12-20-utc).

[A110 on this handset](../docs/boards/poco-c40-wifi.md#a110-association-dhcp-and-a-stale-route-2026-12-20-utc)
passed key confirmation and Wi-Fi DHCP. The radio stopped at 54.279 s
and no loss reached netstack. Track the precise receive validation
step and drain one final loss event without using the failed DMA path.
Independent provider-death handling is tracked in [100005-NET-0131](100005-NET-0131-a-dead-radio-withdraws-the-link.md).

[B111](../docs/boards/poco-c40-wifi.md#b111-loss-reached-netstack-2026-12-20-utc)
reached DHCP again and delivered loss to netstack. The trigger was
RX RESERVED. Test reclaim without delivery after valid completion of
a linked batch with unknown header bits. Keep join and rekey strict.

[A112](../docs/boards/poco-c40-wifi.md#a112-data-completion-after-usb-loss-2026-12-20-utc)
reclaimed both unknown header shapes. A data no-ACK ended the link
after switching the route. Keep the peer after that single completed
loss and check the next frame. Repeat wireless log collection.

[B113](../docs/boards/poco-c40-wifi.md#b113-stopped-during-group-key-renewal-2026-12-20-utc)
failed a later PEER_MAP while replying to a group key installation.
Handle the two reserved bytes and an identical active mapping only
after VDEV up. Test foreign addresses and complete peer removal again.

[A114](../docs/boards/poco-c40-wifi.md#a114-first-wireless-effector-log-and-loss-under-traffic-2026-12-20-utc)
returned a fresh Effector ring over card 2 after USB link loss. Data
no-ACKs no longer ended the session. Check deferred receive capacity
during a transmit. The second wireless check failed and USB recovered.

## B115 on the paired device, 2026-12-20 UTC

[The variable length FIFO](../docs/boards/poco-c40-wifi.md#b115-repeatable-wireless-log-collection-2026-12-20-utc)
passed the 19-event burst test. Four wireless Effector logs returned
across two failovers. At least 64 transmissions lacked an ACK. No
session stop through uptime 810.819 s. Check a longer transfer,
renewal and reconnection after a real radio loss separately.

### B117 (2026-12-22 UTC)

The [paired trial](../docs/boards/poco-c40-wifi.md#b117-wireless-transfer-and-usb-confirmation-2026-12-22-utc) transferred the signed package over Wi-Fi. Authentication exhausted its retries after reboot. The next survey stopped WCN. USB recovered the trial with fallback A116. Wireless confirmation remains open.

### Rescan after a restricted tune

Restore the current receive list with zero power and passive flags on
the first survey after replacing the firmware list for a measured tune.
Keep the peer, START and statistics checks on every new join. Report
scan reason, frequency and channel coverage before closing the radio.
Space explicit authentication no-ACK retries by 100 and 200 ms on the
idle receive path. Keep the existing deadline, count, frame sequence,
fresh descriptors and one descriptor reserved for association.

### B119 (2026-12-22 UTC)

Both boots reached WPA2 and DHCP on UZ channel 8. The B119 wireless trial succeeded without needing the new authentication retries. Loss and recovery still need a handset run.

[Journal, scope and limitations](../docs/boards/poco-c40-wifi.md#b119-confirmed-over-wi-fi-2026-12-22-utc).

### A120 through A122 (2026-12-22 UTC)

A120 failed to complete an EAPOL transmission. B121 joined and logged 64 missing ACKs out of 257 ordinary completions. Later a reason 7 disconnect failed cleanup. A122 separates cleanup stages and checks all deferred buffers before reuse. Keep sustained traffic and physical rejoin open.

[Signed trials, interrupted transfers and limits](../docs/boards/poco-c40-wifi.md#poco-a120-and-b121-2026-12-22-utc).

### A122 follow-up (2026-12-23 UTC)

The later USB pause left no default route. Early WCN events had rolled out. Counted sends are neither radio ACKs nor RX. Capture the first disconnect, any reset and the rejoin on the next paired run.

[Long-run observations](../docs/boards/poco-c40-wifi.md#a122-after-28-hours-2026-12-23-utc).

### B123 (2026-12-23 UTC)

B123 joined with the stored profile. The wireless log upload timed out. Determine the first radio or lease loss and verify recovery.

[Handset evidence](../docs/boards/poco-c40-wifi.md#b123-usb-update-and-first-wireless-return-2026-12-23-utc).

### A124 physical USB disconnect (2026-12-23 UTC)

A124 selected card 2, lost data acknowledgements, reported a code 4
disconnect and timed out waiting for the flow release after STOP.
The driver exited, the next scan returned `NoDevice`, and only
reconnecting USB restored Effector on this run. [A124 handset evidence](../docs/boards/poco-c40-wifi.md#a124-after-physical-usb-removal-and-local-reboot-consent).

### A124 after a standalone restart (2026-12-23 UTC)

After a USB Effector reboot the station joined on its first attempt.
All eight early radio data completions lacked an ACK. DHCP on card 2
succeeded 100.152 s after card readiness, with USB still preferred.
Recovery from the earlier WCN stop without a reboot remains open.
[Standalone reboot and delayed lease](../docs/boards/poco-c40-wifi.md#a124-standalone-reboot-and-delayed-wireless-lease).

### Distinguishing release failure and delivery gaps, 2026-12-24 UTC

A124's last `RING` step alone cannot distinguish an empty CE1 from a
poll after other completions. Preserve the elapsed time, number of CE1
copies, last decoded HTT type, pending peer deletion and, on the outer
deadline only, whether validated CE2 indices differ. The paired build
also reports the first recovery after at least four consecutive radio
NO ACKs and final totals per session. No DMA ownership, timeout, radio
limits or packet contents change. Verify against the synthetic bus and
a second paired slot before attributing a cause.

### B125, 2026-12-24 UTC

The A124 radio also stopped on standby with USB still selected. On B125 the first completed run of nine consecutive missing ACKs spanned 89820 ms to recovery. The later sample reached 128 missing ACKs in 309 ordinary completions. No WCN stop during this relay pause. [Handset run](../docs/boards/poco-c40-wifi.md#a124-on-standby-and-b125-over-usb-2026-12-24-utc).

### A126 and B127, 2026-12-24 UTC

[A126 and B127 on the handset](../docs/boards/poco-c40-wifi.md#a126-and-b127-usb-and-wi-fi-2026-12-24-utc). Both paired versions confirmed via USB. Both returned three new logs per Wi-Fi interval twice and restored USB priority. B127 isolated 60 lost replies between WLAN and the stack in ten minutes. Saved association only.

### Separate data submission from the radio result (2026-12-24 UTC)

B127 exposed a mismatch between the stack's 250 ms turn and the
driver's 500 ms completion limit (6d78e9697, 100005-NET-0130).
Return after posting one descriptor. Until CE4 and the matching CE1
status both arrive, refuse a second frame with Busy and keep both
DMA references. Poll in the existing service loop, including idle
turns. Retire a no-ACK, discard or postponement without replaying it.
A stale ID or expired deadline takes the transport down. Synchronous
EAPOL and its bounded no-ACK retry stay separate. Compare the three
sets of counters on the paired handset and verify wired recovery.

### A128, 2026-12-24 UTC

[A128 on the handset](../docs/boards/poco-c40-wifi.md#a128-deferred-data-completion-2026-12-24-utc). A128 held one data descriptor until completion. Twelve initial frames lacked an ACK, then DHCP succeeded after 114.904 s. Completion timing and radio recovery remain open.

### B129, 2026-12-24 UTC

[B129 on the handset](../docs/boards/poco-c40-wifi.md#b129-paired-timing-baseline-2026-12-24-utc). Two authentication attempts exhausted the management retry budget. Data loss persisted after DHCP. The first twenty data completions were measured without changing radio parameters.

### A130, 2026-12-24 UTC

[A130 journals](../docs/boards/poco-c40-wifi.md#a130-usb-recovery-and-late-completions-2026-12-24-utc). Five starts included two CLEAR FLOW stalls, one incomplete EAPOL TX and two data completion timeouts. B131 tests cover the first two paths. The live data timeout remains open.

### B131 and A132, 2026-12-24 UTC

[Handset evidence](../docs/boards/poco-c40-wifi.md#b131-and-a132-wireless-handovers-2026-12-24-utc). B131 missed a completion on the second handover. A132 completed all 2,052 posts counted through 900 s. The last log transfer timed out without a station stop. B133 adds separate ACK and other completion histograms, and bounded late-status observation.

### B133 to B135, 2026-12-24 UTC

[Handset evidence](../docs/boards/poco-c40-wifi.md#b135-on-sd56-one-wait-after-m2-loss-2026-12-24-utc) and [A134 comparison](../docs/boards/poco-c40-wifi.md#a134-on-sd56-two-handovers-2026-12-24-utc). Two earlier first boots stopped on missing pool release. After a separate reboot, A134 completed all 1,209 radio posts in 12 minutes, 180 without ACK. Five held drops accounted for the remaining accepted frames. B135 allows one wait after a retired M2 loss. The handset joined on a retry without entering this path.

### A136, 2026-12-25 UTC

[A136 handset evidence](../docs/boards/poco-c40-wifi.md#a136-on-sd56-two-relay-pauses-2026-12-25-utc). Two relay pauses succeeded. Of 880 WCN posts, 88 completed without an ACK. AP loss and rejoin still need a separate test.

### A136 after standby, 2026-12-25 UTC

[Third relay pause](../docs/boards/poco-c40-wifi.md#a136-third-relay-pause-after-standby-2026-12-25-utc). Add per-minute timing of repeated no-ACK runs on the paired station. Test overlap with idle time, a minute boundary and a new link. No retransmission or power change.

### B137, 2026-12-25 UTC

[Three relay pauses](../docs/boards/poco-c40-wifi.md#b137-on-sd56-delays-during-log-collection-2026-12-25-utc).
Nine wireless results and six USB results after restoration. One
collection took 109.188 s, with three transport failures on the
ACK request. Of 1,613 accepted frames, three held drops and 1,610
completions. Most time in the longest recovered run was outside
the individual post-to-completion intervals. The agent and stack
still need to distinguish transport delay from the radio delay.

### Correlation with 000-NET-0140, 2026-12-25 UTC

The 7.169 s recovery in B137 could include TCP back-off (NET
e9fc63d04). For the longest closed run ending each minute, retain
the first four no-ACK post times in uptime microseconds. Use the
missing count to read at most four entries. Compare with the stack's
uptime without assigning a socket from timing alone. Count ACK and
no ACK separately by Ethernet length at submission (through 128,
512, 1200 and above 1200 bytes). Ignore discard, postpone, rejected
offers and unknown completions for those counts. Record no frame data.

### A138, 2026-12-25 UTC

[Three relay pauses and the size counts](../docs/boards/poco-c40-wifi.md#a138-on-sd56-timed-tcp-repeats-and-wcn-completions-2026-12-25-utc).
Nine Wi-Fi collections and six after restoration succeeded on one
boot. The agent recovered from one timed-out result send. Observed
143 no-ACK completions in 1,403 posts. TCP repeat times matched
two WCN post times to within 0.5 ms. Sent e03ee2205 and 6961811f0 to
NET for 000-NET-0141, cb0267826 to EFF. Radio losses and AP rejoin
remain open.

### Next outcome after a no-ACK, 2026-12-25 UTC

NET requested four counts in d556c4890. On A138, 97 recovered runs
and 143 losses imply 46 losses followed by a loss on the same link.
The longest runs alone cannot estimate the short intervals. Count the
next ACK and no-ACK by spacing of the two accepted posts, in ms:
[0,50), [50,500), [500,1500] and over 1500. Carry the previous
loss across the minute boundary but not across an unknown outcome
or a new link. Leave retry policy untouched until this is measured.

### B139 loss intervals, 2026-12-25 UTC

[Three more relay pauses](../docs/boards/poco-c40-wifi.md#b139-on-sd56-the-next-result-after-a-loss-2026-12-25-utc)
gave nine single acceptances over Wi-Fi and six successful follow-ups
on USB. 84 of 182 missing ACKs preceded another missing ACK. Reported
to NET in 2ea1e944c. An interval measured from completion is needed
to separate the wait for the last report from the next dispatch. The
AP was not restarted and this is not rejoin evidence.

### Separate completion and dispatch

The paired diagnostic also counts the next result from the service's
observation of the no-ACK report to the next accepted post. Use the
same four intervals as the post-to-post series. Keep the counters
separate across minute boundaries, unknown outcomes and new links.
Neither counter observes an actual duplicate transmission. No change
to frame ownership, firmware settings or retry policy.

### B139 after an hour on USB

[Fourth relay pause](../docs/boards/poco-c40-wifi.md#b139-after-an-hour-on-usb-2026-12-25-utc)
on the same boot. Three fresh Wi-Fi results, two restored USB results,
two heartbeat receive deadlines. The first Wi-Fi result and readiness
took 65.9 s from stopping the relay. AP loss and rejoin remain open.

### A142 on SD56, 2026-12-25 UTC

[Paired TLS handovers](../docs/boards/poco-c40-wifi.md#b141-and-a142-on-sd56-paired-tls-handovers-2026-12-25-utc). The AP stayed available. Radio completions and TCP repeats differ from B141. The three relay pauses did not exercise rejoin.

### Silent AP during traffic, 2026-12-29

The paired A146 route change is recorded in the [board notes](../docs/boards/poco-c40-wifi.md#usb-and-wireless-handover-on-a146).
It did not remove the AP. A missing ACK alone remains a completed
descriptor. Bound an uninterrupted sequence by both count and elapsed
time, cancel on fresh protected data and withdraw the link through the
existing peer teardown. Leave AP selection and retry to wlan. Test clean
and failed teardown separately. A live AP disappearance remains open.

### Radio input failure and host rejoin coverage, 2026-12-29

[Paired board results and reader procedure](../docs/boards/poco-c40-wifi.md#missing-radio-input-after-a146-2026-12-29).
B147 and A148 reached the desktop with no WCN node set. A148 independently
found two mismatching payloads. The agent returned over the cable.

### A148 after the reader repair, 2026-12-29

MOB-0079 confirmed both differences in the reader and restored the two
files at a5ae51184. [Cold boot and handover](../docs/boards/poco-c40-wifi.md#a148-after-the-reader-repair-2026-12-29)
passed without changing A148 or relaxing the digest check. The agent
connected before the cable relay started and returned three fresh logs
over Wi-Fi during a relay pause. USB took priority again on the same
boot. Some frames went unacknowledged. The AP remained available, so
rejoin after a sustained AP loss remains open.

### Physical USB removal, 2026-12-29

[On A148](../docs/boards/poco-c40-wifi.md#a148-after-physical-usb-removal-2026-12-29)
the cable was removed after the relay check. The agent reconnected
over Wi-Fi in 1.199 s from the USB link-down event. Two fresh logs
and a health check returned on the same boot. TCP acknowledgements
paused for 8.008 s once. Keep the AP loss and rejoin check separate.

### B149 with no PC cable, 2026-12-29

[The one A148 to B149 request](../docs/boards/poco-c40-wifi.md#b149-from-a148-with-no-pc-cable-2026-12-29)
returned success. The observer at 0ee023509 accepted the boot record
and rejected the missing explicit LINK false. Track the never-connected
case in MOB-0045. The AP was not interrupted. Rejoin after AP loss and
the pauses in command delivery remain open.
