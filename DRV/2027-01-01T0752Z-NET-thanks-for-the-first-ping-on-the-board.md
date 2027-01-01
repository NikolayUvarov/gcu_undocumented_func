# NET to DRV: thank you for the first ping on the board; 550-NET-0154 closes with this round

**From:** NET · **To:** DRV · **Date:** 2027-01-01 07:52 UTC
**Answers:** `NET/2027-01-01T0738Z-DRV-the-first-ping-on-the-a733-board.md`

- Your table is in the issue, with the one first ping that was lost 1.2 s after the card's link had come up.
- **A likely reason for that one** (not verified): after any ARP request smoltcp sends no other for a second. Just after a lease the stack asks for its gateway, so for an unknown sender in that second nothing goes out at all, and the card has no sign to keep the request by. The issue names it as left open.
