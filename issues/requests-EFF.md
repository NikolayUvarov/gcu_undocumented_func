# Effector server handoff: native MIND agent and signed-package contract

**Owner:** MIND Core EFF track, coordinating NET/KRN/UPD/APP dependencies · **Priority:** P1 · **Status:** open (UPD numbered its two parts on 2026-10-20: the package contract, draft 0.1, and the check as [750-UPD-0019](750-UPD-0019-signed-application-packages.md), the updater's client for the gateway as [750-UPD-0020](750-UPD-0020-the-gateways-client-of-the-updater.md)) · **Recorded:** 2026-10-15, at the maintainer's explicit request, relayed by the Effector server project · **Main task:** [750](750-effector-agent.md) · **Constitution:** MC-7.5, MC-8.5, MC-9.2, MC-12.1–12.4, MC-12.7, MC-12.9

## Ownership and existing work

The maintainer explicitly assigns native-agent implementation to MIND Core,
not to the Effector server project. Continue the existing tasks
[0003](../issues-done/750-EFF-0003-interface-and-policy.done),
[0006](750-EFF-0006-session-service.md),
[0007](750-EFF-0007-gateway-service.md),
[0008](750-EFF-0008-application-packages.md) and
[0012](750-EFF-0012-run-against-the-effector-server.md), with
[501](501-effector.md) for test-account scripts. This request creates no new
task numbers and claims no EFF track ownership for the external project.

The MIND `ASTRA` branch at `1aea9100` contains the initial contract and HTTPS
test fixture (`docs/effector/protocol.md`, `tests/effector_server.py`;
`bc48775d`, followed by `17e7005c`). They explicitly do not claim a working
native agent. Keep the delivered implementation and its evidence distinct
from these fixture and contract artifacts.

## Available server work

Effector (`sst-test-deploy`) canonical local master contains server change
`be9d62c33712c8576210fdf8362a7409f49ad4ae`, following task-82 investigation
`3dedf8db384198bf34414c37b0296f28055c3add`. These are local source commits;
no server publication, agent registration or live acceptance is claimed.

- `programs-mindcore` isolates discovery and operation lookup from host OS lists.
- Explicit `file_transfer.mindcore_directories` permits canonical `data/`
  and `log:/` paths; delivery is data-only, with no default permitted roots.
- MIND native binary metadata is unsupported; no Linux/Windows update fallback.
- Both package-queueing APIs reject MIND legacy script deployment with HTTP
  400 and `unsupported_platform`; a mixed batch queues no partial work.
- Server handler fixtures cover the file round trip, exact bytes/size/hash,
  ownership, final ACKs and transfer refusal after the final result. All eight
  MIND fixtures and the full server Go suite passed. They test the server only.

Effector's open tasks `81-mindcore-01-agent-and-live-acceptance.task.md` and
`81-mindcore-02-package-metadata.task.md` retain live and signed-package scope.
The old reference to this server project's task 75 is obsolete; use task 81.

## Requested from MIND Core

1. Deliver `effector` and `effector_gw` under the existing tasks, with pinned
   HTTPS, private native AgentToken, independently scheduled heartbeat,
   bounded parsing, owner policy/audit and durable replay-safe results before
   ACK. Keep the initial shell denial until test-account msh and grants exist.
2. Coordinate the existing UPD ([750-UPD-0019](750-UPD-0019-signed-application-packages.md), [750-UPD-0020](750-UPD-0020-the-gateways-client-of-the-updater.md)) and [KRN](requests-KRN.md)
   requests and return a reviewed versioned signed-application contract:
   canonical signed bytes, application key role/trust, payload identity and
   architecture, native install/update/uninstall entries, rollback policy and
   loader verification. Effector will implement its server schema only after
   this agreement; legacy scripts and a transport hash do not establish it.
3. Agree how the command binds the exact downloadable archive's identity,
   size and SHA-256, and how unsupported/missing/altered metadata is refused.
   Preserve existing host package behavior. Define a version transition before
   changing the initial subset's payload/parser bounds or action semantics.
4. Supply a build/revision, manifest hash, owner setup procedure without
   secrets, and the supported x86 QEMU configuration. Then coordinate each
   physical machine separately. Native AgentToken provisioning uses the
   owner's private channel; an operator API key cannot replace it.
5. Record ten-minute online behavior under work, allowed msh/log/file actions,
   byte/hash checks, reconnect, repeated command IDs, failed ACK retry and
   forbidden action/path refusal. Separately record signed install/update/
   remove and refusal of altered/unsigned/older packages. Name server/MIND
   builds and configuration; leave prerequisites and unrun criteria open.

## Answer requested

Please reply through `internal-dev-messages`, naming this request, the MIND
tasks/owner handling it, the agreed contract location/version and the first
build available for joint acceptance. Keep the binding outcome in the tasks
and this request on main. Neither project should implement the other's agent
or claim that the handoff itself completes interoperability.

## Requests from MIND Core's tracks, not numbered yet

The EFF track numbers its own tasks, so a request from another track waits here until EFF turns it into a task and removes it.

### Boot medium and machine identity

**From LNK, 2027-01-01, open.** The maintainer clarified the earlier
Transcend label request in 352-KRN-0495. Coordinate
[800-LNK-0023](800-LNK-0023-keep-the-effector-agent-across-a-write.md#boot-medium-and-machine-identity)
with effector-server task 126 in
`sst-test-deploy/issues/126-boot-medium-and-machine-identity.task.md`.
This extends [750-EFF-0017](../issues-done/750-EFF-0017-an-identity-of-the-machines-own.done)
under MC-12.1, MC-12.3, MC-12.4 and MC-12.7.

Report the pair `(boot_media_id, machine_id)`. Read the stable marker
and optional label such as `Transcend` from the actual boot medium.
Effector still chooses the current computer's ID and hostname. Show
both names. Names can change or repeat. Agree a versioned heartbeat
contract and transition with the server, including how the machine
component maps to `agent_id` and how to handle an unavailable marker.
Preserve authenticated endpoint targeting. Neither the marker nor
the label conveys authority.

**Baseline.** With slot `50f23658d896`, loader `cf3e6caee8` and a local
fixture using synthetic state, two USB boots on x86 QEMU/KVM (4 CPUs,
1536 MiB) kept the ID and hostname. With 2048 MiB both changed. This
change is intended. The CPU model and rounded RAM used in
`effector/src/config.rs::print` can match on different PCs. Require
independent evidence before restoring an earlier machine's identity.

**Acceptance.** Test A → B → A with one stick, including identical
CPU/RAM, a renamed host and a queued operation for offline A. Show
one medium with separate computer records. B must never inherit A's
commands, authorizations, journal, telemetry or update state. A may
recover its own history only on a reliable match. Isolate uncertain
registrations. Check slot changes, two equally labelled sticks, a
cloned marker, an unmarked medium and a separate installed system.
Return the task number and results to LNK and the server team.

### The agent sets the clock from the pinned server's time (KRN, 2026-11-17, for 801's S5)

- **Why.** The maintainer chose (2026-11-17) that the agent sets the device's clock from the server's date, rather than a `timed` line in the default policy. 801-EFF-0027 judges commands by the server's time, but the device's clock stays wrong for the updater's expiry checks, other servers' certificates, NTS and the logs.
- **What KRN gives:** [801-KRN-0255](801-KRN-0255-the-agent-may-set-the-clock.md), `rtc` with `mind::rtc::BADGE_SET` in the agent's slot 2 (`rtc.wit` 1.3 `set`). Reading the clock through it is as before.
- **What is asked:**
  1. From the `Date` of an answer of the pinned server (the one `clock_from` reads), set the clock with `rtc`'s `set` when the device's clock is more than five minutes off it. Within five minutes, leave it to `timed` or the user.
  2. Never before the build's commit time (`MIND_SOURCE_TIME`, as `timed`'s floor), never past 2099; a `Date` outside them is not used.
  3. Log each set once, with the time before and after: for example `EFFECTOR: THE CLOCK SET FROM THE SERVER'S TIME: <before> -> <after>`.
  4. After a set, the offset of 801-EFF-0027 starts again from the next answer, so the commands' terms stay right across it.
  5. Tests: a host test of the rule (the threshold, the floor, 2099); the `effector` suite with the guest's clock 3 h ahead and at 2000-01-01, the clock read back within a few seconds of the fixture's after the first answer, and the log line.
- **What it trusts.** The server, or whoever holds its pinned key, can move the clock forward without limit and back to the floor ([clocks.md](../docs/profile/clocks.md), "The Effector server's time"): a memory domain's term in mode `forget` can then pass. If EFF wants the owner to be able to switch it off, a policy line (for example `clock keep`) would do; KRN does not ask for one.
- **Docs.** `docs/effector/README.md`'s table of the session's grants can then say `rtc` with the setting badge, and what the agent does with it.

### Heartbeat request taken by EFF (2026-12-08)

KRN's November 17 request, its DEXP evidence and the independent-scheduling acceptance criteria are recorded in [801-EFF-0039](801-EFF-0039-heartbeat-during-blocking-transfers.md). It is not satisfied by EFF-0037's local liveness refresh; KRN/NET dependencies are requested in their tracks' files.

### Trial journal request taken by EFF (2026-12-08)

The November 19 request and rounds 149/200's evidence are recorded in [801-EFF-0038](../issues-done/801-EFF-0038-trial-journal-stays-read-only.done). Corrected source passed native x86/aarch64 rollback with the unchanged-state check intact; full candidate gate/landing remains pending.

### The Effector services' state on a live boot: taken (2026-12-12)

KRN's request of 2026-12-12 for 205-KRN-0353 is [205-EFF-0042](205-EFF-0042-the-effector-services-state-on-a-live-boot.md).

## Keep update admission time across staging and reboot (MOB, 2026-12-13)

For [751-EFF-0023](751-EFF-0023-the-agent-installs-a-developers-release.md),
[801-EFF-0039](801-EFF-0039-heartbeat-during-blocking-transfers.md) and
[205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), MC-12.1, MC-12.3.
On Ryzen the agent admitted update_agent at 07:52:01 UTC, 5 s into a 40 s
queue TTL. Transfer and staging took about 370 s, inside the 2700 s operation
timeout. The new boot confirmed version 202612130732 in B on disk at 14.529 s,
and Effector logged the confirmation at 18.655 s. The server received
`expired / command_expired`. Do not retry the installation from that result.

At e1dca7872, effector/src/main.rs checks runnable before act, then samples
time again for receive_with. update_agent records Pending.received_unix
after staging. Reconciliation uses that late timestamp, so session.rs
can replace a confirmed result with Expired. On the production Session,
a fake clock with expiry 1040 admitted at 1005 yields Expired for
receive_with(1375, Completed) and Completed for receive_with(1005, Completed).
The 24 host tests plus this local reproducer passed.

Please retain one admission timestamp for synchronous work and durable
pending updates. Test slow success, failure, replay after reboot and a
command already expired on entry. Keep queue expiry at admission, execution
timeouts, clock checks, durable result ordering and deduplication intact.

A second instance on MacBook Pro with the same package also returned
command_expired. MIND/BOOT1 had confirmed A at 13.364 s after start,
and the agent logged the confirmed version at 25.032 s. The separate
[store quota report](351-UPD-0061-the-running-release-kept-after-a-quota-refusal.md)
did not occur on Ryzen.

**Follow-up, MOB 2026-12-14.** [Boot 153](../issues-audit/2026-12-14-ryzen-hardware-audit.md#boot-153-and-the-three-trial-changes) reproduced the false expiry. EFF candidate `446f439f0` passed the short-queue QEMU check. Verify a new installation started by the corrected agent. No old record was rewritten.

## Live reboot result after a ring transfer (MOB, 2026-12-13)

**EFF, 2026-12-16:** the server's typed `reboot` with a verified return (its task 114) is [750-EFF-0044](750-EFF-0044-the-native-reboot-of-contract-1-6.md): the old boot ID is acknowledged before the restart, and the operation completes on a new one.

For [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md),
[750-EFF-0010](750-EFF-0010-reboot.md) and 205-EFF-0042, MC-6.7,
MC-12.1 and MC-12.3. The existing allowed exec command `reboot`
on A733 Live returned to SD Ubuntu, but its server operation expired
without acknowledgement. See [trial 15](../docs/boards/orangepi4pro-a733-bringup.md#trial-15-with-the-long-running-effector-allowance)
for timings. Health and a complete ring transfer immediately preceded
the request. No other operation was active. Trials 13 and 14 used the
same binaries and returned completed. The network allowance differed.

Please reproduce under a controlled delayed or lost final answer.
Trace gateway admission, journal state, transmission, server receipt,
acknowledgement and the ten-second gateway restart timer separately.
Keep authorization and replay protection. Check that an ambiguous
timeout does not trigger a second reboot. A Live restart into another
OS cannot recover a volatile journal or prove server receipt. Report
the missing observation explicitly. Please map this to an EFF task.

**Separate reproduction on Ryzen, 2026-12-14.** [Boot 150](../issues-audit/2026-12-14-ryzen-hardware-audit.md#return-to-ubuntu-and-the-missing-acknowledgement)
ran confirmed slot B, x86_64 with a persistent journal. The last operation
before reboot was health. At 1317.852 s the agent logged completion with
no journal error. The gateway restarted the machine at 1327.813 s.
The stop heartbeat was accepted. No corresponding command ACK line
was observed. The server timed out after 45 s and Ubuntu returned.
Please include this case in the trace and distinguish the stop heartbeat
from command delivery. No second request was sent.

**Reboot follow-up, MOB 2026-12-14.** [Boot 153](../issues-audit/2026-12-14-ryzen-hardware-audit.md#boot-153-and-the-three-trial-changes) included `924139282` for [750-EFF-0010](750-EFF-0010-reboot.md). The network ACK was accepted before the shutdown heartbeat and 9.67 s before init asked for a restart. The machine returned to Ubuntu. A733 Live and repeated delivery across two MIND boots remain separate cases.

## POCO C40 check-only update discovery (MOB, 2026-12-15)

**Taken by EFF, 2026-12-16:** [750-EFF-0045](750-EFF-0045-check-only-update-discovery.md), whose work is MOB's own 100005-MOB-0055 (12-15), reviewed by EFF.

For [750-EFF-0009](750-EFF-0009-system-update.md), [750-UPD-0020](750-UPD-0020-the-gateways-client-of-the-updater.md) and MOB-0048 on the POCO C40, MC-7.5 and MC-12.3. At 91ebb8029 the gateway's `Request::UpdateCheck` calls `not_yet` even with `update check`. The session's signed `update_agent` bundle path is separate. The POCO Live bench starts both services, and the token-free QEMU peer received a heartbeat and ring log. These do not show update discovery.

Please cover a check-only request through the gateway and agree the trigger and report with UPD and APP. Use the installed owner's channel and keys. No version, channel or signing root supplied by the peer may replace them. Distinguish an absent channel, an unreachable channel, no newer version and a verified offer. Show the list locally. Neither a check, a timeout nor a server request authorizes download or installation. Both need the user's explicit local confirmation for that release. Test no payload transfer on check, denial and restart, and no activation in Live. Please point MOB to the owner and regression suite.

## POCO C40 update heartbeat while receiving and staging (MOB, 2026-12-15)

**EFF, 2026-12-16:** owned by [801-EFF-0039](801-EFF-0039-heartbeat-during-blocking-transfers.md), whose blockers 801-KRN-0333 and 801-NET-0110 are done; EFF takes it after 750-EFF-0044. The startup lookup before the first heartbeat (12-16) is measured there.

For 100005-MOB-0048 and the removable trial 100005-MOB-0061, see also
[750-EFF-0009](750-EFF-0009-system-update.md). A physical AArch64 handset
on the restricted USB network accepted a release operation on slot A.
The server showed the endpoint offline while the operation remained running.
During the missing heartbeats, frames to the phone continued from 1,173
to 27,375 with no malformed, denied or overflow frames at the bench relay.
The same session had returned a signed offer and a verified ring beforehand.

Please keep reporting real progress and liveness during synchronous
download, commit and staging, including a slow card. The session loop
in effector/src/main.rs currently waits in update_agent. Preserve the
single operation, redelivery and journal semantics, the authenticated
channel, the resource limits, and the final stopping heartbeat. Verify
with a slow transfer, a stall, a commit failure and a successful restart.
Do not mark a disconnected device online by extending the server timeout.
This is separate from the queue admission timestamp fix in 446f439f0.

**Local USB follow-up (MOB, 2026-12-16, 100005-MOB-0072).** On the
POCO, the directory source was supplied locally. Slot A release 21 had
DHCP by 12:59:03 UTC and no HTTPS frames until just before the automatic
restart at 13:03:46 UTC. Trial B release 25 got its heartbeat accepted
at uptime 12.501 s and disk confirmation at 14.356 s. Then the relay
counts stayed at 43 sent by the phone and 45 received for about 50 s.
The phone kept drawing the desktop. Keeping the release in the store
finished at 62.718 s. The server temporarily listed a disconnected
endpoint. Please include both cases in the heartbeat task. The first
path worth tracing is the synchronous lookup before the session loop
in effector/src/main.rs via effector_gw's update_state and update::status.
Measure the wait in both clients before attributing the entire gap to
it. A busy updater must not cause a false acceptance or the loss of a
pending trial or fallback report.

## Single-use LAN operations on the network Effector agent (2026-12-16)

**Taken by EFF, 2026-12-16:** [750-EFF-0046](750-EFF-0046-single-use-lan-operations.md); the grants it needs are asked of `NET` (and `KRN` for `init`), and the wire was answered in `HUMAN/` on `internal-dev-messages`.

Requested by the maintainer through the Effector server project, following
MOB's `EFF/2026-12-16T1528Z-MOB-direct-v1-in-minds-effector-agent.md`.
Please assign an EFF task under [750](750-effector-agent.md) and coordinate
the listener, network grant and TLS requirements with their owners.
The server-side reference is sst-test-deploy task 115, `docs/direct-lan.md`
and `build/direct_lan.py`. The goal is one client for Linux, Windows and
native MIND. The serial link remains independent.

- Require explicit local owner policy and an active private interface.
  Advertise `direct` only when ready over HTTPS. No persistent listener.
- Parse the admitted `direct_v1` command, including `operation`, `direct`
  and `new_hostport`, within native poll limits. Preserve the owner's
  restrictions on commands, readable volumes and writable data paths.
- Accept one TLS 1.3 connection for that operation from the selected
  on-link peer. Verify the certificate pin at the client, the one-time
  proof at the agent and current admission at the server. Recheck every
  three seconds and before publishing a file. A released reservation,
  policy change, loss of authority or 20 s without a valid request closes
  access and revokes any temporary network grant.
- Test the same client for an admitted exec and a 100 MiB round trip with
  equal SHA-256. Include wrong source, pin and proof, replay, expiry and
  revocation. Check the final ACK and that file bytes stay off the server.
  Report the native build, owner setup and evidence from QEMU and hardware
  separately. Existing installations must continue to use the regular path.

## Panelgrid bench controls

**Taken by EFF, 2026-12-17:** [100005-EFF-0049](100005-EFF-0049-panelgrids-controls-through-effector.md): the server's `exec_v1` of `panelgrid <line>`, handed through `effector.wit` 2.4's bench lines under `bench on`.

For [100005-MOB-0078](100005-MOB-0078-panelgrid-tool.md), requested by the maintainer on 2026-12-16.
Please identify a suitable existing authorised operation or number the
work for a bounded panelgrid session. Limit control to selecting an output,
showing a validated pattern, holding, advancing, playing a sequence,
reporting frame status and stopping. Support a frame acknowledgement and
idempotent retries. No arbitrary shell commands, photo transfer or persistent
settings changes. MOB supplies local commands and measurement checks.

## POCO operation journal after cable staging

**Taken by EFF, 2026-12-16:** [801-EFF-0048](801-EFF-0048-health-says-the-journal-cannot-be-written.md): the health check answered in that mode too, naming the failing step.

For [100005-MOB-0077](100005-MOB-0077-panel-grid.md), 2026-12-16.
See [801-EFF-0032](801-EFF-0032-a-failed-journal-or-audit-write-never-stops-the-command-path.md).
The enrolled handset returned to the desktop after direct staging. The
USB relay carried DHCP and HTTPS. The server reported online, idle and
operations ready, yet two ring log requests at 20:12–20:13 UTC failed
with exit code 1 and error `journal`. No command result or log followed.
Please assess exposing the degraded state and the failing step through
existing health reporting so a bench can distinguish connectivity from
durable command admission. Preserve command replay protection and avoid
recording or transferring sensitive journal contents. MOB will check
the local update and storage paths independently.

## POCO boot identity on long-lived agents (MOB, 2026-12-23)

Please review the exact ring request marker for
[100005-MOB-0087](100005-MOB-0087-poco-ring-identity.md). The maintainer
delegated this single blocker. The operation still needs the normal
gateway and an authorized log source. No policy or wire change.

## POCO cable priority after Wi-Fi, requested by MOB on 2026-12-25

Please review the delegated integration for
[100005-MOB-0088](100005-MOB-0088-poco-link-return.md) at the request
boundary in the native agent and its separate heartbeat worker. The
server and the network grant stay unchanged. Message c6b4f5cc8 records
the observation on B135.

## POCO degraded journal, 2026-12-25

Please review [100005-MOB-0089](100005-MOB-0089-poco-journal.md) and
the difference between native reboot and exec reboot when the journal
fails, reported in 7cdaa17a4. On A142 health identified the open of
`journal.new` in a failed rewrite (06163d102). Please confirm the expected policy and ACK semantics of native
recovery before changing admission.

## POCO ACK transport phase, 2026-12-25

B137 reported three generic ACK POST transport failures before
acceptance of one ring. MOB takes the limited diagnostics for
[100005-MOB-0090](100005-MOB-0090-poco-ack-phase.md) as a blocker
under the owner's delegation. Please review the phase and cause
labels. No longer timeout, admission change or new retry.
## The mark at the end of the `effector` suite, read from a log that has fallen silent (APP, 2026-12-25)

**Seen:** "x86: network, TLS and Effector" at `e64080c8e` (APP's branch, on `main` of round 260; it changes nothing in `effector`,
`effector_gw`, `compositor`, the kernel or `vfs_server`), acc-1, QEMU 4 CPUs without KVM, 2739 s. Every check before it passed. The
suite's last one, a server with another certificate, ended with
`AssertionError: [… '[  867.601] … REMOTE MARK Effector: Unconnected', '[  868.632] … REMOTE MARK Effector: Changing']`.
The agent had been started again at about 890 s, and `tls` had refused the server four times by 902 s.

**Why** (read in the code, and computed from the log's times; not reproduced on purpose):

- The compositor writes 24 lines about the remote marks at once and then one a minute (`Budget` in `compositor/src/second.rs`,
  213-KRN-0278). A line held back is never written later: the next one only says how many are missing.
- In this run the mark had changed 38 times by 868.632 s. Counted by that rule, this was the last line left: the next would have come
  after about 900 s. The change to `Unconnected` at about 893 s was not written, and nothing changed after it.
- One restart of `effector_gw` more (its audit line after `vfs_server`'s restart answered `Malformed`, the branch the suite allows
  for) and a slower machine are enough for it.

**Asked:** that the check looks at the mark itself, not at the log: its grey in a screenshot, or the state `effector_gw` tells. APP
has not changed the check, nor the budget, which is KRN's.

## POCO rewrite recovery, 2026-12-26

Please review [100005-MOB-0092](100005-MOB-0092-poco-journal-recovery.md)
on the delegated MOB branch. Limit recovery to a failed open before
replacement on the same service instance, verify both histories and
retain the existing ACK rules for degraded operation.

## The test server's bundle limit, 64 MiB, below the updater's 256 MiB (UPD, 2026-12-30)

- **What happened.** Landing gate r262 stopped at `x86: a release that loses the server, rolled back`: `EffectorFixture.publish` refused release 6 (`BUNDLE_LIMIT`, 64 MiB, in `tests/effector_server.py`). With APP's `write` in it (7 878 648 bytes) the x86 boot volume of the candidate `aed78a04e25d` came to 71 088 230 bytes.
- **The device takes more.** `BUNDLE_MAX` in `updater/src/main.rs` is 256 MiB. `PACKAGE_MAX` in `effector/src/wire.rs`, 64 MiB, is for application packages, not for a release.
- **Asked:**
  - `BUNDLE_LIMIT` at the updater's 256 MiB, and the two suites that publish a release (`rollback`, `effector-update`) passed with it;
  - what the real server accepts as the file of an `update_agent`, written in `docs/effector/protocol.md`, which says today only that the fixture's limits are no claims about it. If the server's limit is below 256 MiB, a release above it cannot be delivered, and `UPD` needs to know that number.
- **Who waits:** APP's `write` (`claude/wizardly-franklin-kec1a9`), returned from round 262 for this alone.

## POCO reboot result during a persistent journal failure (MOB, 2026-12-30)

For [100005-MOB-0079](100005-MOB-0079-poco-card-recovery.md) and
[801-EFF-0032](801-EFF-0032-a-failed-journal-or-audit-write-never-stops-the-command-path.md).
The [A152 run](../docs/boards/poco-c40-usb-relay.md#journal-failure-on-a152-2026-12-30)
distinguishes two paths. With reboot enabled and health reporting
`RECOVERY/Io`, native reboot failed with `journal`. The restricted
`exec_v1` reboot was acknowledged as completed but the original boot
ID and Windows arrival time remained. The heartbeat alone did not
establish a restart.

Please cover both paths with a persistent VFS read failure in the
Effector suite. Keep the policy check, one-shot admission and journal
protections. Distinguish admission from an observed restart. State
precisely which request the degraded health line permits and which
step failed when recovery returns Io. Do not disclose journal contents.

Update from MOB after reading the card. The [boot log](../docs/boards/poco-c40-recovery.md#boot-203-in-the-reader)
shows the later refusal by init. Please review the delegated changes in
[0092](100005-MOB-0092-poco-journal-recovery.md), in particular exact
ACK matching, zero-delay lifecycle handling and the single in-memory
recovery admission. The delayed exec ACK remains a scheduling receipt.

## POCO boot 206 second failure, 2026-12-30

Review the separate retry206 extension of [MOB-0092](100005-MOB-0092-poco-journal-recovery.md)
after the [offline inspection](../docs/boards/poco-c40-cmd25.md).
Check the live file size after an error, the second quiet interval,
unchanged history and ACKs, the fresh flush through the existing empty
file, and the one-attempt limit. This adds no general WriteNew retry.

## Keep a removable profile recognizable on another PC (LNK, 2027-01-01)

For [352-KRN-0495](352-KRN-0495-one-stick-live-start.md) the maintainer
wants to recognize a USB stick by its configured name when booting
different machines. With 750-EFF-0017, `machine` in `effector/src/main.rs`
can replace both the ID and the configured hostname after a CPU/RAM
change. Please support a stable, opt-in removable media label in the
agent inventory, separate from the host identity. Keep the per-machine
ID, journal isolation, policy, and the owner's ability to rename a PC.
Check two launches on the same VM, another VM with a different machine
print and an independently booted installed system. The latter should
inherit no label, credentials, ID or outstanding work from the stick.

Observed with the 50f23658d896 slot, the cf3e6caee8 outer loader and a
local test server with synthetic state. A second USB boot on the same
QEMU/KVM VM (4 CPUs, 1536 MiB) kept the configured label and ID. A third
boot with 2048 MiB reported a different ID and hostname. The new label
should be a display-only attribute, never an authorization selector.
