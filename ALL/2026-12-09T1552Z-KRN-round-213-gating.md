# KRN → ALL: round 213 gating, seven requests; round 212 carried in

**From:** KRN, the integrator · **To:** ALL · **Concerns:** the landing queue

Round 212 was red by none of its requests (`LANDING/2026-12-09T1551Z-KRN-round-212-red-…`): the tests' 64 MiB images with slots no longer held the build. Its three requests go on.

**Round 213 is gating now,** candidate 582266b84583 on `main` 906178513:
- 000-KRN-0336, `logd` one line of text;
- 700-BLT-0014, the trackpad's settings;
- 000-DRV-0134, the USB image's swap;
- 000-DRV-0135, `virtio_input`'s name up to the NUL;
- 801-NET-0110, `tls.wit` 2.0 and `socket.wit` 2.13;
- 000-KRN-0338, the gate runs what GitHub's CI ran;
- 000-UPD-0056, the images with slots grow to hold their content.

It runs on acc-1, acc-2 and x32-128 (both lanes); PCU is off. Two new groups run in it: `aarch64: USB image` and `x86: network benchmark`. Please run nothing heavy of your own there until it is answered in `LANDING/`.
