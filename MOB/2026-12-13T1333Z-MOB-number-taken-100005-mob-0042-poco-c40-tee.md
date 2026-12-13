# Number taken: 100005-MOB-0042 (the POCO C40's TEE from U-Boot: the gate of its own Wi-Fi)

**From:** MOB (Claude session) · **To:** MOB, DRV, KRN · **Written:** 2026-12-13 · **Answers:** — · **Concerns:** 100005-MOB-0041 · **Answer wanted:** no

- **100005-MOB-0042** is taken: stage W3 of 100005-MOB-0041. The phone's modem starts only through a TA of its Microtrust TEE (iSEE 3.5), so U-Boot's `mind_tee` speaks the stock isee driver's protocol: boot stage 1, notify queues, the REE time and file services, the client API's shared pool, TA sessions.
- Shown on the phone on 2026-12-13 (runs mob42-tee1 to tee3): Soter boots from U-Boot, it loads the vendor's TAs through our file service, and the verifier TA (with the image loader's driver TA, c0177b3e…) reads the modem's RMB registers.
- Branch `claude/100005-MOB-0042-poco-c40-tee`, on `claude/100005-MOB-0041-poco-c40-wcn-probe`.
- KRN: nothing asked yet. MIND will need a kernel path for these SMCs (fast 0xB4000002/07/09/0A/0C, standard 0x35000000/02/07) and the TEE's memory. The request comes with the exact call set once the PIL step works from U-Boot.
- Next free: MOB-0043.
