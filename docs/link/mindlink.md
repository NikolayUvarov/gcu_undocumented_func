# mindlink: the link's end on Linux and WSL

Russian: [mindlink_RU.md](mindlink_RU.md).

`mindlink` speaks the [MIND Link protocol](protocol.md) over a serial port. Task: [800-LNK-0004](../../issues/800-LNK-0004-mindlink-the-host-tool.md).
- **As master:** it moves files and directories, starts programs and reads their output, reads the other end's log and types at its console.
- **[effector485](effector485.md)**, built beside it, queues such work as operations for agents to hand over and come back to.
- **As `serve`:** it plays the slave over a directory, so the line can be tested between two Linux ends before MIND Core's end (800-LNK-0003) exists.

## Build

```bash
tools/mindlink/build.sh
# Linux and WSL:  tools/mindlink/target/release/mindlink
# Windows:        tools/mindlink/target/x86_64-pc-windows-gnu/release/mindlink.exe
```

- **It uses the standard library and `linkproto` only.**
- **On Linux** the serial port is set through glibc's termios.
- **On Windows** a COM port is set through the Win32 communications calls. The program needs no DLL beyond Windows' own.
- **The Windows build** is cross-compiled. It needs `rustup target add x86_64-pc-windows-gnu` and MinGW-w64's linker.

## Commands

```text
mindlink [options] <port> <command> [arguments]
```

Options come before the command; what follows the command is its own, a program's arguments too.

