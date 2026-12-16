// blocks archive (307-STO-0062, docs/storage/recorder.md): a recorder's archive in the store (mind::archive). `record`
// writes one camera's segments of a synthetic stream at a rate, paced by the monotonic clock, each begun, written in
// pieces and committed, and says how far behind the rate it fell; `bench` writes them as fast as the store takes them;
// `list` prints the generations and segments with their SHA-256, `check` reads every committed segment, `find` one.
use mind::archive::{self, Error, Prefix, Seen, Writer};
use mind::cid::Cid;
use mind::dag::{Builder, CHUNK};
use mind::idl::blockstore::{self, Error as Refusal, Update};
use mind::idl::codec::{List, Text};

use crate::journal::now;
use crate::{store, Remote};

const USAGE: &str = "Usage: blocks archive record <prefix> <camera> <kbit/s> <segment s> <total s> [segments a generation] [generations] [reserve KiB]\n       | bench <prefix> <camera> <segment KiB> <segments> [segments a generation] [generations]\n       | list <prefix> <camera> | check <prefix> <camera> | find <prefix> <camera> <segment>";
// Segments a generation and generations kept, unless given.
const PER_GENERATION: usize = 60;
const KEPT: usize = 8;
// The pacing's step: a piece of the stream is written each tick.
const TICK_MS: u64 = 100;

static mut NODES: [u8; CHUNK] = [0; CHUNK];
static mut CHUNK_BUFFER: [u8; CHUNK] = [0; CHUNK];

impl Remote {
    fn refusal(&mut self, e: Refusal) -> Error {
        self.last = Some(e);
        match e { Refusal::Conflict => Error::Conflict, Refusal::Full => Error::Full, Refusal::Quota => Error::Quota, Refusal::Incomplete => Error::Missing, Refusal::Corrupt => Error::Corrupt, _ => Error::Store }
    }
}

fn root(cid: Option<&Cid>) -> List<u8, 36> { cid.and_then(|c| List::from_slice(&c.to_bytes())).unwrap_or_default() }

/// The store as the archive needs it.
impl archive::Store for Remote {
    fn head(&mut self, name: &str) -> Result<(u64, Option<Cid>), Error> {
        let text = Text::<64>::new(name).ok_or(Error::Invalid)?;
        match blockstore::snapshot(store(), &[text]) {
            Ok(Ok(heads)) => heads.as_slice().first().map(|h| (h.version, Cid::from_bytes(h.root.as_slice()).ok())).ok_or(Error::Store),
            Ok(Err(e)) => Err(self.refusal(e)),
            Err(_) => Err(Error::Store),
        }
    }
    fn publish(&mut self, name: &str, expected: u64, root: &Cid) -> Result<u64, Error> {
        match blockstore::publish(store(), name, expected, &root.to_bytes()) {
            Ok(Ok(done)) => { self.durability = done.durability as u8; Ok(done.version) }
            Ok(Err(e)) => Err(self.refusal(e)),
            Err(_) => Err(Error::Store),
        }
    }
    // A name removed since is not at the version expected.
    fn unpublish(&mut self, name: &str, expected: u64) -> Result<u64, Error> {
        match blockstore::unpublish(store(), name, expected) {
            Ok(Ok(done)) => Ok(done.version),
            Ok(Err(Refusal::NotFound)) => Err(Error::Conflict),
            Ok(Err(e)) => Err(self.refusal(e)),
            Err(_) => Err(Error::Store),
        }
    }
    fn publish_with(&mut self, name: &str, expected: u64, cid: &Cid, other: &str, other_expected: u64, other_root: Option<&Cid>) -> Result<u64, Error> {
        let (Some(name), Some(other)) = (Text::new(name), Text::new(other)) else { return Err(Error::Invalid) };
        let updates = [Update { name, expected, root: root(Some(cid)) }, Update { name: other, expected: other_expected, root: root(other_root) }];
        match blockstore::commit(store(), &updates) {
            Ok(Ok(done)) => { self.durability = done.durability as u8; done.versions.as_slice().first().copied().ok_or(Error::Store) }
            Ok(Err(Refusal::NotFound)) => Err(Error::Conflict),
            Ok(Err(e)) => Err(self.refusal(e)),
            Err(_) => Err(Error::Store),
        }
    }
    fn collect(&mut self) -> Result<(), Error> {
        match blockstore::collect(store()) { Ok(Ok(_)) => Ok(()), Ok(Err(e)) => Err(self.refusal(e)), Err(_) => Err(Error::Store) }
    }
    fn names(&mut self, prefix: &str, after: &str, each: &mut dyn FnMut(&str, u64, &Cid)) -> Result<usize, Error> {
        match blockstore::names(store(), prefix, after) {
            Ok(Ok(page)) => {
                for n in page.as_slice() { each(n.name.as_str(), n.version, &Cid::from_bytes(n.root.as_slice()).map_err(|_| Error::Store)?); }
                Ok(page.as_slice().len())
            }
            Ok(Err(e)) => Err(self.refusal(e)),
            Err(_) => Err(Error::Store),
        }
    }
    // The owner's account and the index's slots; a domain's limit its own client cannot read (the writer meets it).
    fn room(&mut self) -> Result<u64, Error> {
        let u = match blockstore::usage(store()) { Ok(Ok(u)) => u, Ok(Err(e)) => return Err(self.refusal(e)), Err(_) => return Err(Error::Store) };
        let s = match blockstore::stat(store()) { Ok(Ok(s)) => s, Ok(Err(e)) => return Err(self.refusal(e)), Err(_) => return Err(Error::Store) };
        Ok(u.quota.saturating_sub(u.retained).min(s.capacity.saturating_sub(s.blocks) as u64 * CHUNK as u64))
    }
}

