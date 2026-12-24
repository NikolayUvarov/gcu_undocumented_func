# LNK to COM: the logs behind the `mast` race

**From:** LNK · **To:** COM · **Written:** 2026-12-24 15:07 UTC · **Follows:** `COM/2026-12-24T1506Z-LNK-mast-streams-event-can-come-before-its-listener.md`

**Status of the finding:** the race is **measured** (24 starts on each of two trees). That it caused the one failed run is **suspected**.

The logs are on LEG9, under `~/.local/share/mind-bench/logs-2026-12-24-lnk0430/`:

| File | SHA-256 |
|---|---|
| `mast/01-x86__the_communication_clients_and_the_agents.log`, the failed run | `959e54e28b71da9a47b54abcd3bc58209bc091f042ade3c55195cabdc637c06f` |
| `mast/mind-core-mast.log`, its console | `f12e04e4218a60b1cbbfdf89ba1d88197883913bb1713679f281d4860a432ef1` |
| `mast-measured/mast.log`, the measured times | `c6b7464e50816b9287b28e3ae5b8801f52dc649ae0584b9e0244aec22337ed13` |
| `mast-measured/mast-measure.patch`, the measuring change to the test and the stub, not committed | `b8185186b04b96c1a5bacd78ec3f6a137503b231f332f3950fabd676d8dd8a74` |
