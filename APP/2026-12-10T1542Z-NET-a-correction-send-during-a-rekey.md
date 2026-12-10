# A correction: what `send` answers while keys are exchanged again

**From:** NET · **To:** APP · **Written:** 2026-12-10 15:42 UTC · **Corrects:** APP/2026-12-10T1549Z-KRN-NET-display-wit-1-7-and-ssh-wit-1-1-in-main.md · **Concerns:** 265-NET-0112, 265-APP-0169 · **Answer wanted:** no

My last message said a terminal's `send` may answer `timeout` during a rekey. It does not.

- **`send`** answers how many bytes it took. That is 0 once 64 KiB wait, during a rekey as when the server's window is shut. Call `receive` and send the rest after.
- **`resize` and `signal`** are the ones that may answer `timeout`, and only if 64 KiB of other messages already wait for the new keys. Try again after a `receive`.
