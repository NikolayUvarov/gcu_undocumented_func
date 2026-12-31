// The boot records the updater writes (351-UPD-0007, docs/update/slots.md): always into the file that does not hold the
// newer valid record, one past its sequence. Free of the system so the host tests (tests/updater_host.rs) run it with
// the bootloader's own encoding.
use super::slots::{Record, SEQUENCE_LAST};

/// What a file a manifest lists is to a slot (351-UPD-0023): the kernel or a boot service the bootloader loads, the
/// loader the slot carries for itself (351-UPD-0010), an application the slot carries with them, the updater's period
/// the release carries (351-UPD-0036), or a file of the root shared by both slots (licences, data, another processor's
/// loader).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Boot, Loader, Application, Period, Shared }

/// A release's period for the updater, in its slot (351-UPD-0036): not `update.txt`, which is the root's.
pub const PERIOD: &str = "period.txt";

/// `boot` is the bootloader's list of boot services (BOOT_FILES), `loader` the loader's path for this processor
/// (`EFI/BOOT/BOOTX64.EFI`); a volume's names may come back in another case.
pub fn kind(path: &str, boot: &[&str], loader: &str) -> Kind {
    if path.eq_ignore_ascii_case("kernel.elf") || boot.iter().any(|name| name.eq_ignore_ascii_case(path)) { return Kind::Boot; }
    if path.eq_ignore_ascii_case(loader) { return Kind::Loader; }
    if path.eq_ignore_ascii_case(PERIOD) { return Kind::Period; }
    let elf = path.len() > 4 && path.as_bytes()[path.len() - 4..].eq_ignore_ascii_case(b".elf");
    if elf && !path.contains('/') { Kind::Application } else { Kind::Shared }
}

/// The seconds a slot's period.txt names (351-UPD-0036): one line `every SECONDS`, with `#` comments and blank lines.
/// Any other line, a second `every` or none is refused: the line, or why. `source`, `pin` and the rest are the root's.
pub fn period(text: &str) -> Result<u64, &str> {
    let mut every = None;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() { continue; }
        let mut words = line.split_whitespace();
        match (words.next(), words.next().map(str::parse::<u64>), words.next()) {
            (Some("every"), Some(Ok(seconds)), None) if every.is_none() => every = Some(seconds),
            _ => return Err(line),
        }
    }
    every.ok_or("NO `every` LINE")
}

/// A slot's file's name in the slot: the loader's without its `EFI/BOOT/` (`BOOTX64.EFI`), the others as listed.
pub fn in_slot(path: &str) -> &str { path.rsplit('/').next().unwrap_or(path) }

/// Whether metadata expiring at `expires` (seconds since 1970) is past at `now`; a clock that cannot be read shows
/// nothing current (MC-9.4, 351-UPD-0025).
pub fn expired(expires: u64, now: Option<u64>) -> bool { now.is_none_or(|now| expires <= now) }

/// The other slot.
pub fn other(slot: u8) -> u8 { if slot == b'A' { b'B' } else { b'A' } }

/// The newer valid record and its file, as the bootloader chooses it.
pub fn newest(records: [Option<Record>; 2]) -> Option<(usize, Record)> {
    match records {
        [Some(a), Some(b)] => Some(if b.sequence > a.sequence { (1, b) } else { (0, a) }),
        [Some(a), None] => Some((0, a)),
        [None, Some(b)] => Some((1, b)),
        [None, None] => None,
    }
}

/// The version floor the records hold (351-UPD-0024): the newer valid one's, as the bootloader reads it; 0 with none.
pub fn floor(records: [Option<Record>; 2]) -> u64 { newest(records).map_or(0, |(_, r)| r.floor) }

/// The lowest key file version a slot may hold (351-UPD-0029): the newer valid record's, as the bootloader reads it.
pub fn keys(records: [Option<Record>; 2]) -> u64 { newest(records).map_or(0, |(_, r)| r.keys) }

/// `record` one past the newer valid one, and the file it goes to; file 0 with sequence 1 when none is valid. It
/// carries the newer record's floor and key file version, or `record`'s when higher: no write of the updater lowers
/// them. None when the sequence could not count on: a trial needs two more, which the bootloader writes.
fn next(records: [Option<Record>; 2], record: Record) -> Option<(usize, Record)> {
    let (file, sequence) = newest(records).map_or((0, 1), |(k, r)| (1 - k, r.sequence + 1));
    let (floor, keys) = (floor(records).max(record.floor), keys(records).max(record.keys));
    (sequence <= SEQUENCE_LAST - 2).then_some((file, Record { sequence, floor, keys, ..record }))
}

