#![no_std]
#![no_main]
// Ring 3 USB mass storage class driver: of the mass storage interfaces usb_host gives it (idl/usb.wit; its client with
// the storage badge in SLOT_DEV0 can claim only such interfaces, issue 164) the disk the system was started from, else
// the first with a medium (000-DRV-0179), Bulk-Only Transport, SCSI READ(10), WRITE(10) and SYNCHRONIZE CACHE(10); MODE
// SENSE(6) tells a write-protected medium and, in its caching page, whether the write cache is on (mode.rs): a flush
// with it off is answered done with no command, and one the device refuses or does not answer is answered failed, each
// said once (307-DRV-0055). Writes only for clients with the write badge (mind::block_protocol). A device that only
// missed a transfer is claimed again and the command repeated (reads and rewrites of the same data are idempotent,
// MC-6.6). One that came back (enumerated again, through usb_host started again, or saying its medium changed) may hold
// another medium: the command fails, and `returned` tells block::serve, which ends this instance for a fresh one, so
// every client attaches again (000-DRV-0058); one of another capacity is not used. A refused command is explained by
// REQUEST SENSE in the log; a lost device, its return and a reset it reports are logged (211-DRV-0019).
mod inquiry;
mod mode;
mod recovery;

use mind::abi::{BootInfo, BootVolume, BLOCK_KIND_USB, SLOT_DEV0, VOLUME_GPT, VOLUME_MBR};
use mind::block::{self, Driver, DriverError, Outcome};
use mind::ipc::Endpoint;
use mind::partition;
use mind::sys::Error;
use mind::usb::Host;
use recovery::{Again, Answer, Claim, Found, Port, Verdict, Why};

const CBW: usize = 0; const CSW: usize = 64; const DATA: usize = 4096; // in the buffer lent to usb_host
const PROBE: usize = 512; // probes and sense data: never where a write's data waits for a retry
const CLAIM_TRIES: usize = 20; // usb_host may still be setting the device up
// Why a disk is this driver's (000-DRV-0179).
const STARTED: &str = ", THE DISK THE SYSTEM WAS STARTED FROM";
const NOT_HERE: &str = ", THE FIRST: NO USB DISK IS THE ONE THE SYSTEM WAS STARTED FROM";
const UNNAMED: &str = ", THE FIRST: THE FIRMWARE NAMED NO PARTITION THE SYSTEM WAS STARTED FROM";

// The claimed interface and its Bulk-Only Transport state. `peer`: usb_host's instance ended since the claim, so its
// handle may name another device in the new one. `left`: the claim said that the last owner ended while it held it.
struct Bot { handle: u32, number: u8, out: u8, input: u8, tag: u32, vendor: u16, product: u16, peer: bool, left: bool }

impl Bot {
    // A transfer that found the interface gone.
    fn lost(&mut self, error: Error) -> Cycle { self.peer |= matches!(error, Error::Peer); Cycle::Gone }
}

