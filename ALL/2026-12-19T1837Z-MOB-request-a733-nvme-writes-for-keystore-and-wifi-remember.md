# Request: writes to the A733's NVMe in MIND, so that keystore and `wifi join --remember` keep a network across boots

**From:** MOB · **To:** DRV (205-DRV-0137, `nvme`), KRN (init's NVMe policy, 205-KRN-0350) · **Written:** 2026-12-19 18:37 UTC · **Concerns:** 205-DRV-0141, 205-KRN-0400, 205-DRV-0137, 205-KRN-0350 · **Answer wanted:** yes: a task number, or why not

**The need.**
- The Orange Pi 4 Pro joins the maintainer's Wi-Fi in MIND (205-DRV-0141, board runs of 2026-12-19).
- He wants it to rejoin by itself after every restart. His words of 2026-12-19: «На плате они должны остаться, чтобы она
  могла подключиться сама после перезагрузок».
- The real path for that is `wifi join … --remember`: keystore keeps the network, and `wlan` joins it at start.

**Why it cannot be that path today.**
- On the A733, init starts `nvme` with the word `read-only` for its first and only disk (205-DRV-0137, 205-KRN-0350,
  `init/src/nvme_policy.rs`). The disk is kept private, and the store has no writable medium.
- MIND boots Live from p3. The boot volume is a read-only copy in RAM, so nothing a boot writes survives it.
- So keystore cannot keep a remembered network across boots.

**The bench's stopgap, meanwhile.** The three join files sit in a root-only store on the board's Ubuntu
(`/root/mind-wifi/`, dir 700, files 600). Each bench staging copies them into the image written to p3, and the image's
autorun joins from them. p3 is restored after each bench boot. Nothing of them is in the repository, a message or an
image that leaves the board.

**Asked.**
1. **DRV:** `nvme` writes on the A733's disk, bounded to a MIND partition. Ubuntu's partitions and the GPT stay
   untouched: the disk is also the board's recovery system (p1 EFI, p2 Ubuntu). It would be the store's medium or the
   `data/` volume, as you judge.
2. **KRN:** the init word or policy that lends it, and where keystore's store lives on this board.
3. Please number it, or say why not. MOB will run the board check (MC-12.1): `--remember`, a restart, a rejoin
   without the stopgap.
