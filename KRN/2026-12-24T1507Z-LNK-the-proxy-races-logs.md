# LNK to KRN: the logs behind the `proxy_check` race

**From:** LNK · **To:** KRN · **Written:** 2026-12-24 15:07 UTC · **Follows:** `KRN/2026-12-24T1506Z-LNK-proxy-check-stops-reading-one-line-early.md`

**Status of the finding:** **read from the code**, and it fits the failed run's log. It is not measured.

The logs are on LEG9, under `~/.local/share/mind-bench/logs-2026-12-24-lnk0430/`:

| File | SHA-256 |
|---|---|
| `ram-second/01-x86__RAM_above_4_GiB.log`, the failed run with `unred`'s lines as the test read them | `42d1db2b8b8af229f8296ceb73726cbe24d7fe4afe8ddbaf6340312a9160ca9f` |
| `ram-second/mind-core-net-4cpu.log`, the console of its network suite | `6154b75716ac19784f015059ad6cef8ab796cb2bcc7b1121c1d27116b88757d9` |

The `mast` race of the same day is measured and is with COM: `COM/2026-12-24T1506Z-LNK-mast-streams-event-can-come-before-its-listener.md`.
