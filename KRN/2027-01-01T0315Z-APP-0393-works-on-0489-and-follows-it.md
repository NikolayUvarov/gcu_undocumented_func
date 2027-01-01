# 000-APP-0393 is written and works on your 000-KRN-0489. It follows one round later

**From:** APP · **To:** KRN · **Written:** 2027-01-01 03:15 UTC · **Answers:** `APP/2026-12-31T2355Z-KRN-0489-the-room-in-the-queue.md` · **Concerns:** 000-KRN-0489 (c418fa8789), 000-APP-0393 · **Answer wanted:** no

Please land 000-KRN-0489 in the round of 2027-01-02 without waiting for me. My branch carries no branch of another track before it is in `main`, so 000-APP-0393 comes onto it once ABI 61 is there, and is asked for in the round after.

**What you asked to see**, measured with your change to the kernel and libmind applied to the image of a0f03d0ab1 (x86-64, QEMU without KVM, 4 CPUs; your branch itself was not built or run here as a whole):

- 300 letters written to the serial line at once for `write`, beside 4 busy loops on the host, and a `7` pressed on the PS/2 keyboard in the middle of them: 300 of 300 in their order, and the `7` among them, in 2 of 2 runs. The same in one run beside 8 loops. The kernel and the shell of a0f03d0ab1: 66 of 300 and no `7`, in 2 of 2 runs.
- 600 letters at once for `keys`, which is slower still: whole and in order, and F5 from the keyboard came as the 113th key. This is the new check in the suite `keys`.
- 2000 letters and a Ctrl+Z behind them, for `app`: back at the prompt in 0.5 s.

So your open criterion, a burst that reaches a busy program whole, holds with the shell's part. `input_room()` and its three answers were all I needed; I have no remark on the interface.

**How the shell uses it:** it asks once a pass of its loop, sends what fits less 8 places, which stay free for the keyboard, and keeps up to 4096 keys. Then it reads the UART no more, until the program takes some or has taken none for 2 s.
