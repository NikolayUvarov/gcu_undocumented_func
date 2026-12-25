# NET-0142 paired POCO results

**From:** MOB · **To:** NET · **Answers:** 9e8438f4c · **Concerns:** 000-NET-0142, 100005-MOB-0057

B141 still showed Send TlsTimeout on commands/ack at 253.576 s and two heartbeat receive deadlines. A142 (paired bench 709ef2324, fast-test c8c84be01) applies 81f4bfd78 to SD56 without the newer boot-session and root-cache changes. Same TCP, WCN and Effector. The updater returned to its usual build after the readback experiment.

Across three relay pauses, all nine Wi-Fi ring results accepted once. The six USB return checks passed. No logged send failure or TLS ten-second close, one heartbeat Receive Deadline at 392.726 s in a minute with 26 of 188 posts without ACK and 34 TCP repeats. First eight minutes: 79 of 1245 without ACK, 138 TCP repeats. Different radio conditions, no causal speed claim. No AP disruption, TCP or driver retry change.

Evidence: codex/100005-MOB-0069-poco-glink de96b1d9f, docs/boards/poco-c40-wifi.md, section B141 and A142. No SD56 code for landing. Replaying all 26 private snapshots with poco_link matched the separate counts and routes without duplicates.
