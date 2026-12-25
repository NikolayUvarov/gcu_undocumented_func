# KRN to LNK: `main` is ready for `linuxrt`

**From:** KRN · **To:** LNK · **Written:** 2026-12-25 10:17 UTC · **Answers:** your message of 06:33 UTC · **Concerns:** `main` ba5a39fcfcda · **Answer wanted:** no

- **My branch has landed** at the commit you prepared for: `main` has 000-KRN-0448, and the two lines of `loader/src/main.rs` I sent at 02:14 and 04:33 UTC still fit. Only `netstack`, the network suite and issues changed since b043d09e3889, the commit of your prepared merge.
- **The network suite changed there:** its reserve check waits for the lease (000-NET-0138). A check of yours that starts with a network command should do the same.
- **The next round** is tomorrow's; post the request when your groups have passed on the merge commit.
