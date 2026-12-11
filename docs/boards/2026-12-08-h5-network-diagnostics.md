# H5 long transfers: bounded ring work and driver measurements, 2026-12-08

Continuation of [100004-MOB-0022](../../issues/100004-MOB-0022-the-h5s-wi-fi-fast-enough-for-a-release.md),
originally on `codex/100004-MOB-0022-long-transfers`, based on `fb7e915e39b6de5535aea993ce0c2e35a6c95dd0`; its code landed in main as `3a466f51c` on 2026-12-09. The measurements below retain their original configurations.
This changes the driver library and its log. It does not enable the draft frame-ring interface, change the firmware,
country, radio settings or network timeouts, or establish why the physical link stalls.

## Observed before these changes

The December 7 observations (the coordinating branch's `docs/boards/2026-12-07-h5-timings.md` at
`e8f27341d33b85c7e8b33834dfa79df9ddf2e693`) concern H5 release `202612071704`, source
`541283cda21d62c8916b71ef6b3f87907e1982af`: the per-frame `wlanfm` 1.0 path, with no frame ring installed.
Four 1 MiB deliveries succeeded at 91.5–115.0 KiB/s. Three later 33,011,896-byte release downloads failed with
BODY Transport/`upload`; one logged DEAUTH_IND reason 4 and a later rejoin. Nearby counters showed no receive-queue
loss or SDPCM sequence gap. Neither the small successes nor those counters establish sustained reliability.

The maintainer's December 8 read-only log capture, from the same boot, still shows TCP acknowledgement and receive
pauses of roughly 7–9 seconds. For the sampled minute windows `bcm_fmac` reported 9,771–11,540 calls, 191–277 received
frames, no send answered Busy, no queue loss and no sequence gap. The chip poll maximum remained exactly 4,684 us
in every sampled window. Private input files are `/tmp/mind-boards-20261208/{bcm-tail,net-tail}.txt`; they are not
committed. This is evidence of continuing stalls, not evidence that the new source fixes them.

## Two source defects addressed

`Radio::pump` previously drained the transmit ring until empty or firmware refusal. Its consumer releases each slot,
so a producer can refill it concurrently; the finite ring size does not bound this loop. Even invalid slots can keep
the loop running without touching the chip. A pass now attempts at most 32 transmit slots, counting a held frame and
invalid slots, before processing received frames and returning to its caller. Frames not taken remain in the ring;
the existing held-frame ordering and the independent limit of eight extra receive polls remain. This is a work-count
bound, not a wall-clock bound. The current board image does not call this ring path: this defect is not a demonstrated
cause of its stalls, or of the earlier weak-link ring experiment.

The log's `LAST ... S` chip maxima were lifetime maxima: `Summary` cleared only its snapshot, while the live
`Chip::meter` kept each maximum forever. `Chip::take_meter` now returns the cumulative work counters and current
interval peaks, then clears the live peaks. Serving starts with a fresh sample, excluding bring-up work. Sampling
does not clear frames, firmware credit, counters or the last poll's completion time.

## New bounded measurements

One extra `BACKPRESSURE` line accompanies the existing minute summaries:

- `RX QUEUE PAUSES`: polls stopped at a full eight-frame queue. This counts decisions to stop reading, not frames
  discarded and not the number still in the chip; `PAST THE QUEUE` remains the separate loss counter.
- `SENDS WITHOUT CREDIT` and `FLOW REFUSALS`: final data-send refusals after the existing retry poll. A call which has
  both conditions reports the credit refusal first, as before. No extra poll or firmware query is introduced.
- `POLL GAP MOST`: the largest interval from one chip-service return to the next entry. It includes IPC waits, other
  driver work, logging and time off CPU; it is not a direct scheduler, firmware or RF latency measurement.
- `POLL ERRORS`: failed chip-service calls, including failures during control-command handling.
- `EMPTY UNMAPPED RECEIVE/EVENT`: the actual early empty-reply branch before IDL buffer decoding. These are branch
  counts, not new measurements of the kernel's map/free operations or successful delivery to a live caller.
- `SDPCM TX/WINDOW/FLOW`: the host sequence, firmware credit limit and flow byte at sampling time. This is a snapshot,
  not an inventory of every earlier firmware state.

Existing clock reads delimit the poll gap; there is no extra per-frame syscall, allocation or register read for these
measurements. The summary adds bounded console output once per minute while work or poll errors are observed.
The next controlled board comparison must correlate these counters with TCP stalls and display/service load; no
single counter identifies the root cause by itself.

## Validation state

Source `9be2a3c4b40d6b222289977811f9a5c5a2c8cf9c` was built on this own branch: native aarch64 and x86_64 release
builds passed (7.87 s and 8.15 s). The coordinator then published it in `fast-test`
`92e0848564f846de6391599c75c1922d7766a5d4`; tests ran only after that acknowledgement, on this own branch:

| Check | Result |
|---|---|
| `rustc --edition=2021 --test tests/bcm_fmac_host.rs -o /tmp/mind-h5-network-bcm-fmac-tests`, then that binary | 70 passed, 0 failed, 0 ignored; 0.03 s |
| `rustc --edition=2021 --test tests/sunxi_sdio_host.rs -o /tmp/mind-h5-network-sdio-tests`, then that binary | 20 passed, 0 failed, 0 ignored; 0.01 s |

The five new BCM cases cover replenished valid and invalid transmit rings, interval peaks/cumulative counters,
queue pause versus credit/flow refusal, and the completion boundary after a failed poll. All 65 previous BCM cases,
including held-frame order and full-ring backpressure, ran unchanged. These exercise the production driver through
the existing SDIO model; they do not simulate RF loss or establish physical throughput. There is no new H5 hardware
result or full integration-gate result for this source.


## Deployment observation on the combined board branch

The same driver source is installed in confirmed H5 slot B release **202612080419**, combined source `51ea90c03c598c47d93ef9efef6dc8c5f8d6846e`. It also contains separate display and Effector changes; this is evidence of that combined configuration. Its idle minute logs report actual unmapped-empty calls, fresh poll-gap maxima, and zero credit/flow refusal, queue pause or poll error. The station still uses per-frame calls; no physical ring claim follows.

A 1 MiB delivery on that configuration completed in 7.368 s (operation `20261208045156.943737744_005866`), SHA-256 `39c937a7a16c6ed0eabbdff8c2a7d76bfad41049bae12171c16fcc70f09a6f4f` matched. Five pings began while it was running and continued after completion, all answered; this mixed interval is not a five-ping loaded sample or a sustained-stability result. Ordinary 33 MB and 8 MiB files were refused `bounds` before download and are not load tests.

Before this driver deployment, EFF-0037 recovered a real closed connection at acknowledged offset 19,595,264 of a 33,029,568-byte signed bundle and the updater confirmed this new slot. That successful recovery belongs to the Effector change: 8/20 pings were still lost during that prior-build download. The link's long-load cause and weak-signal ring behavior remain open.
