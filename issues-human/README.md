# issues-human/ — tasks only a person can do

**Last changed:** 2026-12-21 (section 26 added; sections 22 to 25 added and every section checked on 2026-12-19).

Things the agents working on this repository cannot do: repository settings on GitHub (agents have no admin access), legal decisions, and coordination between agent sessions. Mark an item done by ticking it and noting the date; delete the file section when it no longer matters.

## The state on 2026-12-19, and the order to take them in

The kernel session checked every section against the repository, GitHub and Effector on 2026-12-19. The sections keep their numbers, because issues cite them.

**Now: what unblocks agents' work.**

1. **[§22](#22-two-more-gate-machines): two more gate machines.** Ubuntu Server 24.04 LTS, then the steps there.
2. **[§23](#23-is-i9_f7bb-the-i9-gate-machine): is the new agent `I9_f7bb…` the i9?** One answer, and the gate gets its lane back.
3. **[§25](#25-pcu-the-packages-its-x86-builds-need): one command on PCU** (Java and the other packages), so that PCU builds x86 for the gate.
3a. **[§24](#24-un-f9bs-effector-agent-offline-since-2026-12-17): UN-F9B's agent, offline since 2026-12-17.** DRV's touch-screen run (100006-KRN-0417) waits for it.
4. **[§20](#20-mind-core-in-a-tab-on-github-pages): the WebAssembly page.** Either the Pages switch, or your own server, which takes the same files (the section's last paragraph). The track is `PRT`, task 215.
5. **[§21](#21-orange-pi-4-pro-early-boot-observation): a UART adapter on the Orange Pi 4 Pro**, if its early boot trace is wanted now.

**Decisions** (no hardware):

6. [§17](#17-the-ijgs-terms-for-the-jpeg-codes-two-rewrites-a-legal-question): the IJG's terms.
6a. [§26](#26-patent-pools-for-h264-h265-and-aac-may-mind-core-ship-them-and-in-what-form-a-legal-question): the patent pools for H.264, H.265 and AAC. The player's AAC files wait on it ([268](../issues/268-an-audio-player.md)); the recorder stays on Motion JPEG and PCM.
7. [§11](#11-iain-m-bankss-names-in-the-projects-identity): the Culture's names.
8. [§9](#9-the-constitution-and-rfc-001-changes-the-critique-proposes): the Constitution's editorial changes.
9. [§19](#19-the-ryzens-mind-core-boot-drive-refused-writes-twice-a-medium-error-replace-it): close it, or replace the drive.
10. [§12](#12-a-pinephone-to-test-on): is the PinePhone still wanted?
11. [§2](#2-repository-description-and-topics): the topics.

**When hardware is at hand:**
- §4: a Mac.
- §5: the Intel PC and its SSD.
- §8: the RP2040 board.
- §10: the test rig.
- §13: network boot off.
- §14: the bench's power device.
- §15: the release server.
- §16: the block store on the sticks.
- §18: the Hub.
- §7: Effector's test server.

**Done:** §1 (seen on 2026-12-19) and §6. §3 is advised against for now.

## 1. Enable private vulnerability reporting

`SECURITY.md` tells reporters to use **Security → Report a vulnerability**; that button exists only when the feature is on.

- [x] Repository → **Settings** → **Security** (Code security) → **Private vulnerability reporting** → **Enable**. On, as GitHub's API showed on 2026-12-19.

## 2. Repository description and topics

Makes the project findable on GitHub.

- [ ] Repository main page → gear icon next to **About**:
  - Description: `MIND Core: capability microkernel in Rust for x86-64 UEFI, with ring-3 drivers and services`
  - Topics: `rust`, `microkernel`, `operating-system`, `osdev`, `uefi`, `x86-64`, `capabilities`
  - Keep "Releases" and "Packages" unticked until there is a release.

The repository keeps its name (`gcu_undocumented_func`); the `repository` field of every `Cargo.toml` already points to it.

**2026-12-19:** the description is now yours, "Base core for mind substrate". The topics are still empty: add them if you want the project found by them.

## 3. Optional: protect `main`

CI (`.github/workflows/ci.yml`) runs on every push. To stop a red build from reaching `main`:

- [ ] **Settings** → **Rules** → **Rulesets** → new branch ruleset for `main`: require status checks `build` and the `QEMU (...)` jobs; block force pushes.

Note: agents currently update `main` by fast-forward pushes after CI is green on their branch; with required checks they keep working the same way, because the checked commit is the one pushed.

**Advised against for now (2026-12-19).**
- **Why.** Since 2026-12-09 the gate of record runs on Effector's machines (AGENTS.md, section 4), not on GitHub. GitHub's CI on `main` has not finished a run since 2026-11-04: each push's run waits for runners and is cancelled by the next push. Some branch runs finish part of their jobs.
- **What would happen.** A ruleset that required its checks would stop every push to `main`, the integrator's included.
- **What still holds.** Blocking force pushes alone is safe.

## 4. A Mac with Apple Silicon to test on

The Apple Silicon track `APL` ([TRACKS.md](../TRACKS.md)) needs a person with an Apple Silicon Mac: nothing in this repository has run on one, and the agents have none. An M1 first; an M2, M3 or later is welcome too.

- [ ] **The virtual machine** (main task [600](../issues/600-apple-silicon-mac-vm-host.md)): follow [docs/apple-silicon.md](../docs/apple-silicon.md) ([Russian](../docs/apple-silicon_RU.md)) on the Mac and send back the terminal output, the Mac's model and chip, `sw_vers` and `qemu-system-aarch64 --version` (tasks [600-APL-0011](../issues/600-APL-0011-first-run-on-a-mac.md) and [600-APL-0012](../issues/600-APL-0012-aarch64-suites-on-a-mac.md)). Nothing but Homebrew's packages and rustup needs to be installed on the Mac.
- [ ] **Natively** (main task [210](../issues/210-apple-silicon-native.md)), later: a Mac that may get m1n1 and U-Boot through the Asahi installer, which means lowering, once and in recoveryOS, the boot security of the boot entry it adds (a spare Mac is best); and, for the console, a way to reach its UART over USB-C: a second Apple Silicon Mac with Asahi's `macvdmtool`, or a serial adapter made for it (task [210-APL-0006](../issues/210-APL-0006-samsung-style-uart-console.md)).

## 5. An Intel PC and a SATA SSD for the first real x86 boot

Main task [211](../issues/211-intel-pc-from-a-sata-ssd.md): the maintainer has a Samsung 860 PRO and an Intel PC. Nothing in the profile has run on a physical x86 machine yet.

- [ ] Write the image to the SSD as 211 says (a USB-SATA enclosure or adapter for now), boot the PC from it on its first SATA port, and send back what task [211-PRT-0004](../issues/211-PRT-0004-first-run-on-an-intel-pc.md) asks for: the machine, the firmware settings, a photo of the screen, and the serial output if the board has COM1.
- [ ] After the first boot works: try Secure Boot with the project's own keys, as [docs/update/secure-boot.md](../docs/update/secure-boot.md) describes (on a machine you can restore: it removes the vendor's keys). Send back the firmware's menus, whether the signed disk boots and the unsigned one is refused, and what had to differ from the steps (task [351-UPD-0012](../issues/351-UPD-0012-secure-boot-with-our-own-keys.md)).

## 6. The training data behind the English dictation model

**Done (2026-10-08).** Every decision below is taken; the section stays for its record.

Main task [250](../issues/250-voice-dictation.md) (voice V3) chose models measured on the same sentences:

- **Russian:** alphacep's `vosk-model-ru` 0.54. Its weights are under Apache-2.0, and its training data is not published.
- **English:** the k2-fsa Zipformer GigaSpeech 2023-12-12. It runs on the same engine as the Russian model.
  - Its weights are under Apache-2.0.
  - It was trained on GigaSpeech, whose audio SpeechColab licenses for non-commercial research and education only. SpeechColab does not own the audio's copyright.

Whether such terms reach weights trained on the data is a legal question, and the agents do not decide it. MIND Core is MIT OR Apache-2.0, and the model would ship on its boot disk.

- [x] Decide whether MIND Core may ship the GigaSpeech Zipformer. **Decided by the maintainer, 2026-10-08:** any free model may be used and shipped, including models whose terms allow only non-commercial use. Each model's licence and terms are recorded with it in `models/manifest.toml` and travel with it ([251](../issues/251-model-cache-and-model-disk.md)).
- [x] If not, choose one of the alternatives in 250. Not needed; English keeps the GigaSpeech Zipformer as its compact model, and Parakeet TDT 0.6B v3 (CC BY 4.0) is its quality model.
- [x] Optionally, the same question for the Russian model, whose training data is unknown. Covered by the same decision.

## 7. An Effector server for MIND Core

Main task [750](../issues/750-effector-agent.md): MIND Core gets an agent for the maintainer's Effector fleet server. In the external `sst-test-deploy` project, `issues-done/81-mindcore-server-platform-boundary.task.md.done` records only the prepared local platform/configuration/path boundary; it has not been deployed. Active `issues/81-mindcore-01-agent-and-live-acceptance.task.md` covers deployment and real-agent checks. Signed-package metadata/non-shell entry points remain open in `issues/81-mindcore-02-package-metadata.task.md` and [750-EFF-0008](../issues/750-EFF-0008-application-packages.md). The historical external task 75 now concerns unrelated console work.

- [x] Decide whether the subset of the Effector agent protocol that MIND Core implements may be published in this public repository, as task [750-EFF-0001](../issues/750-EFF-0001-protocol-contract.md) proposes. The subset is the routes, fields and actions the agent uses, without the server's internal weaknesses. **Decided by the maintainer, 2026-10-09:** yes, it may be published; supporting MIND Core is a requirement on the server.
- [ ] For task [750-EFF-0012](../issues/750-EFF-0012-run-against-the-effector-server.md), provide a test Effector server the QEMU host can reach. Name its exact build and the contract reviewed against it; the run needs the deployed platform boundary from external task 81 and the signed-package metadata/non-shell entry points of 81-02 for its package checks. Task 81-01 records the remaining release and live-agent acceptance. Give the session its HTTPS address, its certificate pin verified through the owner's trust channel, a native AgentToken for the test machines and an operator account. Keep credentials out of the repository; an operator API key cannot replace AgentToken.
- [ ] Say whether MIND Core endpoints may be registered on that server, and under which tag, so that they do not mix with the production terminals.

**2026-12-19.** MIND Core machines already work on your production Effector server:
- the `mind_…` agents in its endpoint list;
- the Ryzen's and the boards' Effector agents.

If that is the place you meant, say so and the second item is done. The first item, a test server for 750-EFF-0012's checks with its AgentToken, is still open.

## 8. A boot and health indicator on an RP2040 board

The maintainer has a USB board with an RP2040 and an RGB LED (2026-10-14). Plugged into a machine that runs MIND Core, it is to:
- show on its LED how far the boot has come and how healthy the system is;
- pass the system log on to its own serial pins, so that a second computer can read it on a machine whose screen is black or that has no COM1 (the Ryzen machine of [213](../issues/213-amd-ryzen-pc.md)).

This item is the board's firmware, built and tested on its own, against a script on a PC that plays MIND Core's part. MIND Core's own part is the agents' work afterwards (below).

### What the firmware does

- **USB:**
  - it enumerates as a standard CDC-ACM serial port at full speed, so that no driver beyond the class driver is needed, on MIND Core, Linux, Windows or macOS;
  - its product string is `MIND Core indicator`. MIND Core sends its log only to a device that says so, never to any serial port that happens to be plugged in;
  - for development, Raspberry Pi's RP2040 vendor ID with a product ID it grants (2E8A); a product ID of its own before others use it.
- **The protocol:** lines of UTF-8 text, LF-terminated, from the system to the board.
  - `@STATE <stage>`, where `<stage>` is `KERNEL`, `SERVICES <started>/<all>`, `READY`, `REBOOT` or `OFF`;
  - `@HEALTH OK|WARN|FAIL <reason>`;
  - `@BEAT <uptime ms>`, once a second;
  - any other line is a log line, as `log:bootNNNN.log` holds it.
  - The board sends nothing the system acts on; MIND Core reads nothing from it.
- **The LED:**

  | Colour | Meaning |
  | --- | --- |
  | Off | No power |
  | Dim blue | Powered, nobody talking to it (firmware, bootloader, the first second of the kernel, or another OS) |
  | Yellow | `KERNEL` or `SERVICES`, brighter as more services start |
  | Green | `READY` with `HEALTH OK` |
  | Orange | `HEALTH WARN` |
  | Red | `HEALTH FAIL` |
  | Magenta, blinking | No `@BEAT` for 3 s after one came: the system or its USB stack stopped |
  | White flash | `REBOOT` or `OFF` |

  The same meanings drawn from one table in the firmware, at a brightness that does not dazzle.
- **The serial pins:**
  - every line received goes out of UART0 TX (3.3 V, 115200 8N1);
  - the last 16 KiB are kept in RAM and sent again when its button is pressed, so that the start of a boot is not lost to a reader who plugged in late.
- **The build:**
  - its source in this repository, in a directory the maintainer names (for example `devices/rp2040-indicator/`);
  - built to a UF2 file to flash with BOOTSEL, by one documented command;
  - Rust (`rp2040-hal` or `embassy-rp`, `usb-device`, `usbd-serial`, PIO for a WS2812) or C with the Pico SDK and TinyUSB;
  - every third-party part in [THIRD_PARTY.md](../THIRD_PARTY.md).

### Done when

- [ ] The board's model, its LED (WS2812 on which pin, or three PWM pins) and the chosen language are named.
- [ ] The firmware builds from source by its documented command and flashes as UF2.
- [ ] A PC test script (`--port`) plays a boot:
  - `KERNEL`, `SERVICES 1/30` … `30/30`, `READY`, `HEALTH WARN`, `HEALTH FAIL`, `REBOOT`;
  - log lines;
  - then it stops its beats.
- [ ] Each of the script's states shows its colour. Magenta comes within 3 s after the beats stop.
- [ ] Every line reaches UART0, read by a USB-UART adapter on a second PC, and the button sends the kept 16 KiB again.
- [ ] A page in `docs/` gives the pins, the colours, the protocol and how to flash it, in English and Russian.

### Afterwards, MIND Core's part (agents' tasks, numbered when started)

- **The drivers track:** a CDC-ACM class driver with `usb_host`.
- **The kernel track:** a service that finds the indicator by its product string and sends it:
  - the kernel's lines kept since the boot, and the system log from its start;
  - `@STATE` from `init`'s start of the services;
  - `@HEALTH` from the failures `init` and `logd` see;
  - `@BEAT`.
- **What it cannot cover:** the board shows nothing of the bootloader or of the first second or so, before `usb_host` runs. A kernel panic shows as the beats stopping, not as text, since USB runs in ring 3.

## 9. The Constitution and RFC 001: changes the critique proposes

The critique of 2026-10-14 ([issues-critica-done/01](../issues-critica-done/01_constitution_and_docs_analysis.md)) proposes changes to the founding documents. An agent may not make them on its own: each needs a new edition in English and Russian, with its reason, the guarantees affected, the alternatives and a migration plan ([AGENTS.md](../AGENTS.md), section 1). The kernel session checked each against the texts. Tick what you accept, and the kernel session drafts the edition.

**Constitution 1.7, editorial (no guarantee changes):**

- [ ] **Clause identifiers in the headings.** Write `**MC-2.6.**` in place of `**2.6.**` in Articles 1–12, 114 headings in each language. The preamble already defines `MC-2.6` (line 31), and AGENTS.md cites clauses that way, but a search for `MC-2.6` does not find the clause today.
- [ ] **The links to `../const_discusstion_1.3/`.**
  - Appendix E (lines 483–486) links files that are not in the repository. Make them plain text, as Appendix A already is.
  - Appendix H (line 627) says Appendices A and E keep links; only E does.
- [ ] **Optional: Appendix B.1 and F.1.** B.1 names Untyped pools and retype as the initial model, and F.1 rejects "a physical memory allocator … in the kernel". The kernel keeps a frame pool with per-task quotas. B.1 already allows that if the profile says so (line 354), and 000-KRN-0105 makes the profile say so. A note in B.1 would only spare readers the search.

**Not an amendment.** The critique reads MC-3.6 (a revocation's observable completion) and MC-5.4 (long operations bounded, splittable or preemptible) as a conflict. They are not one:
- MC-3.6 does not ask for a revocation in one step, and MC-5.4 leaves the bound to the profile;
- MC-3.5 already asks for "the fate of operations in progress".

The gap is in the kernel and the profile, and [000-KRN-0104](../issues-done/000-KRN-0104-revocation-bounded-by-the-profile.done) takes it.

**RFC 001 0.5 (Marain; the `MRN` track is open, and the RFC goes through you):**

- [ ] **§11–12, `append`'s example.** It returns `result<_, log-error>`, which cannot say an outcome is unknown, while §7.5 requires that for external effects.
  - §16 and the review (§9, item 4) already plan `OutcomeUnknown` and an `operation_id` for M3–M4.
  - Either bring the example there now, or say in it that the local ring's append is decided before it returns.
- [ ] **§7.5, a counterparty that never answers.**
  - `Uncertain` records count against a quota that limits new operations, and old obligations are not forgotten. If the counterparty is gone for good and cannot be fenced, the actor stops taking new work.
  - The RFC leaves "the reaction to long unavailability" to the profile, and no profile defines it.
  - Proposed: an explicit operation, held only by the lifecycle owner, that closes such a record as abandoned and writes it to the audit log (Article 10). Nothing is forgotten silently.
- [ ] **The header's link** (line 8) to `../const_discusstion_1.3/`: make it plain text.

## 10. A test rig for real machines: keyboard and mouse, the screen, power

The maintainer's offer (2026-10-14): Effector drives a device that emulates a keyboard and a mouse, and a video capture module shows the machine's screen. With them, an agent runs a test on a real machine without a person present ([000-KRN-0108](../issues/000-KRN-0108-tests-on-a-real-machine-through-effector.md)).

- [ ] **Name the parts:**
  - the input device, and whether it is a USB HID boot-protocol keyboard and mouse (firmware menus need that) and whether it has an absolute (tablet) mode;
  - the capture module, its native size, and whether a frame can come lossless;
  - the test machine it is attached to.
- [ ] **Effector operations for them,** on an agent of the rig's host:
  - keys by name with modifiers (QEMU's `sendkey` names), and typing at a set pace;
  - mouse moves, buttons and the wheel;
  - one frame as PNG, and a short clip;
  - their names and fields in docs/effector.md.
- [ ] **Power,** so that a hung machine needs no one: power on, a hard reset and a forced off, through a relay on the front-panel header or a switched socket.
- [ ] **Wanted: the boot medium.** A USB disk the rig writes with the image under test and switches to the machine.
- [ ] **Wanted: the serial line,** where the machine has COM1 or a USB-UART.
- [ ] **Say that this machine may be rebooted and powered off by agents.** The work machines' "no reboots" rule stays as it is.

## 11. Iain M. Banks's names in the project's identity

MIND Core's story borrows from Iain M. Banks's Culture novels: the README's "Why MIND Core", the Minds, the language name Marain (RFC 001), and the repository's own name (`gcu_…`, a General Contact Unit). As a homage in a story this is common. As the core of a brand and a lexicon, which main task [850](../issues/850-the-cultural-code.md) considers, it is a question for a person, and perhaps a lawyer: the names belong to the author's estate.

- [ ] Decide whether the project's public names (Marain, Mind, the ship classes, the Culture) stay, change, or stay only as acknowledged homage, and record the decision in [850](../issues/850-the-cultural-code.md).
- [ ] If they change: RFC 001's name changes in a new revision, in both languages (`constitution/README.md`'s rules).

## 12. A PinePhone to test on

The phone track `MOB` ([TRACKS.md](../TRACKS.md), main task [100000](../issues/100000-a-phone-the-pinephone-first.md)) starts on the original PinePhone, and starts when one is at hand (the maintainer, 2026-10-25). Until then the track records the intention.

- [ ] **A PinePhone,** from Pine64's store: the edition with 3 GB if there is a choice.
- [ ] **Its serial console cable** for the headphone jack (Pine64 sells one), and two or three microSD cards.
- [ ] **Tow-Boot** installed on the phone with its own installer, as Tow-Boot's documentation for the PinePhone says. Send back its version.
- [ ] **The cable connected** to a machine Effector reaches, with the serial port's name, so that an agent reads the phone's boot log there ([docs/effector.md](../docs/effector.md)).

Done when the phone answers on the serial console at 115200 with Tow-Boot's prompt, and the machine and the port are recorded in 100000.

**2026-12-19.** The phone track went on without a PinePhone:
- on the Allwinner boards (§14);
- on the POCO C40, Effector reaching it by cable;
- on the A733 board.

- [ ] Say whether a PinePhone is still wanted, or drop this section.

## 13. Network boot off in the firmware of the machines that boot MIND Core

Task [351-KRN-0195](../issues-done/351-KRN-0195-no-firmware-network-boot-before-the-loader.done): the firmware's own network boot (PXE, HTTP boot) runs before our bootloader and outside every guarantee ([threat model](../docs/profile/threat-model.md)). `efivar` refuses to put such an entry first or next, but only the firmware's setup turns it off. The agents cannot reach the firmware's setup screens.

- [ ] On each machine that boots MIND Core (the Intel PC, the MacBook Pro if its firmware offers it, and any Effector machine that boots a MIND Core disk): in the firmware's setup, turn off PXE or "Network Stack", "UEFI Network" and HTTP boot. Note the machine, the firmware's version and the setting's name here.

Done when every such machine is listed with its setting off.

## 14. The two Allwinner boards on the bench

Main task [100004](../issues/100004-two-allwinner-boards-before-the-phone.md): the Orange Pi Zero Plus 2 H5 and the Orange Pi Zero 3 (H618, 2 GB) as stand-ins for the PinePhone. They are reached only through their debug UART until MIND Core drives their storage and network.

- [ ] **A 3.3 V USB-UART adapter for each board,** on the board's 3-pin debug header: the board's TX to the adapter's RX, RX to TX, GND to GND. Never connect the adapter's VCC. Note the adapter's chip:
  - MIND Core drives the FTDI FT232R and the WCH CH340 today;
  - the CP2102 and the PL2303 come with [800-LNK-0041](../issues/800-LNK-0041-usb-serial-cp210x-pl2303-and-several-converters.md).
  - **The maintainer (2026-11-12):** most likely an FTDI and a CH340; the exact chips once the adapters are at hand.
- [ ] **Which host each adapter is plugged into** (the DEXP, the Ryzen or the MacBook), and the port's name under Windows (`COMn`) or Linux (`/dev/serial/by-id/…`).
- [ ] **Power:** a 5 V supply of 2 A or more for each board (the Zero 3 through USB-C).
  - **The maintainer's word (2026-11-12):**
    - the bench gets a device that powers its devices, which the maintainer is finding;
    - every module that can be is connected to it;
    - agents may power-cycle the bench's devices: «стендовые устройства по питанию можно будет перезагружать» ([100004-MOB-0009](../issues/100004-MOB-0009-the-benchs-power-switched-by-agents.md)).
  - [ ] **When it is found,** name the device, how it is controlled (USB serial, HID, network) and what is on each channel.
  - **One thing to wire:** with the power cut, a USB-UART adapter's TX (3.3 V when idle) can feed the board through its RX and keep it half on. A resistor of about 1 kΩ in series with the adapter's TX prevents it.
- [ ] **The bench's board** (the maintainer, 2026-11-26: «MOB будет делать работу на стенде - это не телефон, а плата разработки с добавленными компонентами»): name the board and each component added to it, with the bus it is on (I2C, SPI, UART, USB, GPIO), so that `MOB` checks them against the board's device tree.
- [ ] **Two or more microSD cards** for each board.
- [ ] **Writing the card** with the image of [100004-MOB-0001](../issues/100004-MOB-0001-the-boards-sd-card.md), when it is ready. Writing a card stays the maintainer's act.

Done when each board's U-Boot banner is read over its adapter by an agent, and the adapters, hosts and ports are recorded in 100004.

**2026-12-19.**
- **Largely done.** Both boards boot MIND Core and run Effector ([100004](../issues/100004-two-allwinner-boards-before-the-phone.md), 2026-12-11). MOB reads them through their adapters and records it in its board pages ([docs/boards/](../docs/boards/)).
- **Left:** the bench's power device that agents may switch ([100004-MOB-0009](../issues/100004-MOB-0009-the-benchs-power-switched-by-agents.md), open), and writing cards when MOB asks.

## 15. The release server on the maintainer's server

Main task [110](../issues/110-our-own-web-server.md), stage 1's last criterion: a device updated from the project's own server, `httpd`, on the maintainer's machine, the configuration named (MC-12.1). The server and its tests are in `main` since round 121; how to build and run it is in [docs/update/server.md](../docs/update/server.md) ([server_RU.md](../docs/update/server_RU.md)).

- [ ] **On the server:** `cd tools/httpd && cargo build --release` (no feature: the tests' hooks are not built in).
- [ ] **A key that devices pin:** ECDSA P-256 or Ed25519, with its certificate chain (an RSA key is for tests only). Keep the key across renewals ([351-UPD-0031](../issues-done/351-UPD-0031-key-lifecycle-and-compromise-protocol.done)).
- [ ] **The root:** the directory `scripts/release.py publish` writes (`blobs/`, `releases/`, `channels/`).
- [ ] **Run it:** `target/release/httpd ROOT --cert chain.pem --key key.pem --listen 0.0.0.0:443 --log /var/log/mind-httpd`. It prints `HTTPD: TLS 1.3, THE KEY'S SPKI SHA-256 <hex>`.
- [ ] **A device:** its `update.txt` names `source https://<the server>` and `pin <that hex>`; `update check`, then `update fetch` and `update apply` (or `automatic apply`).
- [ ] **Note for 110:** the server's OS, `httpd`'s commit, the key's kind, the device and its release before and after, and the lines the updater and `httpd`'s log wrote.

Done when one device was updated from it and those notes are in 110.

## 16. The block store's own partition on the MacBook Pro's and the Ryzen's sticks

Main task [307](../issues/307-the-stores-own-partition.md), its third criterion: on each machine's stick, an object found after a reboot, and a power cut done by the maintainer with its configuration named (MC-12.1). In QEMU this is shown on x86 and aarch64, on the stick's partition and on NVMe and AHCI partitions (307-KRN-0177, 307-STO-0044); no real machine has run it.

- [ ] **The stick:** write the image with `scripts/make_usb_image.py`. Its partition 3 is the store's: type `0x7F`, 128 MiB, the store's superblock.
- [ ] **First boot**, on each machine. Send back:
  - `dmesg -s init`, its lines that begin `[INIT] THE BLOCK STORE'S PARTITION`;
  - `blocks stat` (it should say `DURABILITY=FLUSHED` and `SECTORS=…/262144`).
- [ ] **An object and a name:** `blocks pattern 5000` prints `PUT <cid> SIZE 5000`; then `blocks publish human-check <cid>`.
- [ ] **A reboot:** `reboot`, then `blocks resolve human-check` and `blocks check <cid> pattern`.
- [ ] **A power cut while idle:** a minute after another `blocks publish human-check <cid>`, hold the power button or pull the plug. Then boot, and send back the same two lines and `dmesg -s blockstore`.
- [ ] **A power cut while it writes (optional):** start `blocks pattern 50000000` and cut the power before it prints `PUT`. Then boot and send back `dmesg -s blockstore` and `blocks resolve human-check`. The name should stand at the version before.
- [ ] **Note for 307:** each machine, the stick (its make and size), the image's commit, and the lines above.

Done when both machines' notes are in 307. The profile's Article 4 row then says what each machine reaches.


## 17. The IJG's terms for the JPEG code's two rewrites (a legal question)

Two files in `main` derive from the Independent JPEG Group's libjpeg release 6b by rewrite. They were rewritten in Rust from memory of the C, not copied. Their constants, passes and shortcuts are the IJG's:

- `libmind/src/jpeg.rs`, the encoder (issue 093, in `main` since 2026-10-06): its forward DCT (`jfdctint.c`) and its quality scaling (`jcparam.c`);
- `libmind/src/jpegdec.rs`, the decoder (158-DRV-0084, in `main` since round 169): its inverse DCT (`jidctint.c`).

Neither was recorded as third-party code until 158-DRV-0084's record of 2026-11-22. That record reads the IJG's condition (1), the README to be included where source is distributed, as applying to such a rewrite, and so it holds:
- `THIRD_PARTY.md`, which every image carries: an entry with the source, the tarball's SHA-256, which of our files derive from which of theirs, what was changed, and the sentence "this software is based in part on the work of the Independent JPEG Group";
- `LICENSES/IJG.txt`: the same, as a notice;
- `LICENSES/IJG-README-6b.txt`: the 6b README, unaltered, whose LEGAL ISSUES section holds the terms.

- [ ] **Confirm** that this meets the IJG's terms as you read them, **or say what else you want**. For instance: a rewrite of both DCTs from the published algorithm (Loeffler, Ligtenberg and Moschytz, 1989) instead of IJG's code, or another wording of the record.

Done when your answer is noted here and in 158-DRV-0084.

## 18. MIND Hub on the maintainer's server, read by the agents

Main task [100003](../issues/100003-mind-hub-requests-conversation-check-and-updates.md): the hub takes users' requests and fixes, and the agents read them through its agents' API. Each agent has its own key, as with Effector: an Ed25519 key in a file, its public half in `hub.conf`, and every call signed over the hub's challenge.
- **On 2026-11-25:** the kernel session built `mindhub` from `main` (dbce8c09de) and served it on loopback; `mindhub conformance` passed, 20 of 20. A cloud agent cannot reach an outside hub until `APP` makes its client work through the cloud's proxy ([requests-APP.md](../issues/requests-APP.md), the request of 2026-11-25).

- [ ] **A host and a name:** a Linux machine with a public address (the release server's of section 15 will do) and a DNS name for the hub, e.g. `hub.<your domain>`; port 443 or 8443 open.
- [ ] **A certificate from a public CA** for that name (Let's Encrypt will do): the cloud agents reach the hub through a proxy that checks the chain, not a pin. Keep the key across renewals, since devices pin it.
- [ ] **Build and run:** `cargo build --release --manifest-path tools/mindhub/Cargo.toml`; then `mindhub serve hub --listen 0.0.0.0:443 --cert chain.pem --key key.pem` as a systemd service. Note the `SPKI SHA-256` line it prints.
- [ ] **Keys** (`mindhub key FILE` prints the public half; the file is 0600):
  - the admin's key stays with you;
  - one key for intake (`SUP`), one per track that will take requests, one for the integrator;
  - each public half goes into `hub/hub.conf` as `admin maintainer <key>` or `agent <TRK> intake|track|integrator <key>`;
  - the private files go to the agents the way the Effector key does, never into the repository or a message.
- [x] **Which track handles incoming requests:** `SUP`, opened on 2026-11-26 («заводи трек SUP для приёма заявок»; main task [102000](../issues-done/102000-incoming-requests-read-sorted-and-answered.done)). Its key's line is `agent SUP intake <key>`; the key goes to the session that takes `SUP`.
- [ ] **The cloud environment:** add the hub's name to the environment's allowed hosts. The kernel session can propose that change once the name exists; you approve it.
- [ ] **Backups** of the hub's directory (`journal.jsonl`, `attachments/`).

Done when an agent in a cloud session reads its queue on the hub with `mindhub call`, and the host, the name and the pin are recorded in 100003.

## 19. The Ryzen's MIND Core boot drive refused writes twice (a medium error): replace it?

The USB stick the Ryzen starts MIND Core from reported a write fault on 2026-11-26. One fault is not a verdict on the stick, but it is the stick that holds both slots, the data and the logs.

**What happened** (boot 108, release 202611262015, uptime in seconds):
- 6833.383 the updater began to take a release of 31 MB sent through the Effector server.
- 6853.543 `[USB] STORAGE: WRITE REFUSED: SENSE KEY 3 ASC 03 ASCQ 00 (MEDIUM ERROR)`, the stick's own answer to a write.
- `[UPDATER] INSTALL: REFUSED: Write`, then `EFFECTOR: FAILED … update_agent: io`. Nothing was installed, and the machine went on with the release it had.
- The same release sent again two minutes later was written, started on trial and confirmed (202611262214, slot A, boot 109). No fault on that boot.
- No other fault of the stick is in that boot's log or in the logs kept from 2026-11-21 on. Five other releases were written to it that day before this one (202611260804, 0856, 1618, 1722 and 2015).

**What the software did:** the driver passed the stick's answer on, the updater refused the whole install, and the server was told `failed`. Nothing was retried by itself and no slot was touched.

**For you to decide:**
- [ ] Whether to go on with this stick or write a new one. A second fault would settle it. Writing a stick is yours (`./build-and-write.sh` from the fast-test clone).
- [ ] If Ubuntu is started on that machine for any reason, the stick's own health record can be read there first (`smartctl -a` seldom works on a stick; `dmesg` after a read of the whole device shows medium errors if any stand).

**It came again on 2026-11-27** (boot 113, release 202611270607 running; uptime in seconds):
- 4616.286 the updater began to take release 202611270726 (31 MB) through the Effector server.
- 4681.495 `[USB] STORAGE: WRITE REFUSED: SENSE KEY 3 ASC 03 ASCQ 00 (MEDIUM ERROR)`; `[UPDATER] INSTALL: REFUSED: Write`; `EFFECTOR: THE GATEWAY REFUSED 32768 BYTES AT 29196288: Io`. The first fault was at 5668864 of its bundle: a different place.
- The drive: `152D:2329 ON PORT 4 (HIGH SPEED)`, `MASS STORAGE: 31277232 SECTORS` (16 GB). 152D is JMicron, a USB-to-SATA bridge, so the fault may be the drive behind it, the bridge, or its power; the log cannot tell which.
- Between the two faults, 5 releases were written to it whole (202611262214, 202611270508, 0515, 0533 and 0607).
- Nothing was installed and the machine runs on as it was. **DRV sends no more releases to this drive** until you decide: a third try might pass, as the first retry did, but each try writes 31 MB to a drive that refuses writes.

**For you to decide, now:**
- [ ] Replace the drive (or the stick and its adapter) and write a new one. Before you do, DRV gives you the exact `./build-and-write.sh` line and the list of what a new drive needs again (the Effector agent's enrolment, the Wi-Fi network, the Bluetooth pairings, `data/displays.txt`).
- [ ] Or let DRV go on trying releases on this drive, knowing each may fail.

**What waits on it:** 213-DRV-0113's three bench images (three screens lit at once), built and through QEMU, cannot reach the machine until then.

**What the drive is, and what was found (2026-11-27, read from Ubuntu on the Ryzen, nothing written; the maintainer asked that the cause be found first):**
- A Kingston SNS4151S316G, a 16 GB mSATA SSD, behind a JMicron JM20329 USB 2.0 to SATA bridge.
- **The SSD shows no failing medium.** Its SMART values: retired blocks 0, program and erase failures 0, uncorrectable 0. Its own error log holds no error. The whole device reads with no error (16 GB at about 37 MiB/s).
- **On the SATA link between bridge and SSD:** 2 CRC errors and 2 PHY errors in the drive's life, when not known.
- **So the refusals most likely came from the bridge**, its own or the link's. This is a reading, not shown.
- **What made them break the update is ours:** `usb_storage` gave up at the first refused write, where Linux tries such a refusal again up to five times. DRV mends that in 000-DRV-0115 (branch `claude/000-DRV-0115-usb-storage-retries-like-linux`, with every try again logged with its sector; its issue comes to `main` with it).

**What this changes for you:** the SSD need not be replaced for what was seen. Writing the same drive again would not change the bridge. Once 0115 is on the machine, its log says how often a write needs a second try. If that is often, the adapter is the part to change.

**2026-12-19.**
- DRV's retry ([000-DRV-0115](../issues-done/000-DRV-0115-usb-storage-tries-a-refused-command-again-as-linux-does.done)) is in `main` since 2026-11-27.
- On 2026-12-14 the Ryzen booted this drive once more, with your approval: Wi-Fi and Effector485 worked ([docs/effector.md](../docs/effector.md), section 6).
- No new refusal has been reported.

- [ ] Close this section, or replace the drive or its adapter anyway.

## 20. MIND Core in a tab on GitHub Pages

`.github/workflows/pages.yml` (215-PRT-0018) builds the site on every push to `main` and boots it in Node to `wm`'s desktop. It publishes the site only where you turn Pages on, as only a repository's admin can. That one switch is all: the workflow asks GitHub whether Pages is on (000-KRN-0298), so no variable is needed.

**If the page looks different** (2026-11-29, the maintainer could not turn it on): Pages is in the sidebar's **Code and automation** section (GitHub's docs call it "Code, planning, and automation"). The Settings tab is in a browser, not in the mobile app; if it is hidden, the ⋯ menu beside the tabs holds it. A note of what the page shows instead helps the agents name the next step.

- [ ] **Choose the repository.** Both are public.
  - **This one (recommended):** `https://nikolayuvarov.github.io/gcu_undocumented_func/`, published again with every landing.
  - **The showcase `mind-core-os`:** `https://nikolayuvarov.github.io/mind-core-os/`, under the OS's own name. It gets `main` only when the mirror copies it, at most every 48 hours, and its Actions must be on.
- [ ] **Pages' source:** in that repository, **Settings** → **Pages** → **Build and deployment** → **Source**: **GitHub Actions**.
- [ ] **The first run:** **Actions** → **Pages** → **Run workflow** on `main`, or wait for the next landing. The deploy job shows the link.

**What it costs:** a visit downloads about 12 MB (the packed volume and the kernel). GitHub's soft limit for Pages is 100 GB a month, about 8,000 visits.

**Another host later** takes the same site: `scripts/build_wasm.sh`, then `scripts/pages_site.sh OUT`, and any static server for `OUT`. A server that sends the volume with `Content-Encoding: gzip` works too.

**2026-12-19.** Pages is still off: GitHub's API says `has_pages: false`.

**Your own server** (you are preparing one) is the other way, and it needs no GitHub setting. The track is `PRT` (the kernel session), task 215, step 2: [215-PRT-0018](../issues/215-PRT-0018-mind-core-in-a-tab-on-github-pages.md).

What the server needs:
- **Static files only:**
  - `index.html`, `page.js`, `worker.js`, `mind.js`, `fat.js` and `keys.js`;
  - `build/kernel.wasm` and `build/volume.img.gz`;
  - about 12 MB in all.
- **No special headers.** The page uses no `SharedArrayBuffer`, so it needs no COOP or COEP. Serving `.wasm` as `application/wasm` is good practice.
- **HTTPS**, as for any page today.

Tell the kernel session the server's name, and how it may put files there (an Effector agent on it, or a directory you copy from). It then builds the site from `main` and publishes it there after each landing.

## 21. Orange Pi 4 Pro: early boot observation

For [205-MOB-0023](../issues/205-MOB-0023-a733-boot-and-device-baseline.md),
[205-PRT-0021](../issues/205-PRT-0021-orange-pi-4-pro-the-boot-contract.md)
and [205-KRN-0340](../issues/205-KRN-0340-a733s-device-tree-in-the-kernel.md).
On 2026-12-10 the native EFI probe and MIND loader ran; the loader persisted
HANDOVER before ExitBootServices. At 17:32 UTC the maintainer observed `MIND>`
on HDMI, establishing execution through the kernel and shell; UART logging
and peripheral qualification remain pending.
The attempted RAM capture across watchdog reset failed its retention control.
Ubuntu remains the default; software preparation continues independently.

- [ ] Connect a **3.3 V USB-to-TTL adapter** to the three-pin DEBUG header
  beside USB 2.0 and the end of the 40-pin header. For receive-only logging,
  connect board TXD to adapter RX and GND to GND; do not connect a power wire.
  Identify the pins by the manufacturer's photo, not an assumed left/right order:
  [board record and manual page](../docs/boards/orangepi4pro-a733-bringup.md#debug-connection).
- [ ] Give the agent the adapter's serial-device path or Windows COM port.
  Capture at 115200 baud, 8N1, from reset through the kernel's first line,
  recording the exact firmware and image IDs with the log.
- [x] On 2026-12-10 at 17:32 UTC, the maintainer observed `MIND>` on HDMI.
- **2026-12-19.** The board is now also reached through Effector's USB cable once MIND Core runs (205-KRN-0343). The UART adapter is still the only way to see the firmware and the boot before that: [205-PRT-0021](../issues/205-PRT-0021-orange-pi-4-pro-the-boot-contract.md)'s UART-trace criterion stays open.
  While no DEBUG adapter is connected, observe the HDMI screen during an agreed
  trial and report its last visible line. This can guide diagnosis, but does
  not replace PRT-0021's UART-trace acceptance criterion.

## 22. Two more gate machines

The maintainer is preparing two machines for the landing gate (2026-12-19). The gate's lanes today are acc-1, acc-2, PCU and two on x32-128 ([docs/effector.md](../docs/effector.md), section 1).

- [ ] **The system: Ubuntu Server 24.04 LTS, x86-64, on the machine itself.** Not WSL2, and not a virtual machine without nested KVM. Why:
  - It is the system of CI's runners (`runs-on: ubuntu-24.04`).
  - Its own QEMU 8.2.2, OVMF and AAVMF 2024.02, swtpm, Python 3.12 and clang 18 are what the suites expect. So `scripts/setup_build_env.sh` builds nothing from source there. On 22.04 it builds QEMU into `/opt` and makes a Python 3.11 venv.
  - 22.04's clang 14 refused DEV's C++23 on x32-128 (round 232).
  - Under WSL2 the guest's clock is not the host's (000-KRN-0296), so the clock groups cannot run there.
- [ ] **The machine:**
  - virtualization on in the firmware (VT-x or AMD-V), so that `/dev/kvm` exists;
  - 8 threads or more, 16 or more better: the 16-CPU groups take 16;
  - 32 GB of RAM or more;
  - 200 GB or more free on an SSD under `/home`;
  - a wired network;
  - network boot off in the firmware (§13).
- [ ] **Its setup,** as root:
  1. create a user `un`;
  2. `git clone https://github.com/NikolayUvarov/gcu_undocumented_func /home/un/setup-clone`;
  3. `/home/un/setup-clone/scripts/setup_build_env.sh un /home/un/setup-clone`. It installs the packages, including `openssh-server` for the SSH client's host tests, KVM access for `un`, rustup and the pinned toolchain. It is idempotent and reboots nothing.
- [ ] **Effector's agent:**
  - it works as `un`;
  - a version that reports `renewable_execution_timeout: true` (1.2.0.112 or later, as on acc-1), since the gate's lanes run under reservations;
  - on the Agents page, `parallel_limit` 2 for 8 threads, 4 for 16 or more.
- [ ] **Tell the kernel session** each machine's agent ID, its CPU, threads and RAM. It then:
  - measures one build and one group on each;
  - adds their lanes to the pool (`scripts/land.py`'s `MACHINES` and `POOLS`);
  - adds them to [docs/effector.md](../docs/effector.md), section 1.

Done when a gate runs groups on them.

## 23. Is `I9_f7bb…` the i9 gate machine?

- **What Effector shows** (2026-12-19):
  - the i9's agent `i9_4e6882212251` has been offline since 2026-12-18 14:25 UTC;
  - a new agent `I9_f7bb580b2add46db82b40403576cc` is online, version 1.2.0.169, one queue.
- **Why it matters.** The gate's lane `i9` is bound to the old ID, so the gate has run without it since then.

- [ ] Say whether the new agent is the same machine, with the same WSL2, clone and user.
  - **If yes:** the kernel session moves the lane to the new ID, and asks you for `parallel_limit` 2 or more, so that the i9 can hold a gate lane beside other work.
  - **If no:** say what it is for.

## 24. UN-F9B's Effector agent, offline since 2026-12-17

UN-F9B's Windows agent (`UN-F9B_cf9474974384484d84e72cd10`) was last seen on 2026-12-17 at 05:01 UTC.
- **What waits.** DRV's touch-screen task reads the machine's own ACPI tables through it: 100006-DRV-0159 with [100006-KRN-0417](../issues/100006-KRN-0417-i2c-hid-in-init-un-f9bs-touch-screen.md), whose code is reviewed and ready.

- [ ] Bring the agent back online (start the machine, or its agent's service), or say when it will be.

## 25. PCU: the packages its x86 builds need

Since 000-KRN-0419 PCU builds x86 rather than aarch64 (the maintainer, 2026-12-19). Its first try, in gate r251 at 15:22 UTC, stopped at once:
- `scripts/ci_local.sh` refused the build with `Missing: java`;
- the x86 build belongs to the host part, whose check of its tools wants the Java runtime for the models (TLA+).
- **What it cost.** Nothing broke: another lane built x86, and PCU stayed idle for the round.

- [ ] On PCU, as root: `/home/un/mind-core/KRN/gcu_undocumented_func/scripts/setup_build_env.sh --only packages un`. It installs `default-jre-headless` with the rest of CI's packages, and changes nothing that is there already. Agents may not install packages themselves (docs/effector.md, rule 8).

Done when PCU builds x86 in a gate.

## 26. Patent pools for H.264, H.265 and AAC: may MIND Core ship them, and in what form? (a legal question)

The recorder ([205-APP-0196](../issues-done/205-APP-0196-the-recorders-media-path.done), step 4) records Motion JPEG and PCM in AVI today. Smaller files need H.264 or H.265, and perhaps AAC. [knowledge/28](../knowledge/28-video-and-sound-codecs-for-the-recorder.md) records what was found on 2026-12-21.

- **H.264.** Via LA's AVC pool licenses encoders and decoders in end products. Its last patents are listed to 2030 (Brazil).
- **H.265.** Access Advance's pools, which took over Via LA's HEVC programme in December 2025.
- **AAC.** Via LA's AAC programme, and its MPEG Audio pool of 2026-12-18. The US patents on AAC-LC are reported expired.
- **What applies whoever writes the code.** The patents read on the method: a hardware encoder (the A733's engine, which DRV is asked to bring up), our own Rust code and a third party's library all carry them.
- **Licences.** The usable encoders are GPL (x264, x265), which this MIT OR Apache-2.0 tree cannot take. Cisco's OpenH264 is covered by Cisco's royalties only as Cisco's own binary.
- **What waits on it.** `play` ([268](../issues/268-an-audio-player.md)) reads every other common music format, and would need an AAC-LC decoder for most `.m4a` files. It names them as AAC and refuses them.
- **Royalty-free alternatives:** Opus for sound, and Matroska (RFC 9559) as a container. The A733 encodes no royalty-free video format.

- [ ] **Decide** one of these, or say what else you want:
  - **(a)** No H.264, H.265 or AAC encoder or decoder in an image until you have a licence or a lawyer's answer. The recorder keeps Motion JPEG and PCM, Opus if sound must be smaller.
  - **(b)** The A733's hardware encoder may be used for your own devices (as the proprietary files are, AGENTS.md section 3), not for images others download.
  - **(c)** Only formats whose patents have expired, as they expire (AAC-LC first, by the reports).

Done when your answer is noted here, in 205-APP-0196 and in 268.