pub fn command<'a>(mut words: impl Iterator<Item = &'a str>, builder: &mut Builder, buffer: &mut [u8; CHUNK], data: &mut [u8; CHUNK], remote: &mut Remote) {
    let (what, prefix, camera) = (words.next(), words.next().and_then(archive::prefix), words.next().and_then(archive::camera));
    let (Some(what), Some(prefix), Some(camera)) = (what, prefix, camera) else { return mind::println!("{}", USAGE) };
    let numbers: [Option<u64>; 6] = core::array::from_fn(|_| words.next().map(|w| w.parse::<u64>().unwrap_or(u64::MAX)));
    if words.next().is_some() || numbers.iter().flatten().any(|&n| n == u64::MAX) { return mind::println!("{}", USAGE); }
    // SAFETY: blocks is one thread, and a command runs once.
    let (nodes, chunk) = unsafe { (&mut *core::ptr::addr_of_mut!(NODES), &mut *core::ptr::addr_of_mut!(CHUNK_BUFFER)) };
    match (what, numbers) {
        ("record", [Some(kbits), Some(segment), Some(total), per, kept, reserve]) if kbits > 0 && segment > 0 => {
            let rate = kbits * 1000 / 8;
            let shape = Shape { per: per.map_or(PER_GENERATION, |n| n as usize), kept: kept.map_or(KEPT, |n| n as usize), reserve: reserve.map_or(2 * rate * segment, |k| k * 1024) };
            record(&prefix, &camera, Some(rate), segment * 1_000_000_000, total * 1_000_000_000, shape, builder, buffer, data, remote);
        }
        ("bench", [Some(kib), Some(segments), per, kept, None, None]) if kib > 0 => {
            let shape = Shape { per: per.map_or(PER_GENERATION, |n| n as usize), kept: kept.map_or(KEPT, |n| n as usize), reserve: 2 * kib * 1024 };
            record(&prefix, &camera, None, kib * 1024, segments, shape, builder, buffer, data, remote);
        }
        ("list", [None, ..]) => list(&prefix, &camera, buffer, data, remote),
        ("check", [None, ..]) => match archive::check(remote, &prefix, &camera, [buffer, data, nodes, chunk]) {
            Ok(c) => mind::println!("CHECKED {}: {} GENERATIONS, {} SEGMENTS COMMITTED, {} BEGUN AND NOT COMMITTED, {} BYTES: WHOLE; {} REMOVED BY ITS WRITER WHILE READ", camera, c.generations, c.committed, c.begun, c.bytes, c.removed),
            Err(e) => refused("check", e, remote),
        },
        ("find", [Some(n), None, ..]) => match archive::find(remote, &prefix, &camera, n, buffer, data) {
            Ok((info, root)) => {
                let read = archive::read(remote, &info, &root, nodes, chunk, |_, _| {});
                print_info("SEGMENT", &info, Some(&root));
                match read { Ok(()) => mind::println!("READ WHOLE: SIZE AND SHA-256 AS ITS INFO SAYS"), Err(e) => refused("find", e, remote) }
            }
            Err(Error::NotCommitted(n)) => mind::println!("SEGMENT {} OF {} WAS BEGUN AND NOT COMMITTED", n, camera),
            Err(e) => refused("find", e, remote),
        },
        _ => mind::println!("{}", USAGE),
    }
}

