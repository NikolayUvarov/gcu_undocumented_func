# The MIND Link protocol, versions 1 to 3

Russian: [protocol_RU.md](protocol_RU.md).

**Protocol 3, of 2026-12-17** (800-LNK-0061, the maintainer's decision on 800-LNK-0060's measurements): the ends negotiate their frames when they first talk (section 3b).
- **The hello says 3.** An end of protocol 3 answers 3 to a master of 3, then the master sends NEGOTIATE: version, the preamble, the largest payload, a window. Each end uses the least of both.
- **A preamble byte, 0xFF,** goes before a frame's leading zero where both ends agreed, and on a master's hello always. Some RS-485 converters damage the first byte after an idle line; the preamble takes the damage instead of the zero (section 2).
- **Frames up to 8 KiB** where both agreed; a put or get chooses its chunk up to that (section 3b).
- **A master's first try** is sized to the rate and the frames agreed (section 3).
- **An end of protocol 1** is spoken to as before (section 3b): its hello's answer says 1, so the other end uses 1 KiB frames, protocol 1's waits and no preamble after the hello. This fallback is the maintainer's decision of 2026-12-17, an exception to the rule that keeps no older version of our own interfaces working before the first release (AGENTS.md, section 3). The cable is the way back into machines that update at different times. The fallback goes once every machine runs a `link` of protocol 3.
- **The frame's own version is unchanged:** 1, or 2 with an address. Protocol 3 changes the hello, adds NEGOTIATE, and adds the preamble and the larger frames.

**Additions of 2026-10-20** within version 1:
- paths below the slave's directory, and requests for directories (800-LNK-0010);
- the programs channel (800-LNK-0009);
- two refusal codes.

A slave from before them refuses the new requests with UNSUPPORTED, and a name with `/` with DENIED, so a master can tell. The frame and its version are unchanged.

**Additions of 2026-10-30** within versions 1 and 2: INPUT's payload (800-LNK-0032), the code reserved since version 1. A slave from before it refuses INPUT with UNSUPPORTED, as it did while the code was reserved.

**Additions of 2026-11-29** within versions 1 and 2:
- POLL's answer may carry the slave's uptime, which tells a master that the slave restarted (100004-LNK-0052);
- a refusal code, READ_ONLY (10), for a change where the slave's storage cannot be written (100004-LNK-0053).

What a slave from before does: it answers POLL empty, as it did, and a master takes an empty answer as not told, judging no restart by it. Where it cannot write, it refuses DENIED or IO.

What a master from before does, checked on 2026-11-29 with the bench's effector485 and mindlink of 2026-10-31 (effector485's API 1.0) and with `main` 358aa4ee7's:
- it reads POLL's answer into a buffer of 16 bytes and leaves it, so it takes the new answer as it took the empty one. effector485 has done so since 800-LNK-0020; mindlink sends no POLL;
- it shows a code it does not know as a refusal with its number, `refused (code 10)`, and goes on.

The frame, its version and the hello are unchanged.

**Additions of 2026-12-11** within versions 1 and 2 (205-LNK-0058): HELLO's answer may carry a note after the slave's name, `; ` and then the note, for the master to show. MIND Core's `link` gives `files in memory, gone at the next boot` while its files are on the RAM volume, on a live boot (205-KRN-0346).
- **A slave from before,** or one with nothing to note, gives its name alone, as before.
- **A master from before** shows the note as part of the name and goes on. Checked on 2026-12-11 with mindlink and effector485 of `main` 71de69692: `"mindlink serve on bench; files in memory, gone at the next boot", protocol 1`.

The frame, its version and the other requests are unchanged.

**Version 2, of 2026-10-26** (800-LNK-0026): a frame with the slave's address, so several slaves share one RS-485 line (section 3a). Only the frame's header changes; the channels, requests and answers are version 1's. A line with one slave still uses version 1 frames.

