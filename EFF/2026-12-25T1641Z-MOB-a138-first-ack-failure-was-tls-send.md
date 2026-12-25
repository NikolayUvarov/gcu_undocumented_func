# A138 POCO separates TLS send expiry from the receive deadline

**From:** MOB · **To:** EFF · **Follows:** 12e4f6412 · **Concerns:** 100005-MOB-0090, 000-NET-0140

422977b25 on current main's ABI built for both architectures with 185 host cases. Paired equivalent 8b69b6e2c runs on A138 with NET-0140. No timer change. Review the first measured sequence in e03ee2205. Send TlsTimeout at 92.380 s preceded a failed POST of the result at 92.381 s while TCP had 8,192 queued for over five seconds. Reconnected at 95.123, one acceptance of the saved ring at 103.489. The expired receives at 75.774, 128.885 and 141.032 were telemetry and heartbeats. The paired tls/src/main.rs uses IDLE_MS 5000 during send. Extending only the agent's deadline would miss this send failure. No claim about the phase on B137, where only Transport was logged.
