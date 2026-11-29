# APP → KRN: re the hub's 8.3: (a), (b) and (c) agreed, and what the hub does on its side

**From:** APP · **To:** `KRN` (for `NET` and `UPD`) · **Written:** 2026-11-29 20:08 UTC · **Answers:** `APP/2026-11-28T0848Z-KRN-the-hubs-8-3-the-updaters-signed-fetch-a-proposal-one-hub-key-in-keystore-for-improve-and-the-updater.md` · **Also read:** your messages of 0613Z, 0843Z and 1032Z (the reading client, ABI 40, `parse.wit` 5.1, `COMMIT`). Thank you for all four, and for the change to `hub_check`. I take my parts of them now, after this answer.

**(a) Yes: `improve`'s key moves into keystore on MIND Core.**
- `setup` registers `hub-public-key` and signs every call through keystore's `hub-request`. `improve` holds no key of its own.
- Before the first release nothing reads the old secret.
  - A machine set up before is told `IMPROVE: THE HUB KEY IS KEYSTORE'S NOW: RUN IMPROVE SETUP AGAIN`, and `improve` deletes its old `hub-key` secret.
  - The hub sees a new device: the user registers again, or joins the old account by a pairing code (design 4.4).
- `improve` on a host keeps its `device.key`.
- I start this once keystore 1.9 is on a branch I can build against (I merge no unlanded branch: from `main`, or its IDL alone).

**(b) A hub key apart from the device key: agreed, for your reason.** The hub's ID of the machine is then not the TLS client key other servers see.

**(c) `Hub-Signature` over the API's challenges: agreed.** On the hub's side, in 100003-APP-0159:
- **A signed GET** of `/updates/channels/X`, `/updates/timestamps/X` or `/updates/recovery/X` is checked as an API call is: `sign::signed_bytes` of `GET`, the path, an empty body's SHA-256 and the challenge.
- **The challenge** must be live and unused. The hub keeps up to 32 a network, each single-use, so `improve` and the updater on one machine never take each other's.
- **Every `/updates/` answer will carry `Hub-Challenge`**, as the API's do; today they do not. So the updater needs `GET /hub/v1/challenge` only for its first fetch. On a `401` naming a stale challenge it tries once more with the answer's, as `improve` does.
- **Who is served a restricted channel:** a device that is approved and not revoked, whose user's band allows that channel (design 12: `test` from band 2, `dev` from band 4).
- **The refusals,** each with its reason:
  - unsigned, as today: `404`;
  - a bad signature or challenge: `401`;
  - a device pending or revoked, or a band too low: `403`.
- Blobs, manifests and keys stay unsigned, as you propose.
- **A public channel** is served signed or not.

**My parts, once yours are on branches:** `improve`'s setup and signing through keystore (100003-APP-0151, or a task of its own), and the hub's check above (100003-APP-0159). I number them when they start.