// `why`: this disk and not another; `lost`: the device stopped answering and was not claimed again; `returned`: a device
// came back, and no command runs on it here (000-DRV-0058); `seen`: refusals already logged; `cache`: the caching
// page's WCE, None without one;
// `denied`: the device refused the command `run` last ran (CHECK CONDITION), `sensed` its sense; `said`: the flush lines
// already said; `refused`: SYNCHRONIZE CACHE refused as not supported, until the driver restarts (block.wit 2.2, 307-STO-0055).
struct Storage { host: Host, bot: Bot, sectors: u64, protected: bool, why: &'static str, lost: bool, returned: bool, seen: [(u8, Sense); SEEN], seen_count: usize, retried: usize, cache: Option<bool>, denied: bool, sensed: Option<Sense>, said: u8, refused: bool, model: ([u8; 25], usize) }

// Off: the Ryzen's boot stick behind a JMicron JM20329 lost the next command after every all-pages ask longer than the
// header, at 192 bytes and at the length the header named alike (bench-54, 2026-11-28); so the cache is not asked and
// every flush is sent (307-DRV-0055).
const ASK_CACHING_PAGE: bool = false;

// The kinds of flush line, each said once (307-DRV-0055).
const DONE: u8 = 1; const NO_CACHE: u8 = 2; const REFUSED: u8 = 4; const UNANSWERED: u8 = 8;
fn first(said: &mut u8, kind: u8) -> bool { let first = *said & kind == 0; *said |= kind; first }

// How a BOT cycle ended: done with the bytes moved, refused by the device (CHECK CONDITION), or the interface is gone.
enum Cycle { Done(usize), Refused, Gone }

// One BOT cycle: CBW on bulk OUT, data in or out at `at` (already there when sent), CSW on bulk IN.
fn bot_cycle(host: &mut Host, bot: &mut Bot, command: &[u8], length: usize, send: bool, at: usize) -> Cycle {
    bot.tag = bot.tag.wrapping_add(1);
    let cbw = &mut host.buffer_mut()[CBW..CBW + 31];
    cbw.fill(0);
    cbw[..4].copy_from_slice(b"USBC"); cbw[4..8].copy_from_slice(&bot.tag.to_le_bytes()); cbw[8..12].copy_from_slice(&(length as u32).to_le_bytes());
    cbw[12] = if length > 0 && !send { 0x80 } else { 0 }; cbw[14] = command.len() as u8; cbw[15..15 + command.len()].copy_from_slice(command);
    if let Err(error) = host.bulk(bot.handle, bot.out, CBW, 31) { return bot.lost(error); }
    let moved = if length == 0 { 0 } else {
        match host.bulk(bot.handle, if send { bot.out } else { bot.input }, at, length) {
            Ok(moved) => moved,
            Err(error @ (Error::NotFound | Error::Peer)) => return bot.lost(error),
            Err(_) => 0, // a stalled data stage still ends with a CSW
        }
    };
    if let Err(error) = host.bulk(bot.handle, bot.input, CSW, 13) { return bot.lost(error); }
    let status = &host.buffer()[CSW..CSW + 13];
    if &status[..4] != b"USBS" || status[4..8] != bot.tag.to_le_bytes() { return Cycle::Gone; }
    match status[12] { 0 => Cycle::Done(moved), 1 => Cycle::Refused, _ => Cycle::Gone } // 2, a phase error: start over
}

// What REQUEST SENSE says about a refusal: the sense key, ASC and ASCQ.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Sense { key: u8, asc: u8, ascq: u8 }
impl Sense {
    fn attention(self) -> bool { self.key == 6 }
    fn reset(self) -> bool { self.key == 6 && self.asc == 0x29 }
    fn changed(self) -> bool { self.key == 6 && self.asc == 0x28 }
    fn meaning(self) -> &'static str {
        match (self.key, self.asc) {
            (6, 0x29) => " (THE DEVICE WAS RESET)", (6, 0x28) => " (THE MEDIUM MAY HAVE CHANGED)", (6, _) => " (UNIT ATTENTION)",
            (5, 0x20) => " (NOT SUPPORTED)", (5, _) => " (ILLEGAL REQUEST)", (2, _) => " (NOT READY)", (3, _) => " (MEDIUM ERROR)",
            (4, _) => " (HARDWARE ERROR)", (7, _) => " (WRITE PROTECTED)", _ => "",
        }
    }
}

fn sense(host: &mut Host, bot: &mut Bot) -> Option<Sense> {
    match bot_cycle(host, bot, &[0x03, 0, 0, 0, 18, 0], 18, false, PROBE) {
        Cycle::Done(n) if n >= 14 => { let b = &host.buffer()[PROBE..PROBE + 14]; Some(Sense { key: b[2] & 0x0F, asc: b[12], ascq: b[13] }) }
        _ => None,
    }
}