struct Shape { per: usize, kept: usize, reserve: u64 }

fn refused(what: &str, e: Error, remote: &Remote) {
    match (e, remote.last) {
        (Error::Store | Error::Full | Error::Quota, Some(s)) => mind::println!("blocks: archive {}: {:?} (the store: {:?})", what, e, s),
        _ => mind::println!("blocks: archive {}: {:?}", what, e),
    }
}

fn hex(sha: &[u8; 32]) -> [u8; 64] {
    let mut out = [0u8; 64];
    for (k, b) in sha.iter().enumerate() { out[2 * k] = b"0123456789abcdef"[(b >> 4) as usize]; out[2 * k + 1] = b"0123456789abcdef"[(b & 15) as usize]; }
    out
}

fn print_info(what: &str, info: &archive::Info, root: Option<&Cid>) {
    let clock = match info.clock { mind::journal::Clock::None => "NONE", mind::journal::Clock::Chip => "CHIP", mind::journal::Clock::Network => "NETWORK" };
    match (info.done, root) {
        (Some(d), Some(root)) => {
            let sha = hex(&d.sha256);
            mind::println!("{} {} BYTES {} MS {} CALENDAR {} {} SHA256 {} DATA {}", what, info.segment, d.bytes, d.end.saturating_sub(info.start) / 1_000_000, info.calendar, clock, core::str::from_utf8(&sha).unwrap_or(""), root)
        }
        _ => mind::println!("{} {} BEGUN AND NOT COMMITTED, CALENDAR {} {}", what, info.segment, info.calendar, clock),
    }
}

// The synthetic stream: byte i of the camera's stream is (i * 31 + 7) mod 251, as `blocks pattern` writes.
fn stream(at: u64, out: &mut [u8]) { crate::pattern(at, out) }

