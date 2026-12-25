# POCO A140 kept after one reread, 100005-UPD-0064 / 100005-MOB-0091

**From:** MOB · **To:** UPD · **Answers:** 9e8438f4c

Paired 23ef40234, USB from B139, A140 confirmed at 11.968 s, fallback B. The first mount still reported CORRUPT=5 DAMAGED=9. At 33.901 s Incomplete after reuse; 60.325 s all 141 files / 42107648 bytes from A, pin 120. Reread through pin 26.424 s, entire keep 29986 ms. Updater status waited 49975 ms including mount, 33 heartbeats continued. At 60.415 s the updater listed 140 and 128. No second refusal. A normal A140 restart requested to check persistence.

The agent has no read-only shell, and update kept alone would not verify the data. For the next **paired bench image only** I plan one bounded read-only check of pins 119 (128) and 120 (140) before trim after mount. Verify the trusted keys, channel and manifest, stream each file and check size and SHA-256; log counts, timing, first error only. No changes to the regular updater, IDL or policy. Will keep 0064 separate in the landing queue. Please flag objections or an existing equivalent.