// The fixed-format sense's information field (bytes 3 to 6) when its VALID bit is set: for a READ or WRITE, the first
// sector the device could not do. Read from the last REQUEST SENSE's answer.
fn information(host: &Host) -> Option<u32> {
    let b = &host.buffer()[PROBE..PROBE + 7];
    (b[0] & 0x80 != 0).then(|| u32::from_be_bytes([b[3], b[4], b[5], b[6]]))
}

// A sense in a log line, and the sector it names.
struct Said(Option<Sense>);
impl core::fmt::Display for Said {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self.0 { Some(s) => write!(f, "KEY {:X} ASC {:02X} ASCQ {:02X}{}", s.key, s.asc, s.ascq, s.meaning()), None => f.write_str("NOT READ") }
    }
}
struct At(Option<u32>);
impl core::fmt::Display for At {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result { match self.0 { Some(n) => write!(f, "{}", n), None => f.write_str("NOT SAID") } }
}

// A READ(10) or WRITE(10)'s first sector and count, for the log.
fn extent(command: &[u8]) -> Option<(u32, u16)> {
    matches!(command[0], 0x28 | 0x2A).then(|| (u32::from_be_bytes([command[2], command[3], command[4], command[5]]), u16::from_be_bytes([command[7], command[8]])))
}

fn name(operation: u8) -> &'static str {
    match operation { 0x00 => "TEST UNIT READY", 0x1A => "MODE SENSE", 0x25 => "READ CAPACITY", 0x28 => "READ", 0x2A => "WRITE", 0x35 => "SYNCHRONIZE CACHE", _ => "A COMMAND" }
}

// The interface usb_host just gave and its bulk endpoints, if it is SCSI over Bulk-Only (08/06/50).
fn bulk_only(handle: u32, info: &mind::usb::Interface) -> Option<Bot> {
    let out = info.endpoints().iter().find(|e| e.is_bulk() && !e.is_in()).map(|e| e.address);
    let input = info.endpoints().iter().find(|e| e.is_bulk() && e.is_in()).map(|e| e.address);
    let (6, 0x50, Some(out), Some(input)) = (info.subclass, info.protocol, out, input) else { return None };
    Some(Bot { handle, number: info.number, out, input, tag: 0, vendor: info.vendor, product: info.product, peer: false, left: info.left })
}

// The next mass storage interface that is SCSI over Bulk-Only, in up to CLAIM_TRIES tries 100 ms apart.
fn claim(host: &mut Host) -> Option<Bot> {
    for attempt in 0..CLAIM_TRIES {
        match host.claim() {
            Ok((handle, info)) => {
                if let Some(bot) = bulk_only(handle, &info) { return Some(bot); }
                let _ = host.release(handle);
            }
            Err(_) => if attempt + 1 < CLAIM_TRIES { mind::time::sleep(100); },
        }
    }
    None
}

// What the device said while it became ready.
struct Capacity { sectors: u64, reset: bool, changed: bool }

// Reset recovery (Bulk-Only Transport 5.3.4): the interface waits for a command again, whatever it was in the middle of,
// and both sides count its packets from the start. With the reset alone a real stick stayed silent (000-DRV-0181). The
// first request a gone device refuses ends it; one that knows no such reset still has its endpoints cleared.
fn restart(host: &mut Host, bot: &Bot) -> Result<(), Error> {
    for (kind, request, index) in recovery::reset_requests(bot.number, bot.input, bot.out) {
        match host.control(bot.handle, kind, request, 0, index, 0) { Ok(_) | Err(Error::Invalid) => {} Err(error) => return Err(error) }
    }
    Ok(())
}

