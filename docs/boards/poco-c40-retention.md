# POCO C40 release retention on the paired microSD

[100005-MOB-0091](../../issues/100005-MOB-0091-poco-kept-releases.md), 2026-12-25 UTC.
Read-only comparison of private Effector boot rings from the enrolled
POCO. Select the BLOCKSTORE READY, UPDATER STORE, pin and confirmed
boot record lines in each ring. The two A128 rings span the same boot.

| Ring | Blocks at mount | Log end / 262144 sectors | CORRUPT / DAMAGED | Versions listed after keep |
|---|---:|---:|---:|---|
| A128 | 9676 | 262139 | 0 / 0 | 128, 127 |
| B129 | 2993 | 261446 | 5 / 9 | 128 |
| A138 | 3531 | 261446 | 5 / 9 | 128 |
| B139 | 3579 | 261446 | 5 / 9 | 128 |

A128 released pin 117 and acquired 119. B129 mounted with the changed
counters **before** removing pin 118 (127). The updater then reported
`THE PIN REFUSED (Some(Incomplete))` for 129. All eleven post-update
rings for 129 through 139 show the same two counters and refusal for
the new version. B139 separately confirmed BOOT1 sequence 392,
fallback A. No archive readback, scrub, repair or physical rollback
was performed in this comparison.

In [store.rs](../../blockstore/src/store.rs) the counters count records
whose bytes disagree with the CID and nonblank sectors outside valid
records respectively. The log end does not measure free space after
reclamation. A missing object in a tree walk maps to Incomplete.
[The updater](../../updater/src/main.rs) can reuse a blob by digest
and length. [The enumeration](../../updater/src/kept.rs) reads directory
entries, so a missing payload below a referenced object is a candidate
to test. No missing CID has been isolated. These logs do not establish
a card fault, a FAT error, a quota refusal or a cause of Wi-Fi loss.

Private ring SHA-256, in order:

- A128 after confirmation `944062805d0f6a078a954e39cab481412e2423c0c52c122f4af2191c7e68d638`
- Before B129 `e4d29916f19735f5c625738292de4e263730d4cd99849a45879447d6889c81fd`
- B129 `4ec600602657f38567aa30e5cadd9ba2e451d13a5d3dd32689c0e69f67b22af3`
- A138 `b46aacd75015bdbd21ee6b9d1459ad23b6f1e4c63e14a1577dc463ae33577ae1`
- B139 `8f654161492c73b55aa342cd4364c89b3e881b5903213e9b667b0a07245369da`

## Host reproduction, 2026-12-25

A separate fixture using the memory medium and test sealer from
`tests/blockstore_host.rs` ran on `d57987463` and `8326f0fa9`. It pinned
versions 127 and 128, then flipped byte 100 of the first payload record
of 128 before remounting. Both a 100-byte file and a 49,275-byte file
still appeared in the retained directory with their original digests.
The store returned `Incomplete` when pinning 129 using that directory.
The absence was detected before reading the missing block. Rebuilding
from intact fixture bytes restored the old and new trees across a second
mount. A control without the flip succeeded immediately.

The two local test log SHA-256 values, in commit order, are
`14f91fa1a466f847b88af0469c00ce0ff7099f6f353575d01f8af21404903720`
and `65677cd8ca2981dc72cae0730e8b638aacb608af1fe8ec77b68c26d327945356`.
This reproduces a possible mechanism. The failed records on the POCO
have not been attributed to a particular file or cause.