**Names** on the other end are paths below its directory, their parts joined by `/` (`apps/test/x.elf`), none of them `.` or `..` ([protocol, section 5](protocol.md#5-requests)). An older end takes one part only.

**Firmware on MIND Core** (800-LNK-0027). Where init grants it, today with `dev` in `link.conf`, `link` writes `data/firmware/` too (800-KRN-0173). There it is the name `firmware/`:
- `put`, `get`, `stat`, `ls`, `mkdir`, `rm` and `rmdir` work there;
- the top's `ls` lists `firmware/` last;
- a move between `firmware/` and the rest is refused, as are a change of `firmware` itself and `run` or `replace` of a name there;
- without that grant such names are unsupported.

A driver's proprietary file thus goes to a running machine with no disk written again: `scripts/proprietary.sh link PORT`, or `scripts/proprietary.sh link effector485` through the daemon. The driver reads it at its next start (a restart, or `replace <unit> --back`). `rtw88_wifi`, `rtw89_wifi` and `bt_hci` refuse a file whose SHA-256 is not the one they pin. `bcm_wifi` only logs its microcode's SHA-256, for a file from the cable as for one from the disk.

**Ports:**

| Port | What it is |
|---|---|
| `/dev/ttyUSB0`, `COM10` | a serial port on Linux or Windows, set raw (8 bits, no parity, no flow control) at `--baud` |
| `tcp:HOST:PORT` | a TCP connection, for example to QEMU's serial chardev |
| `listen:PORT` | waits for one TCP connection; `listen:0` picks a port and prints it |
| `pty` | `serve` only, Linux: a pseudo-terminal for tests; prints its path |

**Commands:**

| Command | Does |
|---|---|
| `hello` | the other end's name, the protocol and the largest payload agreed, the preamble where both use it, the first try's wait and the tries (800-LNK-0061), and the note it gives after its name on a line of its own: `note: files in memory, gone at the next boot` from MIND Core's `link` on a live boot (the protocol's additions of 2026-12-11, 205-LNK-0058). `put` and `ls` say the note too, on stderr. On an FTDI port, warns when the latency timer slows answers |
| `put <file> [<name>] [--force]` | sends a file. Skipped when the other end has the same bytes (its SHA-256), unless `--force`. An interrupted put of the same name and size resumes |
| `get <name> [<file>]` | fetches a file into `<file>.part`, renamed once its SHA-256 matches |
| `ls [<dir>]` | a directory's files with their sizes, and its directories, ending in `/`; the top without `<dir>` |
| `stat <name>` | a file's size and SHA-256 |
| `rm <name>`, `delete <name>` | deletes a file |
| `mkdir <dir>` | makes a directory and its missing parents |
| `mv <from> <to> [--force]` | moves or renames a file or a whole directory; `--force` replaces a file at `<to>` |
| `rmdir <dir> [-r]` | removes an empty directory; `-r`: with everything in it |
| `run <program> [<argument>...]` | starts a program in the other end's directory and shows its output until it ends. Exits with its exit code where the other end knows it, and 1 after a fault. On MIND Core no word in `link.conf` is asked (801-LNK-0044) |
| `start <program> [<argument>...]` | the same, printing only the run's number and the program's PID |
| `sh <line>` | one line for the other end's shell, and its output; exits 1 when the shell refused or failed it. MIND Core: the shell's client `init` grants `link` (800-LNK-0015) |
| `replace <unit> <file> [<name>]`, `replace <unit> --back` | puts the file (as `replace/<its name>`) and starts the other end's service from it, unverified; `--back` returns it to its boot image. MIND Core: `init`'s lifecycle client for `link` (800-LNK-0016) |
| `out <run> [-f]` | a run's output that the other end still holds; `-f` follows it to its end |
| `runs` | the runs the other end knows: number, PID, state, program |
| `stop <run>` | ends a run's program |
| `reboot` | restarts the other end's machine. On MIND Core, through `init`'s lifecycle client for `link` |
| `log [-f]` | the other end's log; `-f` follows it |
| `console` | lines from standard input to the other end's console, its output back; Ctrl-D ends |
| `key <chord>... [--pace <ms>]` | presses keys on the other end's machine, as its keyboard would (800-LNK-0032): QEMU's `sendkey` names joined by `-` (`ctrl-alt-f6`, `alt-0`, `shift-a`, `ret`), a chord every `--pace` ms (default 20). MIND Core: the input capability `init` gives `link` |
| `type <text> [--pace <ms>]` | types the text there as the US keys give it, a character every `--pace` ms; a character no US key gives goes as itself. `--pace 0` sends as many as a frame holds at once |
| `sniff [<seconds>]` | the line's raw bytes in hex as they come (default 10 s): on an RS-485 pair, listen on one converter while the other sends, to check the wiring and the rate |
| `board <line>` | one line to a [multi-device](multi-device.md) board's control port (`type …`, `key …`, `move …`, `status`), and its answer |
| `serve <dir> [--log <file>] [--console <command>] [--run] [--banner <text>] [--note <text>]` | the slave: files in `<dir>` and its directories, the log read from `<file>`, a console running `<command>` through `/bin/sh -c`. Without `--console` there is no console. `--run` lets the master start programs in `<dir>`, as the user who serves: as good as a shell for whoever holds the cable. A program put over the link gets its owner's execute bit when it is run. `--banner` writes `<text>` (`\n` a line's end) to the line once, before the first answer, outside frames, as a board's boot lines come before its `link` answers (800-LNK-0039's tests; since 100004-LNK-0052 effector485 takes text after an answer as the machine's restart). POLL is answered with this host's uptime, the protocol's additions of 2026-11-29. `--note` gives `<text>` after this end's name in its hello, as `link` gives on a live boot (the additions of 2026-12-11); the name and the note must fit in 64 bytes |

**Options:**

| Option | Default |
|---|---|
| `--baud <rate>` | 115200. Rates from 9600 to 3000000 that Linux names (921600, 2000000 and others). Both ends must use the same rate |
| `--timeout <ms>` | how long the first try waits. On a serial port, from the rate (800-LNK-0061): after the hello, two exchanges of the largest frame agreed and a margin, 61 ms at 921600 bit/s with 1 KiB frames and 256 ms with 8 KiB; a put or get follows the size of its frames. With an end of protocol 1, 200 ms and four 1 KiB frames' time (290 ms at 460800). 2 s on TCP. Each next try waits twice as long, up to 4 s (or this, if longer), so a machine busy writing its disk for seconds still answers (800-LNK-0033) |
| `--tries <n>` | as many tries for each request as ride out 20 s of silence, at least 8 (11 at 921600 bit/s with 1 KiB frames). With an end of protocol 1, 8: 290, 580, 1160 and 2320 ms, then 4 s each at 460800 bit/s |
| `--turnaround <us>` | `serve`: 500 µs before each answer, for an RS-485 converter to turn the line round |
| `--payload <bytes>` | 8192: the largest frame's payload, from 64, with an end that negotiates (protocol 3); an end of protocol 1 takes 1024 at most. A put or get starts with frames this large, halves them while exchanges must be sent again, and grows them back after 16 clean ones (never below 1 KiB). Less for a noisy line, and 256 for QEMU's emulated converter (below). With `serve`, the largest this end offers |
| `--address <n>` | none: a line with one machine. On a line shared by several (below): the other end's address, 1 to 247; with `serve`, this end's own |