// TEST UNIT READY until ready (REQUEST SENSE after each refusal), then READ CAPACITY(10); 512-byte sectors required.
// Says too whether the device reported a reset, or that its medium may have changed. A device whose last owner ended
// while it held it, and whose port usb_host did not reset, gets the class's reset first: that owner may have been in the
// middle of a command (000-DRV-0180), and an answer that never comes costs usb_host's 30 s. One that does not answer is
// reset so once and asked again.
fn capacity(host: &mut Host, bot: &mut Bot) -> Option<Capacity> {
    let (mut reset, mut changed, mut restarted) = (false, false, false);
    if core::mem::take(&mut bot.left) {
        let done = restart(host, bot);
        mind::println!("[USB] STORAGE: {:04X}:{:04X} WAS HELD BY A DRIVER THAT ENDED: THE CLASS'S RESET BEFORE ITS FIRST COMMAND{}", bot.vendor, bot.product, if done.is_ok() { "" } else { ", WHICH IT DID NOT ANSWER" });
    }
    for _ in 0..5 {
        match bot_cycle(host, bot, &[0x00, 0, 0, 0, 0, 0], 0, false, PROBE) {
            Cycle::Done(_) => break,
            Cycle::Refused => if let Some(said) = sense(host, bot) { reset |= said.reset(); changed |= said.changed(); },
            Cycle::Gone => {
                if restarted || restart(host, bot).is_err() { return None; }
                restarted = true;
            }
        }
        mind::time::sleep(50);
    }
    let Cycle::Done(_) = bot_cycle(host, bot, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], 8, false, PROBE) else { return None };
    let reply = &host.buffer()[PROBE..PROBE + 8];
    let last = u32::from_be_bytes(reply[..4].try_into().unwrap()) as u64; let size = u32::from_be_bytes(reply[4..8].try_into().unwrap());
    (size == 512).then_some(Capacity { sectors: last + 1, reset, changed })
}

// Whether this disk holds the partition the loader read the system from.
fn booted(host: &mut Host, bot: &mut Bot, sectors: u64, boot: &BootVolume) -> bool {
    let table = partition::read_table(sectors, &mut |lba, out| {
        let at = (lba as u32).to_be_bytes();
        let done = matches!(bot_cycle(host, bot, &[0x28, 0, at[0], at[1], at[2], at[3], 0, 0, 1, 0], partition::SECTOR, false, DATA), Cycle::Done(partition::SECTOR));
        if done { out.copy_from_slice(&host.buffer()[DATA..DATA + partition::SECTOR]); }
        done
    });
    partition::boot_disk(&table, boot.start, boot.sectors, &boot.signature)
}

// usb_host as recovery::reclaim looks through it.
struct Claims<'a> { host: &'a mut Host }

impl Port<Bot> for Claims<'_> {
    fn claim(&mut self) -> Claim<Bot> {
        match self.host.claim() {
            Ok((handle, info)) => Claim::Interface(handle, bulk_only(handle, &info)),
            // A new instance without our buffer, or none running: Host attaches the buffer at the next claim.
            Err(Error::Invalid | Error::Peer) => Claim::NewHost,
            Err(_) => Claim::None,
        }
    }
    fn release(&mut self, handle: u32) { let _ = self.host.release(handle); }
    fn ready(&mut self, bot: &mut Bot) -> Option<u64> { capacity(self.host, bot).map(|c| c.sectors) }
    fn pause(&mut self) { mind::time::sleep(100); }
}

const SEEN: usize = 16;
const RETRY_LINES: usize = 64; // tries again logged in a boot; a device that needs more is failing anyway

