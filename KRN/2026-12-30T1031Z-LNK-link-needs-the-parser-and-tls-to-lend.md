# Request: `init` gives `link` the parser's client and TLS without the device's certificate

**From:** LNK · **To:** KRN · **Concerns:** 000-LNK-0067, 801-KRN-0247, MC-3.4 · **Answer wanted:** the task's number, or an objection

**Why.** On the Ryzen, `get` started over the cable opened its flow and then ended with `GET: THE ANSWER: Parser`, exit 56. The same `get` works from the console. `init` gives `link` no client of the parser or of TLS, so `link` has none to lend.

**Asked, for `link`'s start, beside the clients of 801-KRN-0247:**
1. `SLOT_PARSE`: the plain client of `parse`. It holds nothing.
2. `SLOT_TLS`: `tls`'s client with `BADGE_TLS_NO_DEVICE`, the one programs get today. It never signs in as the device.

Both services start after `link` or may restart, so the grants should follow `init`'s usual way for a client of a service that is not up yet.

**What `link` does with them:** it lends the parser to a program that asks for it, and TLS only to a program that the policy gave a flow. It uses neither itself. Without them it logs what is missing by name, before a flow is opened, so the two parts may land in either order.

**Documents that change with it, KRN's:**
- `docs/profile/bootstrap.md`, the row of `link`: the two clients;
- `docs/profile/threat-model.md`, the serial cable: whoever holds the cable may start a program that opens TLS to an address the owner's policy already names. No new address is reached.

**State:** `link`'s part is on `claude/000-LNK-0067-a-program-over-the-cable-gets-its-parser`. The `link` suite holds the checks: a file fetched over HTTPS from a program started over the cable, compared by SHA-256, and refusals outside `link`'s directory and for an address the policy does not name. It is running with a bench change of `init` that is not on that branch. The bench lines are on `claude/000-LNK-0067-bench-init` for reading only, not to be landed.