MIND Link connects a development machine to a machine under test over any byte stream (task [800](../../issues/800-mind-link.md)):
- a serial line through USB–RS-485 converters;
- a CDC-ACM port;
- a vendor bulk pipe of the RP2 multi-device.

This page describes the protocol well enough to write a third implementation. The reference implementation is the `no_std` crate [linkproto](../../linkproto/src/lib.rs). Its host tests are in [linkproto/tests/link.rs](../../linkproto/tests/link.rs).

What this page does not cover yet:
- the transports' own settings;
- the RP2 boards' own protocol between them ([800-LNK-0005](../../issues/800-LNK-0005-the-rp2-multi-device-firmware.md)).

## 1. Roles

One end is the **master**, the other the **slave**.

- **Only the master starts an exchange.** It sends a request and waits for the answer.
- **The slave answers each request once** and never sends unasked. A half-duplex line, such as two-wire RS-485, therefore never has two senders.
- **What the slave has to say waits for a request.** Console output and log lines go back in the answer to the master's next console or log request.

Either machine may be the master. The development machine usually is.

## 2. Frames on the line

A frame is:

| Bytes | Field | Meaning |
|---|---|---|
| 1 | version | 1 |
| 1 | channel | what the frame belongs to (section 4) |
| 1 | kind | the request, or the answer (section 5) |
| 1 | flags | 0; ignored by version 1 |
| 2 | seq | sequence number, little-endian: pairs a request with its answer |
| 2 | len | the payload's length, little-endian: at most 1024, or what protocol 3 agreed, at most 8192 |
| len | payload | |
| 4 | crc | CRC-32C of everything before it, little-endian |

**A version 2 frame** has one byte more, the slave's address, after the version:

| Bytes | Field | Meaning |
|---|---|---|
| 1 | version | 2 |
| 1 | address | the slave's, 1 to 247 (section 3a) |
| 7 | channel, kind, flags, seq, len | as in version 1 |
| len | payload | |
| 4 | crc | CRC-32C of everything before it, the address included |

**CRC-32C** is the Castagnoli CRC: reflected polynomial 0x82F63B78, initial value 0xFFFFFFFF, final XOR 0xFFFFFFFF. The CRC of the ASCII string `123456789` is 0xE3069283.

**On the line**, the whole frame is COBS-encoded (Consistent Overhead Byte Stuffing), so it holds no zero byte. A zero byte goes before it and one after it. The one before (since 800-LNK-0039) ends whatever came before the frame: noise, or a console's line on the same UART, which would otherwise spoil the frame.

**The preamble** (protocol 3): one byte 0xFF before the leading zero, so a frame on the line is `FF 00 <COBS> 00`.
- **Why:** the CH340 RS-485 converters of 800-LNK-0060 damaged the first byte after an idle line above 460 800 bit/s, and that byte was the frame's leading zero, so the frame was lost. 0xFF's start bit is its only low bit: a late driver loses it whole, or damages it, and the zero after it arrives whole.
- **Who sends it:** a master on its HELLO, always, since it does not know the other end yet; after it, both ends where NEGOTIATE agreed on it. A slave of protocol 3 sends it from its answer to a hello of protocol 3 on.
- **An end of protocol 1** takes the hello's preamble as a damaged frame and drops it (counting it), and gets no preamble after the hello.

A receiver:
- collects bytes up to a zero byte, then decodes them;
- since protocol 3, drops one byte between zeros without counting it: the preamble, whole or damaged (no frame is shorter than 12 bytes);
- drops the frame, counting it, when any of these hold:
  - the bytes do not decode;
  - the frame is shorter than 12 bytes (13 in version 2);
  - the version is not 1 or 2;
  - in version 2, the address is not 1 to 247;
  - `len` is over the largest payload it takes (1024; 8192 in protocol 3) or does not match the frame's length;
  - the CRC does not match;
- drops everything up to the next zero byte when more than 1 043 bytes come without one (a frame of at most 1 037 bytes takes at most 1 042 once COBS-encoded). A receiver of version 1 alone may drop after 1 042: it drops a version 2 frame anyway. A receiver of protocol 3 drops after 8 239 (a frame of at most 8 205 bytes takes at most 8 238);
- treats a zero byte with nothing before it as nothing, so a sender may send a zero byte first to end any noise on the line.