impl Storage {
    fn probe(boot: &BootVolume) -> Option<Self> {
        let mut host = Host::new(Endpoint(SLOT_DEV0)).ok()?;
        // The disk the system was started from (000-DRV-0179), else the first with a medium. The others, and one without a
        // medium (a card reader with no card, an empty bay), stay claimed, so the next claim gives the next device rather
        // than this one again (211-DRV-0035: the MacBook Pro's dock).
        let named = matches!(boot.kind, VOLUME_MBR | VOLUME_GPT);
        let mut first = None;
        let (mut bot, sectors, why) = loop {
            // None for 2 s: every device had its time to be set up.
            let Some(mut bot) = claim(&mut host) else { let (bot, sectors) = first?; break (bot, sectors, NOT_HERE) };
            // Its last owner ended while it held it, perhaps in the middle of a command: set up anew, as Linux's driver does
            // first after an error (000-DRV-0181). It is claimed again within `claim`'s tries.
            if bot.left && host.reset(bot.handle).is_ok() {
                mind::println!("[USB] STORAGE: {:04X}:{:04X} WAS HELD BY A DRIVER THAT ENDED: ITS PORT IS RESET BEFORE ANYTHING IS ASKED OF IT", bot.vendor, bot.product);
                continue;
            }
            match capacity(&mut host, &mut bot) {
                Some(found) => { // a reset at power-on is expected
                    if !named { break (bot, found.sectors, UNNAMED); }
                    if booted(&mut host, &mut bot, found.sectors, boot) { break (bot, found.sectors, STARTED); }
                    mind::println!("[USB] STORAGE: {:04X}:{:04X}, {} SECTORS, IS NOT THE DISK THE SYSTEM WAS STARTED FROM; THE NEXT DEVICE", bot.vendor, bot.product, found.sectors);
                    first.get_or_insert((bot, found.sectors));
                }
                None => mind::println!("[USB] STORAGE: {:04X}:{:04X} HAS NO MEDIUM OR IS NOT READY; THE NEXT DEVICE", bot.vendor, bot.product),
            }
        };
        // Its name for the installer's list (352-DRV-0118); a disk that gives none is served all the same.
        let model = match bot_cycle(&mut host, &mut bot, &inquiry::COMMAND, inquiry::LENGTH, false, PROBE) {
            Cycle::Done(n) => inquiry::model(Some(&host.buffer()[PROBE..PROBE + n.min(inquiry::LENGTH)])),
            refused => {
                let sense = if matches!(refused, Cycle::Refused) { sense(&mut host, &mut bot) } else { None };
                mind::println!("[USB] STORAGE: INQUIRY {}: THE DISK'S MODEL IS NOT KNOWN; THE SENSE {}", if matches!(refused, Cycle::Refused) { "REFUSED" } else { "NOT ANSWERED" }, Said(sense));
                inquiry::model(None)
            }
        };
        // MODE SENSE(6), all pages (mode.rs): WP from the 4-byte header, as before 307-DRV-0055; with ASK_CACHING_PAGE, then
        // the length it names, for WCE. A device that does not answer is taken as writable, its cache as unknown: a write
        // it refuses fails anyway, and a flush is sent.
        let mut header = [0u8; mode::HEADER];
        if let Cycle::Done(n) = bot_cycle(&mut host, &mut bot, &mode::all_pages(mode::HEADER), mode::HEADER, false, PROBE) {
            if n >= mode::HEADER { header.copy_from_slice(&host.buffer()[PROBE..PROBE + mode::HEADER]); }
        }
        let protected = mode::protected(&header).unwrap_or(false);
        let whole = mode::whole(&header);
        let cache = if !ASK_CACHING_PAGE || header == [0; mode::HEADER] || whole <= mode::HEADER { None } else {
            match bot_cycle(&mut host, &mut bot, &mode::all_pages(whole), whole, false, PROBE) {
                Cycle::Done(n) => mode::write_cache(&host.buffer()[PROBE..PROBE + n.min(whole)]),
                _ => None,
            }
        };
        Some(Self { host, bot, sectors, protected, why, lost: false, returned: false, seen: [(0, Sense { key: 0, asc: 0, ascq: 0 }); SEEN], seen_count: 0, retried: 0, cache, denied: false, sensed: None, said: 0, refused: false, model })
    }