/// The record that confirms `running` once its trial boot was confirmed: the same slot and fallback, confirmed, the key
/// file version raised to `keys`, the running slot's (351-UPD-0029): from then a slot whose key file is below it, which
/// may name keys that version revoked, is not booted. None when the newer record already confirms it, or names another
/// slot.
pub fn confirm(records: [Option<Record>; 2], running: u8, keys: u64) -> Option<(usize, Record)> {
    let (_, current) = newest(records)?;
    if current.slot != running || current.confirmed { return None; }
    next(records, Record { slot: running, fallback: current.fallback, tries: 0, confirmed: true, sequence: 0, floor: 0, keys })
}

/// The record that ends `running`'s trial at once, init having refused it (801-UPD-0037): the same slot and fallback,
/// no tries left and not confirmed, so the next boot falls back to the slot before as after a trial's last try. None
/// when the newer record does not hold `running` on trial with tries left and a fallback.
pub fn spend(records: [Option<Record>; 2], running: u8) -> Option<(usize, Record)> {
    let (_, current) = newest(records)?;
    if current.slot != running || current.confirmed || current.tries == 0 || current.fallback == 0 || current.fallback == running { return None; }
    next(records, Record { tries: 0, sequence: 0, floor: 0, keys: 0, ..current })
}

/// Whether the other slot may be written: not while the running slot is on trial and not yet confirmed on the disk,
/// since the other slot is then its fallback.
pub fn may_stage(records: [Option<Record>; 2], running: u8, trial: bool) -> bool {
    !trial || newest(records).is_some_and(|(_, r)| r.slot == running && r.confirmed)
}

/// The record that boots the other slot on trial with `tries`, falling back to the running one: an update's activation
/// point, and a rollback's.
pub fn trial_of_other(records: [Option<Record>; 2], running: u8, tries: u8) -> Option<(usize, Record)> {
    next(records, Record { slot: other(running), fallback: running, tries, confirmed: false, sequence: 0, floor: 0, keys: 0 })
}

/// The record a recovery order writes (351-UPD-0030): the other slot on trial with one try, falling back to the running
/// one, the floor lowered to `floor`. The one write that lowers the floor, and only for an order the recovery keys'
/// threshold signed; the key file version stays (351-UPD-0029). A trial needs two more sequence numbers, which the
/// bootloader writes.
pub fn recover(records: [Option<Record>; 2], running: u8, floor: u64) -> Option<(usize, Record)> {
    let (file, sequence) = newest(records).map_or((0, 1), |(k, r)| (1 - k, r.sequence + 1));
    let keys = keys(records);
    (sequence <= SEQUENCE_LAST - 2).then_some((file, Record { slot: other(running), fallback: running, tries: 1, confirmed: false, sequence, floor, keys }))
}

/// The record that raises the version floor (351-UPD-0024) to `minimum`, a checked channel's, once the newer record
/// confirms `running` and its manifest names `version` at or above it: the newer record again, one on, with that
/// floor. None leaves the floor as it is: it is never lowered, and a confirmed trial alone raises nothing, so a
/// rollback to an earlier release at or above the minimum stays possible.
pub fn raise(records: [Option<Record>; 2], running: u8, minimum: u64, version: u64) -> Option<(usize, Record)> {
    let (_, current) = newest(records)?;
    let confirmed = current.slot == running && current.confirmed;
    (minimum > floor(records) && confirmed && version >= minimum).then(|| next(records, Record { floor: minimum, ..current })).flatten()
}

/// The last known good release among those the block store keeps (351-UPD-0033): the newest below the running one
/// and not below `minimum`, which a rollback may boot; none while the running version is not known.
pub fn last_good(versions: &[u64], running: u64, minimum: u64) -> Option<u64> {
    versions.iter().copied().filter(|&v| v < running && v >= minimum).max()
}

/// Whether a step the user said yes to may act on `found` (2.2, 351-UPD-0062): without a version named, on any; with one,
/// only on that version, so a channel or a slot that moved meanwhile answers `changed`.
pub fn as_named(named: Option<u64>, found: u64) -> bool { named.is_none_or(|v| v == found) }

/// Whether the store keeps release `version` of `versions` (351-UPD-0033, MC-9.3): the running one, the last known
/// good, and one staged above the running one. While the running version is not known, it keeps all of them.
pub fn keeps(version: u64, versions: &[u64], running: u64, minimum: u64, staged: u64) -> bool {
    running == 0 || version == running || Some(version) == last_good(versions, running, minimum) || (staged > running && version == staged)
}

