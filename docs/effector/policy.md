# The Effector agent's policy

**Version:** 1 (2026-10-21) · **Task:** [750-EFF-0003](../../issues-done/750-EFF-0003-interface-and-policy.done) · **Code:** `libmind/src/effector/policy.rs` (`mind::effector::policy`, which `effector_gw` and `init` both use since 750-KRN-0121), tested by `tests/effector_policy_host.rs` · **Constitution:** MC-3.8, MC-3.11, MC-7.5, MC-10.7

The policy says what the Effector server may make this machine do. The owner writes it; the server never can.

- **Where it is:** `data/effector/policy`, written with the shell's `effector policy` command ([801-APP-0140](../../issues-done/801-APP-0140-effector-policy-in-the-shell.done), part of [750-APP-0093](../../issues/750-APP-0093-the-shells-effector-command.md)):
  - `effector policy` shows the file and whether it parses;
  - `effector policy allow <line>` adds a rule, or puts it in place of the rule with its key (`update`, `reboot`, …; for `service`, `package-key`, `collect` and `log` the key and its name or root), after the owner agrees at the console;
  - `effector policy deny <line>` takes out the rule with that key at once;
  - the whole new file must parse with this grammar before it is written, so an edit never leaves a refused policy; it is written as `policy.new`, read back, and given the name while the old one waits as `policy.old`; the shell finishes or undoes an edit a restart cut, at its next start;
  - then the shell asks the gateway to read it at once (`reload-policy` through its owner client in `SLOT_EFFECTOR`, 801-KRN-0246) and shows the rules' count it read; with no mode on the gateway does not run, and reads the file when it starts.
- **POCO C40 key menu** ([100005-MOB-0062](../../issues/100005-MOB-0062-poco-key-menu.md)). With a valid active policy the owner can select `Allow Effector reboot` or `Deny Effector reboot`, tap Power, then hold Power for two seconds and release. This changes the reboot rule through the same writer and gateway reload path. Neither selection restarts the phone. The menu consumes console input events. A cable carrying `link` can supply such input on a configuration that runs it. The POCO USB Ethernet relay does not provide `link`.
- **Who reads it:** the gateway `effector_gw`, when it starts and when the owner asks (`reload-policy` in [`idl/effector.wit`](../../idl/effector.wit)), never on the server's request.
- **What is not named is denied.** An empty policy, a missing one or one that does not parse allows nothing.

## Form

- At most 4096 bytes and 64 rules, UTF-8, lines at most 200 bytes, ended by LF or CRLF.
- `#` starts a comment line; blank lines are skipped. Words are separated by spaces or tabs.
- The first line that is not a comment is `effector-policy 1`.
- **The whole file or nothing.** A line the gateway does not understand refuses the whole policy, and the refusal names the line. An unknown key is never skipped: a key from a newer version could narrow what the owner meant.

## Rules

| Rule | Allows | Bounds |
|---|---|---|
| `agent on` \| `off` | Anything at all; `off` (the default) denies every request. The agent runs only in the development or maintenance mode anyway ([750-EFF-0013](../../issues/750-EFF-0013-development-and-maintenance-modes.md)); this key goes in the grammar's next version | once |
| `service <name> <action>[,<action>…]` | `start`, `stop` or `restart` of that boot service | 16 services; never `init`, `shell`, `effector`, `effector_gw` |
| `log ring` \| `log boot` | The system log (`ring`) or the last boot's log on `log:` (`boot`) leaving the machine | each once |
| `collect <root>` | Files under `<root>` leaving the machine | 8 roots; `data/…/` or `log:` (`log:/…/`); never under `data/effector/` or `data/apps/` |
| `deliver <root>` | Files arriving under `<root>` | once; under `data/`, not `data/` itself, never a protected tree |
| `packages on` \| `off` | Installing, updating and removing signed applications | once |
| `package-key <name>` \| `* <key>` | Trusting an Ed25519 public key (64 hex digits) for that application's packages, or for every name | 8 keys; `packages on` and a key are both needed |
| `update off` \| `check` \| `fetch` \| `apply` | The furthest step the updater may take; each includes the ones before | once |
| `reboot on` \| `off` | Restarting the machine | once |
| `screen on` \| `off` | Capturing the screen | once |
| `direct on` \| `off` | Offering single-use LAN operations (direct_v1, 750-EFF-0046); the files and commands they carry are still asked one by one | once |
| `direct-session N` \| `off` | LAN sessions of at most N minutes (1 to 720) beside `direct on` (direct_session_v1, 750-EFF-0050): one admission, then many `exec`, `put` and `get`, each still asked one by one and audited under the session | once |
| `bench on` \| `off` | Handing a bench program (panelgrid) the server's `panelgrid <line>` command lines (100005-EFF-0049) | once |
| `test <grant>[,<grant>…]` \| `test none` | Running `msh` test scripts in the test account (501) with at most those `requires:` grants | once; never `firmware`, `authority`, `tls`, `ssh` |
| `max-bytes <n>` | The largest file, log, screen or package to move, in bytes | once; 1 to 1073741824; default 16777216 |

Names of services and applications are lower-case letters, digits, `_` and `-`. Paths are written as the Effector server writes them: `data/…` and `log:/…`.

## Paths

A root ends with `/`, and a path is under it only if the root is a whole directory name in it: `collect data/reports/` allows `data/reports/a.txt` and `data/reports/x/b.txt`, not `data/reportsx/a.txt`.

- A path with an empty, `.` or `..` part, a `\`, a control character or a space is refused.
- `data/effector/` (the agent's files), `data/apps/` (installed applications) and `system/` (private directories) never leave the machine and are never written by a delivery, whatever the roots say.
- `collect data/` is allowed and allows all of `data/` except those trees.

## An example

```
effector-policy 1
# The fleet may restart the monitor, read the log and reports, and drop files into inbox/.
agent on
service sysmon restart
log ring
collect data/reports/
collect log:
deliver data/inbox/
update check
max-bytes 1048576
```

Packages, the screen, reboots and test scripts stay denied here, because they are not named.