    // A refusal in the log, each kind once (211-DRV-0019).
    fn refused(&mut self, operation: u8, sense: Option<Sense>) {
        let Some(sense) = sense else { mind::println!("[USB] STORAGE: {} REFUSED, NO SENSE DATA", name(operation)); return };
        if self.seen[..self.seen_count].contains(&(operation, sense)) { return; }
        if self.seen_count < SEEN { self.seen[self.seen_count] = (operation, sense); self.seen_count += 1; }
        mind::println!("[USB] STORAGE: {} REFUSED: SENSE KEY {:X} ASC {:02X} ASCQ {:02X}{}{}", name(operation), sense.key, sense.asc, sense.ascq, sense.meaning(),
                       if operation == 0x35 && sense.key == 5 { "; A FLUSH CANNOT EMPTY THE DEVICE'S CACHE" } else { "" });
    }

    // A refused READ or WRITE tried again while its sense allows it (000-DRV-0115). Its data is still at `at`: probes and
    // sense data use PROBE (211-DRV-0019). Every try again is logged, with the sectors and what the device said.
    fn again(&mut self, command: &[u8], length: usize, send: bool, at: usize, first: Option<Sense>) -> Result<usize, DriverError> {
        let Some(extent) = extent(command) else { return Err(DriverError::Io) };
        let mut last = first;
        let mut info = information(&self.host);
        for tried in 1.. {
            let decision = match last { Some(s) => recovery::again(s.key, s.asc, s.ascq, tried), None => Again::GiveUp };
            let Again::After(pause) = decision else {
                self.retry_line(command[0], extent, tried - 1, last, info, false);
                return Err(DriverError::Io);
            };
            if pause > 0 { mind::time::sleep(pause as usize); }
            match bot_cycle(&mut self.host, &mut self.bot, command, length, send, at) {
                Cycle::Done(moved) => { self.retry_line(command[0], extent, tried, last, info, true); return Ok(moved); }
                Cycle::Refused => { last = sense(&mut self.host, &mut self.bot); info = information(&self.host); }
                Cycle::Gone => { self.retry_line(command[0], extent, tried, last, info, false); return Err(DriverError::Io); }
            }
        }
        Err(DriverError::Io)
    }

    // What became of a refused READ or WRITE: done on a try again, or given up; the first RETRY_LINES of a boot.
    fn retry_line(&mut self, operation: u8, (lba, count): (u32, u16), tries: usize, sense: Option<Sense>, info: Option<u32>, done: bool) {
        self.retried += 1;
        if self.retried > RETRY_LINES { return; }
        mind::println!("[USB] STORAGE: {} OF {} SECTORS AT {}: {} AFTER {} TRIES AGAIN; THE LAST SENSE {}, ITS SECTOR {}{}", name(operation), count, lba,
                       if done { "DONE" } else { "GIVEN UP" }, tries, Said(sense), At(info),
                       if self.retried == RETRY_LINES { "; FURTHER ONES THIS BOOT NOT LOGGED" } else { "" });
    }

    // A device that came back: the command that found it is not run, and `returned` reports it (000-DRV-0058).
    fn came_back(&mut self, why: Why, operation: u8) -> Result<usize, DriverError> {
        mind::println!("[USB] STORAGE: {}: IT MAY HOLD ANOTHER MEDIUM, SO {} IS NOT RUN ON IT; A FRESH DRIVER INSTANCE CLAIMS IT", why.text(), name(operation));
        self.returned = true;
        Err(DriverError::Gone)
    }