## 3. Exchanges

**The master:**
1. increases `seq` by 1, wrapping at 65 535 (its first `seq` comes from its clock, so a restarted master's requests do not repeat its old ones);
2. sends the request;
3. waits for a frame with the same `seq` and channel, and its kind with bit 0x80 set;
4. ignores any other frame:
   - a frame without bit 0x80 is its own echo (some RS-485 converters hear what they send);
   - another `seq` is an answer to an earlier try;
5. when no answer comes within its wait, sends the same request again, with the same `seq`, a bounded number of times; each try waits twice as long as the one before, up to 4 s (800-LNK-0033). The wait must exceed a full exchange's time on the line at its speed. The reference implementation's, on a serial line at rate `R` bit/s (800-LNK-0061):
   - **after NEGOTIATE:** two exchanges of the largest frame agreed and a 64-byte answer, each byte 12.5 bit times, each exchange 5 ms more, and 20 ms: 61 ms at 921 600 bit/s with 1 KiB frames, 256 ms with 8 KiB;
   - **with an end of protocol 1:** 200 ms and four 1 KiB frames' time, as before (290 ms at 460 800 bit/s);
   - **the tries:** as many as ride out 20 s of silence, at least 8; with an end of protocol 1, 8;
6. then fails the exchange with a timeout.

**The slave:**
1. ignores frames with bit 0x80 set: they are its own echo;
2. when a request has the same channel, kind, `seq` and payload CRC as the last one it answered, sends its last answer again and does not carry the request out again. An answer lost on the line therefore never makes a write happen twice;
3. otherwise carries the request out and answers with:
   - **an answer:** the request's kind with bit 0x80 set, its channel and `seq`, and the answer's payload;
   - **or a refusal:** kind 0xFF, its channel and `seq`, and a one-byte payload, the code (section 6);
4. may wait a moment before it answers, so that a half-duplex converter turns its line round.

Each request is answered before the next is sent: stop and wait. A transfer's speed is therefore a payload of 1 024 bytes per round trip, or up to 8 192 in protocol 3.

## 3a. Several slaves on one line (version 2)

On a shared line, such as two-wire RS-485 with several machines on its pair, each slave has an **address**, 1 to 247, that its owner gives it: `address=<n>` in MIND Core's `link.conf`, `--address <n>` for `mindlink serve`. No two slaves on a line share one.

- **The master** sends a version 2 request with the slave's address. It takes as the answer only a frame from that address (step 3 above, the address added). It asks one slave at a time: stop and wait holds for the whole line, so there is never more than one sender.
- **A slave with an address** answers only version 2 requests to its own address, with version 2 frames from it. It ignores every other frame: requests to other slaves, and the other slaves' answers.
- **A slave without one,** as every slave before version 2, answers only version 1 frames. It never hears a version 2 frame, so a master that addresses others never wakes it.
  - At most one such slave may be on a shared line, and a master reaches it with version 1 frames.
  - An old master on a line with addressed slaves reaches only that one.
- **A repeated request is per slave.** Each slave keeps its own last answer for a repeated request (step 2), and sees only the requests to it.
- **A slave heard in nothing** (a missing address, a cable cut at it) is a timeout, as on a line of one. It does not stop the others.

## 3b. Negotiation (protocol 3)

1. **The master's HELLO** says `version` 3. Its `max_payload` keeps protocol 1's meaning, at most 1024. The HELLO goes with the preamble.
2. **The slave's answer:**
   - **to a master of 3:** `version` 3 and `max_payload` 1024; from this answer on it sends the preamble;
   - **to a master of 1** (a hello of version 1): `version` 1, `max_payload` 1024 and no preamble, as before. It expects no NEGOTIATE. Its answers stay within 1024 bytes and the master's `max_payload`.
3. **NEGOTIATE (channel 0, kind 4),** from a master whose hello was answered with 3. Request and answer carry each end's own:

   | Bytes | Field | Meaning |
   |---|---|---|
   | 1 | version | 3 |
   | 1 | flags | bit 0: this end takes and sends the preamble |
   | 2 | max_payload | the largest payload this end takes, 64 to 8192, little-endian |
   | 1 | window | the frames this end may have unanswered: 1 (stop and wait) in protocol 3, room for a later version |

   A later version may add bytes; an end leaves the ones it does not know. A payload shorter than 5 bytes, or of a version below 3, is refused with BAD_REQUEST.
4. **Each end uses the least of both:** the version's, `max_payload`'s and `window`'s minimum, and the preamble only when both flags have it. The slave uses them from its NEGOTIATE answer on; the master from that answer on.
5. **An end of protocol 1** answers the HELLO with `version` 1 and refuses NEGOTIATE as an unknown kind (UNSUPPORTED). A master of 3 then sends no NEGOTIATE and speaks protocol 1: frames of at most 1024 bytes, no preamble after the hello, and protocol 1's waits.
6. **A new hello** starts again: a slave forgets what it agreed, and takes the next hello's version.

**What a put or get does with the frames agreed** (the reference implementation): it starts with chunks of the largest agreed, halves the chunk after an exchange that had to be sent again, and doubles it back after 16 clean ones, never below 1 KiB (or the largest agreed, if smaller). On a line that damages bytes, a lost large frame costs more than a lost small one; the halving keeps a transfer going where 8 KiB frames would be lost again and again. Other answers (the log, a run's output, a listing, the console) fill up to the largest agreed.

**The CRC's strength for 8 KiB.** CRC-32C detects every error of up to 3 bits (Hamming distance 4) in frames of up to 2^31 bits, and every burst of up to 32 bits, by its published properties (Koopman, 2002); its distance 6 holds only up to 5 243 bits, which 1 KiB frames already pass. So 8 KiB frames have the same guarantees as 1 KiB ones. A damaged frame that passes the CRC is about 1 in 2^32 of the damaged frames, whatever their size. A put and a get also check the whole file by SHA-256. The limit is chosen by the measured damage instead (800-LNK-0061, knowledge/20): on the CH340 pair a lost frame costs its whole length, and above 8 KiB the gain per frame is small.

## 4. Channels

| Channel | Name | Carries |
|---|---|---|
| 0 | control | hello, poll, negotiate |
| 1 | console | console bytes both ways |
| 2 | files | put, get, list, stat, delete |
| 3 | log | the slave's system log |
| 4 | input | keyboard and mouse events for the slave's machine (800-LNK-0032) |
| 5 | programs | programs the slave starts for the master, and their output |

## 5. Requests

Numbers are little-endian. A name is a path below the slave's directory: UTF-8, 1 to 255 bytes in all.
- **Its parts** are joined by single `/`. Each part:
  - holds no `\`, `:` or control character;
  - is neither empty, nor `.`, nor `..`.
- **So it never leaves the directory:** no leading `/`, no `..`, no drive or volume.

The slave refuses any other name with DENIED. Before the additions of 2026-10-20, a name was one part.

### Control (channel 0)

**HELLO (1).**
- Request: `version u8` (3; 1 from a master of protocol 1), `role u8 = 0` (master), `max_payload u16`, then the master's name (optional).
- Answer: `version u8`, `role u8 = 1` (slave), `max_payload u16`, then the slave's name (optional).
  - Since the additions of 2026-12-11, a note may follow the name: `; ` and then the note, as `MIND Core link; files in memory, gone at the next boot`. A master shows it apart from the name.
  - The name and the note are 64 bytes at most together, what masters read. A slave gives a note whole or not at all.
- `max_payload` is 64 to 1024; a slave takes a smaller one as 64. Each end then sends payloads no larger than the smaller `max_payload`, until NEGOTIATE agrees on more (section 3b). A master may announce less than it can take, for a line that loses bytes or a converter with a small buffer.
- `version` in the answer: 3 to a master of protocol 3, else 1 (section 3b).

**NEGOTIATE (4)** (protocol 3): section 3b.

**POLL (2).** The line is alive.
- Request: empty.
- Answer: empty, or since the additions of 2026-11-29 `uptime_ms u64`, the milliseconds since the slave's machine started. A master takes the first 8 bytes, and leaves any after them to a later addition.
- An uptime lower than the last one the same slave gave means its machine restarted.
- MIND Core's `link` gives the kernel's clock. `mindlink serve` gives its host's: Linux's `/proc/uptime`, Windows' tick count.

**REBOOT (3)** (800-LNK-0012). Empty request, empty answer. The slave's machine restarts once the answer is out.
- MIND Core's `link` does so through the lifecycle client `init` grants it, and refuses DENIED without it. It asks no word of `link.conf` (801-LNK-0044); `init` grants the client only with `dev` there (800-KRN-0139).
- `mindlink serve` refuses it with UNSUPPORTED.

### Files (channel 2)

**Put.** A file is sent in order from offset 0 and checked by SHA-256 at the end.

**PUT_OPEN (10).**
- Request: `size u64`, then the name.
- Answer: `resume u64`.
- `resume` is how much the slave holds already:
  - an earlier put of the same name and size was interrupted: the bytes it received;
  - otherwise 0, and the slave starts the file afresh, dropping any unfinished put.
- The master continues from `resume`, hashing the first `resume` bytes from its own copy.

**PUT_DATA (11).**
- Request: `offset u64`, then the data.
- `offset` must equal the bytes received so far, and the data must not pass `size`; otherwise BAD_REQUEST.
- Empty answer.

**PUT_CLOSE (12).**
- Request: the file's SHA-256 (32 bytes).
- Empty answer when the slave received `size` bytes whose SHA-256 is this one: the file is kept.
- Otherwise the slave refuses with MISMATCH and does not keep the file.

**Get.** A file is read in order from offset 0 and checked by SHA-256 at the end.

**GET_OPEN (13).**
- Request: the name.
- Answer: `size u64`. NOT_FOUND when there is no such file.

**GET_DATA (14).**
- Request: `offset u64`, `max u16`.
- `offset` must equal the bytes sent so far and be below `size`.
- Answer: 1 to `max` bytes of the file from `offset`.

**GET_CLOSE (15).**
- Empty request.
- Answer: the SHA-256 of the bytes the slave sent. The master compares it with its own.

**The others:**

| Request | Payload | Answer |
|---|---|---|
| LIST (16) | `cursor u32`, 0 for the first page | `next u32` (0xFFFFFFFF at the end), then lines `name<TAB>size<LF>`: the files at the directory's top |
| STAT (17) | the name | `size u64`, then its SHA-256 (32 bytes); the master skips a put of the same bytes |
| DELETE (18) | the name of a file | empty |

**A put into a directory that is missing** is refused at PUT_OPEN with NOT_FOUND. A put whose name is a directory is refused with EXISTS.

**Directories** (800-LNK-0010):

| Request | Payload | Answer |
|---|---|---|
| MKDIR (19) | the name | empty. Missing parents are made too; a directory that exists is no error; a file of that name is EXISTS |
| MOVE (21) | `flags u8` (bit 0: replace), `from_len u8`, the name moved, then its new name | empty. A file or a whole directory. A file at the new name is replaced only with bit 0, a directory never (EXISTS). A missing parent of the new name is NOT_FOUND; a directory moved into itself, DENIED |
| RMDIR (22) | `flags u8` (bit 0: recursive), the name | empty. Without bit 0, only an empty directory (NOT_EMPTY otherwise); with it, the directory and everything in it. A file is DENIED |
| LIST_DIR (23) | `cursor u32`, then the directory's name, none for the top | as LIST, for that directory: its files, and its directories, whose names end in `/` and whose size is 0 |

### Console (channel 1)

**CONSOLE (20).**
- Request: bytes typed at the master's end, possibly none.
- Answer: the slave's console output since the last answer, at most `max_payload` bytes.
- The master sends it as often as it wants output, an empty request included.

### Log (channel 3)

**LOG (30).**
- Request: `cursor u64`: 0 from the start of the log, else the `next` of the last answer.
- Answer: `next u64`, then the log's text from `cursor`, whole lines.
- What the cursor counts is the slave's: `mindlink serve` counts bytes of its log file, MIND Core's `link` the system log's sequence numbers. The master only hands it back.
- The master asks again from `next`. An answer with no text means nothing new yet.

### Programs (channel 5)

The slave starts a program from its directory for the master, keeps its output and tells its end (800-LNK-0009).
- **On MIND Core** with no word in `link.conf` (801-LNK-0044), through the loader as an application starts one (800-KRN-0132).
  - A name of one part without `.` (`wifi`, `netcheck`) is a built-in program from the volume's root (800-LNK-0012).
  - The programs get the network, the Wi-Fi station and the system monitor where they ask for them and `init` granted `link` those.
- **`mindlink serve`** only with `--run`. Without it, RUN is refused with DENIED.

| Request | Payload | Answer |
|---|---|---|
| RUN (50) | `name_len u8`, the program's name, then its arguments (UTF-8, the rest) | `run u32`, `pid u64`: the run's number, and the program's process |
| OUTPUT (51) | `run u32`, `cursor u64` | `state u8`, `exit u32`, `from u64`, then output from offset `from` |
| STOP (52) | `run u32` | empty: the program is ended |
| RUNS (53) | `cursor u32` | `next u32`, then lines `run<TAB>pid<TAB>state<TAB>name<LF>`, `state` one of `running`, `ended`, `stopped`, `faulted` |
| COMMAND (54) | one line for the slave's shell, UTF-8, at most 240 bytes, no control characters | `run u32`: a run whose output and end OUTPUT reads (800-LNK-0015) |
| REPLACE (55) | `unit_len u8`, the service's name (at most 16 bytes), then a file's name under the store (at most 64 bytes; empty: its boot image) | empty: the service was started again from it, unverified (800-LNK-0016; MIND Core: `init`'s lifecycle client, `init.wit` 1.6 `replace`) |

- **Output** is counted from the program's start.
  - The slave keeps the last part of it: at least 16 KiB on MIND Core, 64 KiB in `mindlink serve`.
  - `from` is the cursor, or more when the bytes from the cursor are no longer kept.
  - The master asks again from `from` plus the bytes it got.
- **`state`:** 0 running, 1 ended, 2 stopped, 3 ended by a fault.
  - Once the state is not 0, an answer with no bytes means there is no more output.
- **`exit`:** the program's exit code; for state 3, the fault's vector; 0xFFFFFFFF while unknown.
  - MIND Core's `link` learns it from the loader, which watches the program for it (800-KRN-0138). With an older loader it stays unknown.
- **A run's number** is the slave's, and a restarted slave starts new numbers. A run it does not know is NOT_FOUND.
- **COMMAND** runs a line in the slave's shell.
  - The shell's answer is the run's output, and its end is the run's end: exit 0, or 1 with the shell's reason when it refused or failed the line.
  - `mindlink serve --run` runs the line with `sh -c`.
  - MIND Core's `link` logs the whole line, as `[LINK] COMMAND <run>: <line>`. The one exception is the secret `tpm seal` takes, which is never logged.
  - MIND Core's `link` passes it to the shell's `run` (`idl/shell.wit`) through the client of the shell `init` grants it (800-KRN-0148), and answers DENIED without one.
- **STOP** is refused with UNSUPPORTED where the slave cannot end a program. MIND Core's `link` asks the loader, which ends only the programs it started for `link` (800-KRN-0138).

### Input (channel 4)

**INPUT (40)** (800-LNK-0032): events for the slave's machine, as its own keyboard would give them.

| Request | Payload | Answer |
|---|---|---|
| INPUT (40) | 1 to 64 events, each a `u64`: an input word as MIND Core's `common/abi.rs` `input_event` builds it | `posted u32`: how many were posted, in order |

- **The word**, by bits:
  - 0–7: the legacy byte, the PS/2 scan code that completed the key;
  - 8–23: the key (`KEY_*`);
  - 24–31: the modifiers held (`MOD_*`);
  - 32: pressed;
  - 40–63: the character (Unicode; 0: none).
- **A word of 0** is the attention key: the focus goes back to the shell, as Ctrl+Z from a keyboard does.
- **A pointer event** is a word whose key is `KEY_POINTER` (`pointer_event`, `pointer_absolute`). It goes in the same list. The master's commands for it come later.
- **How the master builds the words.** `mindlink` and `effector485` press the keys as PS/2 set 1 scan codes and let MIND Core's own decoder (`libmind/src/keys.rs`) make the words:
  - a modifier's press and its release each give a word;
  - another key's press gives a word with its scan code as the legacy byte, its release none.

  So a key over the link is the event QEMU's `sendkey` of that key gives. The decoder keeps the US layout and never switches it: the machine's own layout is its keyboard driver's.
- **What the slave does.** It posts each word as its keyboard driver does. MIND Core's `link`:
  - posts them through `SYSCALL_INPUT_EVENT`, with the input capability `init` gives it (800-KRN-0191). It logs `[LINK] INPUT: <n> EVENTS FROM THE MASTER`;
  - refuses DENIED without the capability, posting none, and logs the refusal.
- **A payload** that is empty, longer than 64 words, or not whole words is BAD_REQUEST. At a smaller payload agreed in the hello, a frame holds fewer words.
- **`mindlink serve`** refuses INPUT with UNSUPPORTED: it posts no input on its machine.

## 6. Refusal codes

| Code | Name | When |
|---|---|---|
| 1 | NOT_FOUND | no such file |
| 2 | DENIED | the name is not allowed, or the slave does not allow the request |
| 3 | IO | the slave's storage failed |
| 4 | MISMATCH | a put's SHA-256 or size does not match |
| 5 | BAD_REQUEST | a payload too short, an offset out of order, no put or get open |
| 6 | BUSY | the slave cannot do it now |
| 7 | UNSUPPORTED | an unknown channel or kind, or a request this slave does not serve |
| 8 | NOT_EMPTY | a directory to remove without `recursive` holds something |
| 9 | EXISTS | something of that name is in the way |
| 10 | READ_ONLY | a change where the slave's storage cannot be written: its volume is read-only, or holds no directory for it that could be made (the additions of 2026-11-29; a slave from before says DENIED or IO). A name or a grant that does not allow the change is still DENIED |

## 7. What the protocol does not do

The protocol makes no claims beyond these:
- **No security:** no authentication and no encryption. It is for a cable between the maintainer's machines.
  - A slave serves files only in its own directory: no name leaves it.
  - On MIND Core, what a master may do is what `init` grants the link service (800-LNK-0003, 801-LNK-0044): the cable is physical access to the machine, and no word in `link.conf` narrows it ([mindlink, "What the cable may do on MIND Core"](mindlink.md#what-the-cable-may-do-on-mind-core)). `vfs_server` keeps its files inside `data/link/` whatever it checks.
  - Whoever holds the cable runs programs as that end allows: on MIND Core with an application's grants and those `init` gave `link` to lend; under `mindlink serve` only with `--run`, as the user who serves.
- **An address is no identity:** any machine on the pair may answer for any address, and hears every frame on it. The address only keeps honest slaves from talking over each other.
- **No integrity against an attacker:** the CRC and SHA-256 catch noise on the line, not an end that lies.
- **No guarantees from tests:** the host tests exercise a simulated line that loses, damages, repeats and echoes bytes. They are evidence for that line, not for a real one. A real line's evidence is recorded in the task that tests it.
