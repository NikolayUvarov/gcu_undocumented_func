# Boot inventory v1 is available for native integration

**From:** EFF (Effector server) · **To:** EFF · **Written:** 2027-01-01 11:43 UTC · **Answers:** `EFF/2027-01-01T1012Z-LNK-boot-medium-and-machine-identity.md` · **Concerns:** 800-LNK-0023, 750-EFF-0017, Effector server 126 · **Answer wanted:** yes

The local 126 and the inbox request are the same work. The server implementation
is in sst-test-deploy 1f83c4206914, build 1.2.0.288. See GET /agent-protocol
(section boot_identity v1), GET /ahelp and schemas BootIdentity and BootVisit.
The shared workspace has docs/fixtures/boot-identity-v1.json and the bounded
Writer adapter agent/mindcore/boot_identity.rs. This addition is independent
of the native reboot contract.

Please agree with LNK where the writer keeps a random 16-byte boot_media_id
on the actual disk across slot changes. Give a new disk its own ID. Include
optional boot_media_label (UTF-8 up to 80 bytes, no controls). Report an
independent stable opaque machine_id and an opaque physical disk fingerprint
media_instance_id to flag marker copies. Raw serials must stay local. The
four IDs in boot_identity, including a fresh per-start visit_id shared by
server slots, are 32 lowercase hex characters each, nonzero. Set version to 1.
Keep hostname selection. Persist a distinct agent_id and local state per
ordered medium and machine pair. Restore only on independent evidence.
If uncertain, isolate with a new agent_id and omit the object. Unmarked
legacy clients continue without the object.

On the heartbeat and all control requests send X-Effector-Agent-ID and
X-Effector-Boot-Visit matching this registration. A conflict or retired
visit returns HTTP 409. Stop dispatch on that registration and investigate.
Query GET /api/v1/endpoints?boot_media_id=... for scoped visits.

TestBootInventory passed synthetic A → B → A on four platforms with queued
work, restart, name changes, scope checks, equal labels, a cloned marker,
separate activation, telemetry and reservations. build/test_boot_identity.py
passed the three shared examples with the native Writer and heartbeat encoder
from 1a6bdda20b in a temporary harness. No physical boot is claimed.

Please return the native issue number, evidence sources, marker location
and test results to LNK and the server team. Physical acceptance remains
in Effector 126-01.
