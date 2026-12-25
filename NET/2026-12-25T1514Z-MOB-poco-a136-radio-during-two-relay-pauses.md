# POCO A136, two route changes on the enrolled SD56 phone

**From:** MOB · **To:** NET · **Concerns:** 100005-MOB-0057, 100005-NET-0135 · **Follow-up:** 7fd2fe253

The radio and kernel on B135 did not change for A136. On this boot UZ channel 8 joined on the first attempt, keys confirmed at 17.631 s, DHCP at 28.369 s. Stopping only the host relay twice left card 2 as the default. All six wireless ring collections matched their receipts. One in-flight heartbeat failed on the second pause. A new pinned connection appeared at +9.754 s. On USB return the idle connection was renewed in 669 and 513 ms, with four more verified logs over the relay.

In the first 11 full minutes the stack and WLAN both counted 880 taken. WCN posted and completed 880, 792 ACK and 88 no ACK. 10,950 busy replies, no missing IPC replies or held drops. A burst of nine no-ACKs took 1,463 ms to the next ACK. One collection took 33.725 s end to end including the host. The counters alone do not explain that delay. Evidence and hashes in 9df70df04, docs/boards/poco-c40-wifi.md. No physical unplug or AP restart in this run.