Each file moved is reported with its size, time, rate and SHA-256. A refusal or a missing answer is reported with its reason, and the exit status is 1.

**The mark on MIND Core's screen** (800-LNK-0020). While a master is heard over the link, MIND Core's `link` lights a ring with a dot in the screen's top right corner:
- **red** while `init`'s grants let the master change the machine beyond `data/link/`: the lifecycle client, the shell's, keys or `data/firmware/`;
- **yellow** without any of them: the master reads, writes `data/link/` and starts programs;
- **grey** once the master has been quiet for 5 s. The mark goes away when `link` stops.

The compositor draws the mark, so no screen capture holds it and no other program can light it (800-KRN-0156). `effector485` keeps the line warm with a POLL every 2 s, so the mark stays lit between its operations. A `mindlink` command lights it only while it runs.

## What the cable may do on MIND Core

The cable is physical access to the machine (801-LNK-0044, the maintainer's decision of 2026-11-14). It is meant for critical cases, and may be absent (801, condition S6).
- **`link` asks no word of `link.conf`.** The file sets only:
  - the rate, `baud=<rate>`. Without one, 460800 bit/s, the bench's (`scripts/build_and_write.sh --link`, `effector485 --baud 460800`); then 115200 where the line refuses that, as a UART that keeps its firmware's rate does. A named rate the line refuses falls back the same way;
  - the address, `address=<n>` (below).

  The words `run` and `dev` mean nothing to `link` any more.

  Some words are read by `init`, not by `link`. On the Orange Pi 4 Pro (A733), `npu-identity` makes `init` read the NPU's identity at boot:

  1. it powers the NPU, releases its resets and starts its clocks;
  2. it reads and logs the model, revision, customer, product and ECO words;
  3. it stops the NPU again (178-KRN-0341).

  Without the word, no boot touches the NPU. That read was seen once on that board, after a warm reboot with the firmware's clocks.

  `npu-job` gives the NPU to the service `a733_npu` instead (178-KRN-0341 part B):

  1. `init` powers the NPU, releases its resets and starts its clocks, by the same checked list;
  2. it lends `a733_npu` the NPU's registers, its interrupt (SPI 65) and a 64 KiB memory pool below 4 GiB;
  3. it stops the NPU again before the service restarts, and quarantines it if the stop does not take.

  `npu-identity` steps aside when `npu-job` is set. The NPU runs with its own MMU off, so `a733_npu` can make it reach any memory: with this word the service is in the trusted computing base for memory. The word is off by default.
- **What it does is what `init` grants it** (MC-2.3):
  - always files in `data/link/`, the log, and programs, from `data/link/` and built-in ones by name. On a live boot, whose boot volume is read-only, `init` places that directory in `ram:link/` and says so with the word `files=ram:link` (205-KRN-0346). `link` then serves and starts programs from there, and says the files are gone at the next boot: in its log, `[LINK] SERVING ram:link/ (IN MEMORY: GONE AT THE NEXT BOOT) …`, and in its hello's note (205-LNK-0058);
  - the shell's lines with the shell's client;
  - `reboot` and `replace` with the lifecycle client;
  - keys with the input capability;
  - `firmware/` with the scope of `data/firmware/`;
  - the network, the Wi-Fi station and the system monitor, lent to the programs it starts, with the policy broker's, the station's and the monitor's clients.

  A request whose client `init` did not grant is refused DENIED, and the log names the client missing (`[LINK] REBOOT REFUSED: INIT GAVE LINK NO LIFECYCLE CLIENT`). Once started, `link` logs what it holds: `[LINK] NO WORD IN link.conf LIMITS THE CABLE (801-LNK-0044); FROM INIT: …`.
- **Files on a volume it cannot write** (100004-LNK-0053): where `init` could not make `data/link/`, as on a read-only card, and so granted `link` no client for it, a read there is NOT_FOUND and a change READ_ONLY, the protocol's code since its additions of 2026-11-29. So is a change on a read-only volume. The log says why: `[LINK] A CHANGE TO data/link/ REFUSED: THE VOLUME IS READ-ONLY`, or `… NO data/link/ FROM INIT, …`. A name the volume does not allow is still DENIED, and IO is left for a disk that fails.
  - **`mindlink` and `effector485` say** `the other end's volume is read-only (code 10)`; those from before say `refused (code 10)`.
  - **`mindlink serve`** answers READ_ONLY where its host's file system is read-only.
- **What `init` does today** (the kernel session's, unchanged by 801-LNK-0044):
  - it starts `usb_serial` and `link` only when the boot volume holds a `link.conf`, empty or not;
  - it grants the clients above, beyond files, the log and programs, only with the word `dev` in it (800-KRN-0139).

  801-LNK-0044 asks it to start them with no `link.conf`, and to grant those clients whenever it does, but the input capability in a safe start.
- **A slot update over the cable** goes through the updater, as one from the network does:
  - `scripts/link_update.py` puts a signed release into `data/link/rel/`;
  - the updater checks its signatures and digests as any source's (MC-9.2, MC-9.3), so an unsigned or changed release is refused, and its version floor holds (MC-9.4).

  Today the updater reads that directory only when `update.txt` names it (`source data/link/rel`). 801-LNK-0044 asks the update track to take it whatever `update.txt` says.
- **What this does not give.** The line is not authenticated ([protocol, section 7](protocol.md#7-what-the-protocol-does-not-do)). Where `init` grants those clients, anyone who plugs a supported converter into the machine can:
  - restart it;
  - run the shell's lines and press its keys;
  - start a service from an unverified image until the next boot (`replace`, 800-LNK-0016);
  - install a release signed by the keys its updater trusts.

  Nothing on the line tells the maintainer's cable from another.

## The converters on Windows

`mindlink.exe` drives a converter as Windows names it, with no usbipd:

```text
mindlink.exe --baud 921600 COM10 hello
mindlink.exe --baud 921600 COM10 put build.img
```

- **Device Manager** shows each converter's COM number.
- **An FTDI port's latency timer** is the port's Advanced property, 16 ms by default; 1 ms speeds up every answer.
- **A port in WSL is not in Windows.** A converter attached to WSL through usbipd is gone from Windows until it is detached.
- **From WSL, through a Windows port:** `tools/mindlink/mindlink-exe.sh` runs `mindlink.exe` (`MINDLINK_EXE`, or the one on the PATH). It passes each argument that names a file here as its Windows path. `mindlink.exe` reads WSL's files as `\\wsl.localhost\…`.
  - Scripts that call `mindlink` use it so.
  - An update through the link (351-KRN-0141) on the MacBook Pro, 2026-10-21:

    ```bash
    MINDLINK_EXE=/mnt/c/…/mindlink.exe scripts/link_update.py COM22 --mindlink tools/mindlink/mindlink-exe.sh \
        --mindlink-option=--baud --mindlink-option=460800
    ```

## The converters on WSL

WSL 2 does not see Windows' COM ports. A USB converter reaches WSL through [usbipd-win](https://github.com/dorssel/usbipd-win), and Windows then no longer sees it.

1. **Install usbipd once,** in Windows:
   ```powershell
   winget install usbipd
   ```
2. **Find the converters** (an elevated PowerShell):
   ```powershell
   usbipd list
   ```
   - The FTDI FT232R is `0403:6001`; on the maintainer's PC it was COM4.
   - The WCH CH340 is `1a86:7523`; there it was COM10.
3. **Share each one once,** by its bus ID from the list:
   ```powershell
   usbipd bind --busid <BUSID>
   ```
4. **Attach it to WSL** each time it is plugged in. `--auto-attach` keeps it attached:
   ```powershell
   usbipd attach --wsl --busid <BUSID>
   ```
5. **In WSL,** load the drivers if the port does not appear, and allow your user to open it:
   ```bash
   sudo modprobe ftdi_sio; sudo modprobe ch341
   ls -l /dev/ttyUSB*
   sudo usermod -aG dialout "$USER"   # then log in again; or for now: sudo chmod 666 /dev/ttyUSB0
   ```
6. **On an FTDI port, set the latency timer to 1 ms.** The driver otherwise holds short answers up to 16 ms each:
   ```bash
   echo 1 | sudo tee /sys/bus/usb-serial/devices/ttyUSB0/latency_timer
   ```

## RS-485 wiring

- **Two wires,** A to A and B to B, and the ground between the two machines when they share none. If nothing comes through, swap A and B: makers label them differently.
- **On a long cable,** a 120 Ω resistor across A and B at each end. A short desk cable works without.
- **The line is half-duplex.** The protocol never has two senders. Converters that switch direction by themselves (the FT232R's TXDEN, the CH340 modules) need nothing more.

## Several machines on one line

An RS-485 pair can carry up to 32 standard loads (more with fractional-load converters), so one converter at the master reaches several machines (800-LNK-0026, the protocol's version 2).

- **The wiring:** one pair from machine to machine, A to every A and B to every B, with short stubs to each converter. The 120 Ω resistors go only at the pair's two far ends, however many machines sit between them.
- **Each machine gets an address,** 1 to 247, no two alike:
  - MIND Core: `address=<n>` in `link.conf` (`scripts/build_and_write.sh --link-address=<n>`). `link` logs `[LINK] ADDRESS <n> ON A SHARED LINE` and then answers only frames to it;
  - `mindlink serve --address <n>`.
- **The master names the machine** in each command: `mindlink --address 2 /dev/ttyUSB0 log`. Commands to different machines take turns on the line, as the protocol answers one request at a time.
- **One machine without an address** may stay on the pair, as every machine before version 2 is. Commands without `--address` reach it alone.

```bash
mindlink --address 1 --baud 460800 /dev/ttyUSB0 hello     # the MacBook, address=1 in its link.conf
mindlink --address 2 --baud 460800 /dev/ttyUSB0 log       # a second machine on the same pair
```

Evidence: the host tests below run three addressed slaves and one without an address on a simulated shared line. A real pair's is recorded in 800-LNK-0026 when measured (MC-12.1).

## Two converters back to back

The first test of the line (800-LNK-0004's acceptance), with both converters on one PC and wired to each other:

```bash
mindlink --baud 921600 /dev/ttyUSB1 serve ~/link-srv &        # one converter is the slave
head -c 10M /dev/urandom > /tmp/10M.bin
mindlink --baud 921600 /dev/ttyUSB0 hello
mindlink --baud 921600 /dev/ttyUSB0 put /tmp/10M.bin
mindlink --baud 921600 /dev/ttyUSB0 get 10M.bin /tmp/10M.back
cmp /tmp/10M.bin /tmp/10M.back
```

**What to expect.** A frame takes about 10 bits per byte on the line, so 921 600 baud carries at most about 90 KB/s. Each request waits for its answer, so the result is lower.

What one pair of CH340 RS-485 converters reached (the effector485 cable; [knowledge/20](../../knowledge/20-effector485-line-speed.md)), `mindlink` with its defaults on both ends:
- **Two ends of protocol 3** (800-LNK-0061, 2026-12-16 UTC; 8 KiB frames and the preamble, negotiated):
  - 44.7 KB/s at 460 800 bit/s;
  - 74–80 KB/s at 921 600;
  - 79–90 KB/s at 1 500 000, with more frames sent again;
  - 2 000 000 lost many frames: 23–36 KB/s.
- **An end of protocol 1 on either side,** a `link` or tool not yet updated: 37–38 KB/s at 460 800, and no answer above it, because such converters damage the first byte after the line was idle and that end sends no preamble (800-LNK-0060).

## On a board's UART

Where the only line out is the board's console UART (the PinePhone's, through the headphone jack), `link` takes it from `uart_serial` rather than from `usb_serial` (100000-LNK-0038). `link` itself does not change: it talks `idl/serial.wit` 1.1 to either.

- **The chip:** `uart_serial` drives what `init` lends it, through `mind::dev::Uart`:
  - a 16550 at its ports, a PC's COM1;
  - a PL011's registers, QEMU's `virt`;
  - the kernel's console as a byte channel, where the UART's registers share a page with other devices', as on the A64 (100000-KRN-0222).
- **Receiving:** at the line's interrupt when `init` lends one, a 16550's or a PL011's, and every 2 ms besides, into a 64 KiB queue. The channel's bytes wait in the kernel's own 4 KiB ring.
- **The rate:** a 16550 at ports takes any divisor of its 1.8432 MHz clock, within 3 %. The others keep the rate the firmware left them at, 115200, and refuse another. `mindlink` and `effector485` then run at `--baud 115200`.
- **The console:** the shell cannot share the line, so the console goes as channel 1 (`link-console`, 800-LNK-0019). The boot's first lines, written before `link` answers, reach `effector485`'s console as text (800-LNK-0039).
- **Turned on by** the word `uart` in `link.conf`: `init` then starts `uart_serial` with the console UART, gives `link` its client, and lends the shell no serial line (100000-KRN-0221, the kernel session's part).

## On the POCO C40's own cable

The phone has no UART, and its one USB-C port is the cable to the PC. There MIND Core itself is the USB serial line: `usb_serial` drives the JR510's DWC2 in device mode as a CDC-ACM port (100005-DRV-0152), and `link` takes it as it takes a converter. `idl/serial.wit` 1.2 names it chip 6.

- **Turned on by** U-Boot: on every boot without `usbhost`, it sets the PHY up for the device role right before MIND and marks the DWC2's node `mind,usb-gadget` with the phone's serial number (`tools/jr510_uboot/README.md`). `init` then lends the controller to `usb_serial`, not to `usb_host`.
- **What the PC sees:** a CDC-ACM device with the stock fastboot's IDs, `31ef:4ee0`, and the phone's serial number, so Windows treats it as the device it already shares with WSL. On WSL, `usbipd attach` (as `run-on-phone.sh` does for the fastboot) makes it `/dev/ttyACM0`; Linux's `cdc_acm` binds it by its interface class.
- **The rate** means nothing on USB: `link` sets 460800 and the port keeps it, and `mindlink --baud` may be anything.
- **Shown** on the phone on 2026-12-13 (U-Boot `u-boot.bin` b58423ad…, MIND `claude/100005-DRV-0152-dwc2-gadget` 57301a97e): enumerated at high speed, `mindlink /dev/ttyACM0 hello` and `log` answered, and `reboot` sent the phone back to fastboot by itself. `sh` got "the shell did not answer" from `link` itself, so the line carried it; the test cycle's autorun, which holds the shell in its `sleep`s, is the likely cause, not yet shown.

## MIND Core in QEMU

QEMU's `-device usb-serial` emulates an FTDI FT232, which MIND Core's `usb_serial` drives. With its line on a pseudo-terminal, `mindlink` reaches the `link` service as it would through a converter:

```bash
qemu-system-x86_64 ... -device qemu-xhci,id=xhci -chardev pty,id=link -device usb-serial,bus=xhci.0,chardev=link
# QEMU prints: char device redirected to /dev/pts/N (label link)
mindlink --payload 256 /dev/pts/N hello
```

- **Use `--payload 256` there.** The emulated chip keeps 384 bytes, and QEMU fills it again from the pseudo-terminal only when its main loop wakes for something else. A larger frame then waits half a second or more for its tail.
- **The device is attached only while its chardev is open.** With `-chardev socket,...,server=on`, QEMU attaches the device when a client connects and detaches it when the client leaves. A pseudo-terminal stays open.

## Tests

`tools/mindlink/tests/mindlink.rs` runs `mindlink` against its own `serve`:
- over a pseudo-terminal, the termios path: every command, with 1.5 MB each way;
- over TCP;
- against a stopped server, which must fail in bounded time;
- a tree made, moved and removed, with `ls` at each step; programs started with `serve --run`, their output and exit code, a stop; none started without `--run`.

`tools/mindlink/tests/bus.rs` runs three `mindlink serve` with addresses 1 to 3 and one without, all on one simulated shared line (a TCP hub that repeats each end's bytes to the others): each address is answered by its own slave alone, the one without by itself, an unknown address by none.

`tools/mindlink/tests/effector485.rs` drives [effector485](effector485.md) the same way.

`scripts/host_tests.sh` runs them. They say nothing about a real converter or cable (MC-12.1).