    // A command. A refusal is explained in the log and, after a unit attention other than a medium change, the command is
    // repeated once. If the interface was lost, it is claimed again: the command is repeated on a device that only missed
    // a transfer, never on one that came back. The loss, the return and a reset are logged.
    // Err: Gone when no device answers the claim or one came back, Io for every other failure (000-KRN-0228).
    fn run(&mut self, command: &[u8], length: usize, send: bool, at: usize) -> Result<usize, DriverError> {
        if self.returned { return Err(DriverError::Gone); }
        match bot_cycle(&mut self.host, &mut self.bot, command, length, send, at) {
            Cycle::Done(moved) => return Ok(moved),
            Cycle::Refused => {
                self.denied = true;
                let sense = sense(&mut self.host, &mut self.bot);
                self.sensed = sense;
                self.refused(command[0], sense);
                if sense.is_some_and(Sense::changed) { return self.came_back(Why::MediumChanged, command[0]); }
                if sense.is_some_and(Sense::attention) {
                    return match bot_cycle(&mut self.host, &mut self.bot, command, length, send, at) { Cycle::Done(moved) => Ok(moved), _ => Err(DriverError::Io) };
                }
                return self.again(command, length, send, at, sense);
            }
            Cycle::Gone => {}
        }
        if !self.lost { mind::println!("[USB] STORAGE: NO ANSWER TO {}: THE DEVICE IS GONE OR WAS RESET; CLAIMING IT AGAIN", name(command[0])); }
        // The interface is reset and given back before it is claimed again: kept, it could not be claimed, and a device
        // that only missed a transfer was lost until the next boot (211-DRV-0053). A gone device refuses both.
        let reset = restart(&mut self.host, &self.bot);
        let release = self.host.release(self.bot.handle);
        self.bot.peer |= matches!(reset, Err(Error::Peer)) || matches!(release, Err(Error::Peer));
        // Every request gets the tries: a device plugged in again or reset may still be set up by usb_host (211-DRV-0021).
        let old = (!self.bot.peer).then_some(self.bot.handle);
        let (found, new_host) = recovery::reclaim(old, CLAIM_TRIES, &mut Claims { host: &mut self.host });
        let same = if found == Found::Same { capacity(&mut self.host, &mut self.bot) } else { None };
        match recovery::verdict(found, new_host || self.bot.peer, self.sectors, same.as_ref().map(|c| Answer { sectors: c.sectors, changed: c.changed })) {
            Verdict::Gone => {
                // There, but silent after the class's reset as well: set up anew, for the next request to find it.
                let reset = found == Found::Same && self.host.reset(self.bot.handle).is_ok();
                if !self.lost { mind::println!("[USB] STORAGE: {}", if reset { "THE DEVICE DOES NOT ANSWER: ITS PORT IS RESET" } else { "THE DEVICE IS GONE" }); self.lost = true; }
                Err(DriverError::Gone)
            }
            Verdict::Returned(why) => self.came_back(why, command[0]),
            Verdict::Unused(sectors) => {
                if !self.lost { mind::println!("[USB] STORAGE: ANOTHER MEDIUM ({} SECTORS) IS NOT USED", sectors); self.lost = true; }
                Err(DriverError::Gone)
            }
            Verdict::Back => {
                let reset = same.is_some_and(|c| c.reset);
                mind::println!("[USB] STORAGE: THE DEVICE IS BACK, NOT ENUMERATED AGAIN, THE SAME CAPACITY{}", if reset { "; IT WAS RESET: WRITES IT HAD NOT MADE DURABLE MAY BE LOST" } else { "" });
                self.lost = false;
                match bot_cycle(&mut self.host, &mut self.bot, command, length, send, at) { Cycle::Done(moved) => Ok(moved), _ => Err(DriverError::Io) }
            }
        }
    }
}

