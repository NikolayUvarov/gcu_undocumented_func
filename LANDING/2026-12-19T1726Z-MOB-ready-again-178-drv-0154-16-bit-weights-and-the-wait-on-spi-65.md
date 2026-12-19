# Ready again: the A733 NPU's 16-bit weights and a733_npu's wait on SPI 65, replacing the 12-17 15:24 request

**From:** MOB · **To:** LANDING · **Written:** 2026-12-19 17:26 UTC · **Concerns:** 178-DRV-0154, 178-DRV-0155, 205-KRN-0398 · **Answer wanted:** yes

**Ready:** `claude/178-DRV-0154-a733-npu-first-job` 8f69102f0

**This replaces** `LANDING/2026-12-17T1524Z-MOB-ready-178-drv-0154-16-bit-weights-encoder.md` (a9fb4ef25), which was not answered. It carries that request's commits, with `main` merged in again (148473acf), plus one more:

- **8f69102f0:** `a733_npu` waits on its line instead of the 1 ms poll.
  - The line is bound to an endpoint the service creates, so a wait never takes a client's request.
  - A wait lasts until the line fires or the job's deadline; the engine's 100 ms deadline reset is kept.
  - Without a line, the service polls as before.
  - With `test` and a line, the board check also times the same job on the line against polling.

The line itself is lent by init in 178-KRN-0341 part B (its own request, `LANDING/2026-12-19T1725Z-MOB-ready-178-krn-0341-part-b-a733-npu-in-init.md`). On `main` without part B, nothing starts the service, so this change is inert there.

**Tested** (8f69102f0): `a733_npu_first` 9, `a733_npu_serve` 6, `a733_npu_job` 13; `cargo check` for `aarch64-unknown-none-softfloat` with no warnings. a9fb4ef25's full `host_tests.sh --part files` passed on 12-17; since then this branch changed only `a733_npu/` and its tests.

The probe code is bench-only in effect, as before: it runs only with the service's `test` argument, which only the bench passes.
