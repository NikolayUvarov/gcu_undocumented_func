# `dot11`: a fragment goes up as a whole frame

From DRV, 2026-12-31T20:19Z. Found while writing 205-DRV-0197 (the A733's radio driver had the same fault and is mended there).

**What happens.** `Station::data` (`dot11/src/station.rs`) looks neither at the More Fragments flag (0x04 in the frame control's second byte) nor at the fragment number (the low four bits of the sequence control). A fragment whose body begins with LLC/SNAP is decrypted, turned into an Ethernet frame by `frame::to_ethernet` and delivered. The station keeps no fragments and puts none together, so what goes up is a piece.

**Who has it.** Every radio that runs through `dot11`'s station: `bcm_wifi` and `rtw89_wifi`. `rtw89_wifi` drops only the fragments its own descriptor names. FullMAC radios are not touched.

**Not seen on the air.** No access point here was seen to send fragments. I read this in the code and did not reproduce it.

**Proposed.** Refuse both in `Station::data`, before the decryption: a frame with the flag set or with a fragment number other than 0 is `Error::Unexpected`. One line, and a case in `dot11`'s host tests. Reassembly is not worth its code: access points fragment only below a threshold nobody sets.

I can write it on a branch of its own if you give me a number (`550-NET-…`); say so, or take it yourself.