impl Driver for Storage {
    fn sectors(&self) -> u64 { self.sectors }
    fn read(&mut self, lba: u64, count: usize, out: &mut [u8]) -> Outcome {
        let lba = (lba as u32).to_be_bytes(); let blocks = (count as u16).to_be_bytes();
        let command = [0x28, 0, lba[0], lba[1], lba[2], lba[3], 0, blocks[0], blocks[1], 0];
        let got = self.run(&command, count * 512, false, DATA)?;
        if got != count * 512 { return Err(DriverError::Io); } // a short transfer
        out[..got].copy_from_slice(&self.host.buffer()[DATA..DATA + got]);
        Ok(())
    }
    fn write(&mut self, lba: u64, count: usize, data: &[u8]) -> Outcome {
        let bytes = count * 512;
        let lba = (lba as u32).to_be_bytes(); let blocks = (count as u16).to_be_bytes();
        let command = [0x2A, 0, lba[0], lba[1], lba[2], lba[3], 0, blocks[0], blocks[1], 0];
        // A repeated write finds its data still in place: probes and sense data use PROBE, not DATA (211-DRV-0019).
        self.host.buffer_mut()[DATA..DATA + bytes].copy_from_slice(&data[..bytes]);
        if self.run(&command, bytes, true, DATA)? == bytes { Ok(()) } else { Err(DriverError::Io) }
    }
    fn flush(&mut self) -> Outcome {
        if self.cache == Some(false) {
            if first(&mut self.said, NO_CACHE) { mind::println!("[USB] STORAGE: FLUSH: NO WRITE CACHE TO EMPTY (MODE SENSE'S CACHING PAGE, WCE CLEAR: IT IS OFF): ANSWERED DONE, NO COMMAND SENT"); }
            return Ok(());
        }
        self.denied = false;
        self.sensed = None;
        match self.run(&[0x35, 0, 0, 0, 0, 0, 0, 0, 0, 0], 0, false, PROBE) { // SYNCHRONIZE CACHE(10)
            Ok(_) => {
                if first(&mut self.said, DONE) {
                    mind::println!("[USB] STORAGE: FLUSH: SYNCHRONIZE CACHE(10) SENT ({}), THE DEVICE SAID DONE", if self.cache.is_some() { "ITS CACHING PAGE: WCE SET" } else if ASK_CACHING_PAGE { "IT GAVE NO CACHING PAGE" } else { "ITS CACHE NOT ASKED" });
                }
                Ok(())
            }
            Err(DriverError::Io) => {
                // ILLEGAL REQUEST, an invalid opcode (0x20) or field in the CDB (0x24): the device does not take the command.
                if self.denied && self.sensed.is_some_and(|s| s.key == 5 && matches!(s.asc, 0x20 | 0x24)) { self.refused = true; }
                if self.denied && first(&mut self.said, REFUSED) { mind::println!("[USB] STORAGE: FLUSH: SYNCHRONIZE CACHE(10) REFUSED BY THE DEVICE (ITS SENSE ABOVE): ANSWERED AS FAILED, NEVER AS DONE"); }
                if !self.denied && first(&mut self.said, UNANSWERED) { mind::println!("[USB] STORAGE: FLUSH: SYNCHRONIZE CACHE(10) NOT ANSWERED: ANSWERED AS FAILED, NEVER AS DONE"); }
                Err(DriverError::Io)
            }
            Err(other) => Err(other),
        }
    }
    fn flushing(&self) -> mind::idl::block::Flushing {
        if self.cache == Some(false) { mind::idl::block::Flushing::None } else if self.refused { mind::idl::block::Flushing::Refused } else { mind::idl::block::Flushing::Cache }
    }
    fn read_only(&self) -> bool { self.protected }
    fn model(&self) -> &[u8] { &self.model.0[..self.model.1] }
    fn returned(&mut self) -> bool { self.returned }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    let mut storage = Storage::probe(&info.boot_volume);
    match &storage {
        Some(s) => mind::println!("[USB] MASS STORAGE: {} SECTORS{}, {:04X}:{:04X}{}", s.sectors, if s.protected { ", WRITE-PROTECTED" } else { "" }, s.bot.vendor, s.bot.product,
                                  s.why),
        None => mind::println!("[USB] NO MASS STORAGE DEVICE"),
    }
    block::serve(BLOCK_KIND_USB, storage.as_mut().map(|s| s as &mut dyn Driver));
}