/// The version a boot manifest's `version` header line names, 0 without one: as the bootloader reads it (351-UPD-0024).
pub fn manifest_version(text: &[u8]) -> u64 {
    let line = text.split(|&b| b == b'\n').take_while(|l| !l.starts_with(b"file ")).find(|l| l.starts_with(b"version "));
    line.and_then(|l| core::str::from_utf8(&l[8..]).ok()).and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// The block store's layout a manifest's `store` line names (310-UPD-0066), none without one.
pub fn manifest_store(text: &[u8]) -> Option<u16> {
    let line = text.split(|&b| b == b'\n').take_while(|l| !l.starts_with(b"file ")).find(|l| l.starts_with(b"store "))?;
    core::str::from_utf8(&line[6..]).ok()?.parse().ok()
}

/// How long after a refusal a person's second request applies a release that reads another store layout.
pub const ASK_AGAIN_MS: usize = 600_000;

/// Whether a person's request refused at `at` still makes the next one count.
pub fn may_ask_again(at: usize, now: usize) -> bool { now.saturating_sub(at) <= ASK_AGAIN_MS }

/// Who asks for a release to be applied: the updater by itself, the cable or the Effector (nobody is there to write the
/// store again), or a person at the shell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Asker { Unattended, Person }

/// Whether the store stays as it is under the staged release: both manifests name one layout (310-UPD-0066).
pub fn same_layout(running: Option<u16>, staged: Option<u16>) -> bool { running.is_some() && running == staged }

/// Whether release `version` may be applied, given the store layouts the running and the staged manifest name
/// (310-UPD-0066). Another layout, or one not named, means that the store has to be written again by hand and that what
/// it keeps is lost: then only a person's second request within ASK_AGAIN_MS counts. `asked`: the last such request
/// refused, its version and time.
pub fn layout_allows(running: Option<u16>, staged: Option<u16>, asker: Asker, asked: Option<(u64, usize)>, version: u64, now: usize) -> bool {
    same_layout(running, staged)
        || asker == Asker::Person && asked.is_some_and(|(v, at)| v == version && may_ask_again(at, now))
}

/// The least a connection has to bring in each PACE_MS, or it counts as cut (351-UPD-0071): a server that sends a byte now
/// and then would otherwise hold a fetch, and every request to the updater behind it, for ever. 220 bytes a second, so a
/// slow line still passes.
pub const PACE_BYTES: usize = 64 * 1024;
pub const PACE_MS: usize = 300_000;

/// What a connection brought since its last look, and when that was.
pub struct Pace { since: usize, bytes: usize }

impl Pace {
    pub fn new(now: usize) -> Self { Self { since: now, bytes: 0 } }
    /// `bytes` more came at `now`; false when the PACE_MS that end here brought less than PACE_BYTES.
    pub fn brought(&mut self, bytes: usize, now: usize) -> bool {
        self.bytes += bytes;
        if now.saturating_sub(self.since) < PACE_MS { return true; }
        let enough = self.bytes >= PACE_BYTES;
        *self = Self::new(now);
        enough
    }
}

/// Pauses in ms before each new try of a step the store refused. The first WRITE_AGAIN of them are for any refused write
/// (801-UPD-0051): a drive's USB bridge refused one for a while on the Ryzen, and its driver's own tries take about 180 ms.
/// Those after are for a drive that did not answer: vfs_server does not ask it for 10 s (disk.rs QUIET_MS), so each is
/// longer than that, and two, as a card may be silent twice (100005-UPD-0070).
pub const AGAIN_MS: [u32; 5] = [200, 500, 1000, 11_000, 11_000];
pub const WRITE_AGAIN: usize = 3;

/// Between two tries of a trial's confirmation that could not be written: longer than that silence too.
pub const CONFIRM_AGAIN_MS: usize = 12_000;

/// How many pauses of AGAIN_MS a refusal is worth: all of them when the drive did not answer, else `quick`.
pub fn pauses(silent: bool, quick: usize) -> usize { if silent { AGAIN_MS.len() } else { quick } }

/// `step` done, and while it is refused done again after each pause of AGAIN_MS, as many of them as `pauses` allows that
/// refusal; `again` hears each refusal, the try that follows it (2 to 6) and the pause before it. The last refusal is what
/// comes back.
pub fn tried<T, E>(mut step: impl FnMut() -> Result<T, E>, pauses: impl Fn(&E) -> usize, mut again: impl FnMut(&E, usize, u32)) -> Result<T, E> {
    let mut result = step();
    for (index, &pause) in AGAIN_MS.iter().enumerate() {
        let Err(refused) = &result else { break };
        if index >= pauses(refused) { break; }
        again(refused, index + 2, pause);
        result = step();
    }
    result
}