// Records a camera's segments: paced at `rate` bytes a second, each `length` ns long, for `total` ns; or unpaced
// (`rate` none), each `length` bytes, `total` of them.
#[allow(clippy::too_many_arguments)]
fn record(prefix: &Prefix, camera: &archive::Camera, rate: Option<u64>, length: u64, total: u64, shape: Shape, builder: &mut Builder, buffer: &mut [u8; CHUNK], data: &mut [u8; CHUNK], remote: &mut Remote) {
    let (mut w, opened) = match Writer::open(remote, prefix, camera, shape.per, shape.kept, shape.reserve, buffer, data) {
        Ok(o) => o,
        Err(e) => return refused("record", e, remote),
    };
    match opened.incomplete {
        Some(i) => mind::println!("OPENED {} AT SEGMENT {}: {} GENERATIONS; SEGMENT {} WAS BEGUN AND NOT COMMITTED", camera, opened.next, opened.generations, i.segment),
        None => mind::println!("OPENED {} AT SEGMENT {}: {} GENERATIONS", camera, opened.next, opened.generations),
    }
    let start = mind::time::monotonic_ns();
    let (mut written, mut segments, mut removed, mut behind, mut slowest, mut slowest_begin) = (0u64, 0u64, 0u32, 0u64, 0u64, 0u64);
    let mut stream_at = 0u64;
    loop {
        let begun_at = mind::time::monotonic_ns();
        let done = match rate { Some(_) => begun_at - start >= total, None => segments >= total };
        if done { break; }
        match w.begin(remote, builder, now(), buffer, data) {
            Ok(b) => { removed += b.removed; slowest_begin = slowest_begin.max(mind::time::monotonic_ns() - begun_at); }
            Err(e) => return refused("record: begin", e, remote),
        }
        // The segment's bytes: due by the clock at the rate, or `length` of them at once.
        let mut in_segment = 0u64;
        loop {
            let t = mind::time::monotonic_ns();
            let due = match rate {
                Some(r) => ((t - begun_at).min(length) as u128 * r as u128 / 1_000_000_000) as u64,
                None => length,
            };
            // Behind: more than two ticks' bytes due at once, the store slower than the stream.
            if rate.is_some_and(|r| due - in_segment > 2 * r * TICK_MS / 1000) { behind += 1; }
            while in_segment < due {
                let n = (due - in_segment).min(CHUNK as u64) as usize;
                stream(stream_at, &mut data[..n]);
                if let Err(e) = w.write(remote, builder, &data[..n]) {
                    mind::println!("SEGMENT {} DROPPED AFTER {} BYTES: BEGUN, NOT COMMITTED", w.next() - 1, in_segment);
                    return refused("record: write", e, remote);
                }
                (in_segment, stream_at) = (in_segment + n as u64, stream_at + n as u64);
            }
            if rate.is_none() || t - begun_at >= length { break; }
            let next = (t - begun_at) / 1_000_000 / TICK_MS * TICK_MS + TICK_MS;
            mind::time::sleep(next.saturating_sub((mind::time::monotonic_ns() - begun_at) / 1_000_000).max(1) as usize);
        }
        let committing = mind::time::monotonic_ns();
        match w.commit(remote, builder, now(), buffer, data) {
            Ok(c) => {
                let took = mind::time::monotonic_ns() - committing;
                slowest = slowest.max(took);
                removed += c.removed;
                (written, segments) = (written + in_segment, segments + 1);
                let sha = hex(&c.info.done.map(|d| d.sha256).unwrap_or_default());
                mind::println!("COMMITTED {} SEGMENT {} GENERATION {} BYTES {} SHA256 {}... COMMIT {} MS ({})", camera, c.info.segment, c.generation, in_segment, core::str::from_utf8(&sha[..16]).unwrap_or(""), took / 1_000_000, mind::blockstore::class(remote.durability));
            }
            Err(e) => {
                mind::println!("SEGMENT {} DROPPED: BEGUN, NOT COMMITTED", w.next() - 1);
                return refused("record: commit", e, remote);
            }
        }
    }
    let ms = ((mind::time::monotonic_ns() - start) / 1_000_000).max(1);
    mind::println!("RECORDED {}: {} SEGMENTS, {} BYTES IN {} MS: {} KBIT/S SUSTAINED, {} TICKS BEHIND, SLOWEST BEGIN {} MS, SLOWEST COMMIT {} MS, {} GENERATIONS REMOVED", camera, segments, written, ms, written * 8 / ms, behind, slowest_begin / 1_000_000, slowest / 1_000_000, removed);
}

fn list(prefix: &Prefix, camera: &archive::Camera, buffer: &mut [u8; CHUNK], data: &mut [u8; CHUNK], remote: &mut Remote) {
    let held = match archive::generations(remote, prefix, camera, buffer, data) { Ok(h) => h, Err(e) => return refused("list", e, remote) };
    let (mut committed, mut begun) = (0, 0);
    for k in 0..held.len() {
        let Some(g) = held.get(k) else { continue };
        mind::println!("GENERATION {} SLOT {} VERSION {} ROOT {}", g.number, g.slot, g.version, g.root);
        let listed = archive::segments(remote, camera, &g, buffer, data, |_, seen| {
            match seen {
                Seen::Committed(info, root) => { committed += 1; print_info("  SEGMENT", &info, Some(&root)) }
                Seen::Begun(info) => { begun += 1; print_info("  SEGMENT", &info, None) }
            }
            Ok(())
        });
        if let Err(e) = listed { return refused("list", e, remote); }
    }
    mind::println!("{} GENERATIONS OF {}: {} SEGMENTS COMMITTED, {} BEGUN AND NOT COMMITTED", held.len(), camera, committed, begun);
}
