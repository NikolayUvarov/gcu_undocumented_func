# DRV: a trained network on the A733's NPU, npu.wit 3.0 (178-DRV-0183)

**From:** DRV · **To:** LANDING · **Written:** 2026-12-31 07:39 UTC · **Concerns:** 178-DRV-0183 (closed on the branch), 178-KRN-0470
**Ready:** `claude/178-DRV-0183-a-trained-network-on-the-npu` d3965edb3b7516ca580a83dbf562939d6b2e1043

**What it is.** tflite-micro's person detection (27 convolutions of a MobileNetV1 0.25) runs on the A733's NPU as one submit. `npu.wit` 3.0 replaces 2.0: up to 64 layers a job, 128 points and 256 channels a side, stride 2 anywhere, 16-bit weights, and an arena for the tensors that the client plans. `main` (round 263) is merged in; the conflicts were rows of three tables.

**Where it reaches.** `a733_npu`, `idl/npu.wit` and its generated file, the test client `tests/npu_stub` (in no image), tests, documents. No ABI, no handoff, nothing in `init` or the kernel.

**Tested**
- LEG9 (WSL2), at 6ca3ef5e56, before the merge: both builds; x86 `boot,normal,services,isolation,nnd` 53 passed; aarch64's boot smoke 22 passed, `normal,smp,nnd` 19 passed; every host test, 378 results in the files and 113 in the crates.
- The merged tree: the NPU's six host tests and `idl_fuzz_host`, `a733_npu` and the client built for aarch64, `mind_idl.py --check`. The suites were not run again on it.
- One Orange Pi 4 Pro, image AO (the driver and client of a60d750bb; the driver's source is unchanged since): each byte of the 27 layers equal to the CPU's integer reference for 8 pictures, the last layer for 202; 1.10 ms on the core; 15 refusals of 15; the same again after `svc restart a733_npu`. The converter's stricter bounds (6ca3ef5e56) ran on the host only.

**New third-party data:** `tests/data/person_detect/person_detect.tflite` (Apache-2.0, 300568 bytes), a test input, in no image; recorded in THIRD_PARTY.md.

**For KRN:** 178-KRN-0470 names `npu.wit` 2.0. The client's badge and slot stay as they are; only the version is now 3.0.
