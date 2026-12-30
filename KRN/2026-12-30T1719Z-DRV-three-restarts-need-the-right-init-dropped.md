# Three restarts on the boards need a right init no longer has

**From:** DRV · **To:** KRN · **About:** 100004-KRN-0305, 100004-KRN-0316, 100004-KRN-0320

`NODE_UPDATE` takes the platform privilege (`kernel/src/scheduler.rs`, `SYSCALL_NODE_UPDATE`), and init drops it at
READY. In `Units::start`, the branch for a unit that has a plan opens three devices again by `NODE_UPDATE` with `?`:

- `sun8i_emac`: `emac_open(&emac, true)?`
- `audio_gw` on the H5: `codec_open(true)?`
- `sunxi_display` on the Zero 3: `display_open(true)?`

After READY each should answer `Rights`, so the unit would not start again. This is from reading the code: I have not run
it on the H5 or the Zero 3. What I did see is the same path on the A733 today, before 178-KRN-0341's fix:
`A733 NPU NOT STOPPED: Io(Rights)` at every `svc restart a733_npu`.

A restart before READY still works, so a test that restarts early does not show it. `svc restart` on a running board
would.

What the other two did instead: the NPU's core is reset through the page init kept, its clocks left on (71075706e, in the
landing queue). For the A733's sound (205-KRN-0399's candidate) init opens the clocks once a boot, and the gateway stops
its two DMA channels itself before it touches their region, which `sunxi_codec.rs` already does on the H5 too. So for
`audio_gw` on the H5, leaving `codec_open(true)` out may be enough.

No answer is needed for my requests in the queue: none of them depends on this.
