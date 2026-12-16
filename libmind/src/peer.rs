//! A peer's names pulled from a copy (issue 315-STO-0061, docs/storage; MC-4.5, 4.8, 4.12, 6.11, 7.2). An offer is a
//! copy of 309's format whose roots are statements (`journal::Statement`): what a peer says of its names, each name's
//! version there and its root, or its removal. A pull checks the copy whole and puts its blocks as an import does, then
//! keeps each statement in a record (`journal::Record`) at `peer/<peer>/<name>`, apart from the local names: a statement
//! older than the one held from that peer is refused, and so is another root at the same version. What it says is
//! compared with the local name: the same, ahead of it, behind it, or neither proven (a conflict, both kept). Two
//! journals are compared by their links; anything else by who moved since the record last found them the same. Only
//! with `adopt` does a local name follow a statement found ahead: a journal one entry after another, so its version stays
//! its head's sequence, anything else at the stated root, a removal by removing it. Forgetting a peer removes its names,
//! and the next collection frees what they alone retained. Provenance is what the copy says: nothing is signed yet
//! (315, step 2). No heap and no system calls: tests/peer_host.rs.
use crate::car::{self, Exported, Imported, Named, Refused, Source, Target};
use crate::cid::{Cid, Codec};
use crate::dag::{self, Blocks, CHUNK};
use crate::journal::{self, decode_record, decode_statement, kept_as, own_name, Entry, Name, Peer, Reading, Record, Statement, PEERS, RECORD_MAX, STATEMENT_MAX};

pub use journal::{peer as label, Found, PEER_MAX};

/// Names a page of a listing gives at most, as the store's service answers.
pub const PAGE: usize = 16;
// Entries of a journal published in one pass when a name follows: the lowest above the local head.
const RUN: usize = 64;

/// The store as a pull needs it: a copy's (`car::Store`), a name removed by compare-and-swap, and names listed.
pub trait Store: car::Store {
    /// Removes `name` if `expected` is its current version: the removal's version; none when it is at another.
    fn remove(&mut self, name: &str, expected: u64) -> Result<Option<u64>, dag::Error>;
    /// The names under `prefix` after `after`, sorted, at most PAGE of them, each with its version and root (a removed
    /// name is not listed); returns how many.
    fn names(&mut self, prefix: &str, after: &str, each: &mut dyn FnMut(&str, u64, &Cid)) -> Result<usize, dag::Error>;
}

// The offering store's blocks, and the statements made for the copy in memory: an offer puts nothing.
struct Offered<'s, S> { store: &'s mut S, blocks: [[u8; STATEMENT_MAX]; car::NAMES], lens: [usize; car::NAMES], cids: [Option<Cid>; car::NAMES] }

impl<S: Blocks> Offered<'_, S> {
    fn made(&self, cid: &Cid) -> Option<usize> { self.cids.iter().position(|c| *c == Some(*cid)) }
}

impl<S: Blocks> Blocks for Offered<'_, S> {
    fn put(&mut self, _: Codec, _: &[u8]) -> Result<Cid, dag::Error> { Err(dag::Error::Store) }
    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, dag::Error> {
        let Some(k) = self.made(cid) else { return self.store.get(cid, out) };
        let len = self.lens[k];
        out.get_mut(..len).ok_or(dag::Error::TooLarge)?.copy_from_slice(&self.blocks[k][..len]);
        Ok(len)
    }
    fn has(&mut self, cid: &Cid) -> Result<bool, dag::Error> { if self.made(cid).is_some() { Ok(true) } else { self.store.has(cid) } }
}

/// Writes an offer of `names` to `target` as `peer`: their current versions and roots read at one point (`each` hears
/// each name, sorted, with its version and root), a statement of each made at `now` (a removed name's states its
/// removal), and a copy (`car::write`) whose roots are those statements. Nothing is put into `store`. Nothing is written
/// for names the store does not take, a peer's names (`peer/`), more than NAMES or one twice (Name), or a name that
/// never was (Missing).
pub fn offer<S: car::Store, T: Target>(store: &mut S, peer: &Peer, names: &[&str], now: Reading, target: T, steps: u64, buffer: &mut [u8; CHUNK],
                                      block: &mut [u8; CHUNK], mut each: impl FnMut(&str, u64, Option<Cid>)) -> Result<(T, Exported), car::Error> {
    let count = names.len();
    if !(1..=car::NAMES).contains(&count) || !names.iter().all(|n| own_name(n).is_some()) || (1..count).any(|k| names[..k].contains(&names[k])) {
        return Err(car::Error::Name);
    }
    let mut heads = [(0, None); car::NAMES];
    store.snapshot(names, &mut heads[..count]).map_err(car::Error::Store)?;
    // Sorted by name, as the names node lists them.
    let mut order = [0usize; car::NAMES];
    for (k, o) in order.iter_mut().enumerate() { *o = k; }
    order[..count].sort_unstable_by_key(|&k| names[k]);
    for &k in &order[..count] { each(names[k], heads[k].0, heads[k].1); }
    if heads[..count].iter().any(|h| h.0 == 0) { return Err(car::Error::Missing); }
    let mut offered = Offered { store, blocks: [[0; STATEMENT_MAX]; car::NAMES], lens: [0; car::NAMES], cids: [None; car::NAMES] };
    let placeholder = Cid::of(Codec::Raw, &[]);
    let mut named = [Named { name: "", version: 0, root: placeholder }; car::NAMES];
    for (i, &k) in order[..count].iter().enumerate() {
        let name = own_name(names[k]).ok_or(car::Error::Name)?;
        let s = Statement { peer: *peer, name, version: heads[k].0, root: heads[k].1, stated: now.calendar, clock: now.clock };
        let len = s.encode(&mut offered.blocks[i]).map_err(|_| car::Error::Name)?;
        let cid = Cid::of(Codec::DagCbor, &offered.blocks[i][..len]);
        (offered.lens[i], offered.cids[i]) = (len, Some(cid));
        named[i] = Named { name: names[k], version: heads[k].0, root: cid };
    }
    car::write(&mut offered, &named[..count], target, steps, buffer, block)
}

/// Why a statement was not kept: nothing was published for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// `peer/<peer>/<name>` is longer than a name the store takes.
    TooLong,
    /// Older than the statement held from that peer, at this version (MC-6.11).
    Older(u64),
    /// Another root at the version held from that peer: its store started again, or the copy is not its. Refused until
    /// the peer is forgotten here.
    Another(u64),
    /// What is kept at `peer/<peer>/<name>` is not a record of that peer's statement of that name.
    NotRecord,
    /// The local name or the record moved while the pull wrote them: nothing more was written; pull again.
    Moved,
}

/// What became of a statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Kept: the record's new version (none: the record held says the same, nothing published), what was found, the
    /// local name's version after the pull, and whether a name found ahead could not follow with `adopt` (a journal
    /// goes on only from none, or from a journal head at its version).
    Kept { record: Option<u64>, found: Found, here: u64, stuck: bool },
    /// Not kept.
    Refused(Why),
}

/// A statement pulled: where it is kept here, the local name's version and root before the pull, and what became of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pulled { pub statement: Statement, pub kept: Option<Name>, pub local: (u64, Option<Cid>), pub outcome: Outcome }

/// What a pull did: the peer, and the copy checked and put.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Done { pub peer: Peer, pub imported: Imported }

/// Pulls an offer into `store`. It is checked whole and put (`car::put`); then every root must be a statement of one
/// peer for that name at that version, or nothing is published (Block). Then each statement in turn: kept in a record at
/// `peer/<peer>/<name>` by compare-and-swap, compared with the local name, and with `adopt` the local name moved to it
/// where found ahead. After a repair, a collection frees the damaged copies. `each` hears each statement.
pub fn pull<S: Store, R: Source>(store: &mut S, source: R, now: Reading, adopt: bool, steps: u64, buffer: &mut [u8; CHUNK], block: &mut [u8; CHUNK],
                                 mut each: impl FnMut(&Pulled)) -> Result<Done, Refused> {
    let mut node = [0u8; car::NODE_MAX];
    let (len, mut imported) = car::put(store, source, buffer, block, &mut node)?;
    let end = |error| Refused { error, at: imported.checked.bytes };
    let roots = car::decode_names(&node[..len]).map_err(end)?;
    let mut stated: [Option<(Statement, Cid)>; car::NAMES] = [None; car::NAMES];
    for k in 0..roots.len() {
        let n = roots.get(k);
        let got = store.get(&n.root, buffer).map_err(|e| end(car::Error::Store(e)))?;
        let s = decode_statement(&buffer[..got]).map_err(|_| end(car::Error::Block))?;
        let first = stated[0].map_or(s.peer, |(f, _)| f.peer);
        if s.name.as_str() != n.name || s.version != n.version || s.peer != first { return Err(end(car::Error::Block)); }
        stated[k] = Some((s, n.root));
    }
    for (s, cid) in stated.iter().flatten() {
        let pulled = one(store, s, cid, &imported.checked.digest, now, adopt, steps, buffer).map_err(|e| end(car::Error::Store(e)))?;
        each(&pulled);
    }
    if imported.repaired > 0 { imported.collected = Some(store.collect()); }
    Ok(Done { peer: stated[0].map(|(s, _)| s.peer).ok_or(end(car::Error::Name))?, imported })
}

// One statement kept, compared and, with `adopt`, followed.
#[allow(clippy::too_many_arguments)]
fn one<S: Store>(store: &mut S, s: &Statement, cid: &Cid, copy: &[u8; 32], now: Reading, adopt: bool, steps: u64, buffer: &mut [u8; CHUNK]) -> Result<Pulled, dag::Error> {
    let mut pulled = Pulled { statement: *s, kept: None, local: (0, None), outcome: Outcome::Refused(Why::TooLong) };
    let Some(kept) = kept_as(&s.peer, &s.name) else { return Ok(pulled) };
    pulled.kept = Some(kept);
    let mut heads = [(0, None); 2];
    store.snapshot(&[s.name.as_str(), kept.as_str()], &mut heads)?;
    let (local, (at, record)) = (heads[0], heads[1]);
    pulled.local = local;
    let refused = |mut p: Pulled, why| { p.outcome = Outcome::Refused(why); Ok(p) };
    let held = match record {
        None => None,
        Some(r) => match read(store, &r, buffer)? {
            Some((rec, h)) if h.peer == s.peer && h.name == s.name => Some((rec, h)),
            _ => return refused(pulled, Why::NotRecord),
        },
    };
    let fresh = match held {
        Some((_, h)) if s.version < h.version => return refused(pulled, Why::Older(h.version)),
        Some((_, h)) if s.version == h.version && s.root != h.root => return refused(pulled, Why::Another(h.version)),
        Some((_, h)) => s.version > h.version,
        None => true,
    };
    let last = held.map_or((0, 0), |(r, _)| (r.there, r.here));
    let (mut found, mut here, mut stuck) = (compare(store, s, local, last, steps, buffer)?, local.0, false);
    if adopt && found == Found::Ahead {
        match follow(store, s, local, steps, buffer)? {
            Followed::To(v) => (found, here) = (Found::Followed, v),
            Followed::Moved => return refused(pulled, Why::Moved),
            Followed::Cannot => stuck = true,
        }
    }
    // Where both are the same now, that is the last point they were.
    let (there, same) = if matches!(found, Found::Same | Found::Followed) { (s.version, here) } else { last };
    let r = Record { statement: *cid, copy: *copy, found, here: same, there, pulled: now.calendar, clock: now.clock };
    // The same statement found again as it was kept (followed then, the same now) publishes nothing.
    let unchanged = held.is_some_and(|(h, _)| !fresh && (h.found == found || h.found == Found::Followed && found == Found::Same) && h.here == same && h.there == there);
    let version = if unchanged { None } else {
        let mut bytes = [0u8; RECORD_MAX];
        let len = r.encode(&mut bytes)?;
        let rcid = store.put(Codec::DagCbor, &bytes[..len])?;
        match store.publish(kept.as_str(), at, &rcid)? { Some(v) => Some(v), None => return refused(pulled, Why::Moved) }
    };
    pulled.outcome = Outcome::Kept { record: version, found, here, stuck };
    Ok(pulled)
}

// The entry `cid` names, read and checked against its CID; none if it names no entry.
fn entry<S: Blocks>(store: &mut S, cid: &Cid, buffer: &mut [u8; CHUNK]) -> Result<Option<Entry>, dag::Error> {
    if cid.codec() != Codec::DagCbor { return Ok(None); }
    let len = store.get(cid, buffer)?;
    if !cid.matches(&buffer[..len]) { return Err(dag::Error::Corrupt); }
    Ok(journal::decode(&buffer[..len]).ok())
}

// A record and the statement it keeps, each read and checked against its CID; none if either is not of its schema.
fn read<S: Blocks>(store: &mut S, cid: &Cid, buffer: &mut [u8; CHUNK]) -> Result<Option<(Record, Statement)>, dag::Error> {
    let len = store.get(cid, buffer)?;
    if !cid.matches(&buffer[..len]) { return Err(dag::Error::Corrupt); }
    let Ok(r) = decode_record(&buffer[..len]) else { return Ok(None) };
    let len = store.get(&r.statement, buffer)?;
    if !r.statement.matches(&buffer[..len]) { return Err(dag::Error::Corrupt); }
    Ok(decode_statement(&buffer[..len]).ok().map(|s| (r, s)))
}

// Whether an entry's time is past the time of the entry after it: a boot later, or a later time within one boot.
fn later(before: &Entry, after: &Entry) -> bool {
    before.time.boot > after.time.boot || (before.time.boot == after.time.boot && before.time.monotonic > after.time.monotonic)
}

// Whether the journal entry `to`, of sequence `seq`, is reached from the entry `from` by its links, each entry checked
// as a journal's check checks it: one less in sequence each, a boot and a time within it never later than the one after.
fn reaches<S: Blocks>(store: &mut S, from: &Cid, to: &Cid, seq: u64, steps: u64, buffer: &mut [u8; CHUNK]) -> Result<bool, dag::Error> {
    let (mut cid, mut left) = (*from, steps);
    let Some(mut e) = entry(store, &cid, buffer)? else { return Ok(false) };
    while e.seq > seq {
        left = left.checked_sub(1).ok_or(dag::Error::TooLarge)?;
        let Some(prev) = e.prev else { return Ok(false) };
        let Some(before) = entry(store, &prev, buffer)? else { return Ok(false) };
        if before.seq + 1 != e.seq || later(&before, &e) { return Ok(false); }
        (cid, e) = (prev, before);
    }
    Ok(cid == *to)
}

// What a statement is beside the local name. Two journals by their links; a name not here comes before anything
// stated; anything else by who moved since the record last found them the same (`last`: the peer's version and the
// local one then; 0 and 0: never).
fn compare<S: Store>(store: &mut S, s: &Statement, local: (u64, Option<Cid>), last: (u64, u64), steps: u64, buffer: &mut [u8; CHUNK]) -> Result<Found, dag::Error> {
    match (local.1, s.root) {
        (None, None) => return Ok(Found::Same),
        (Some(l), Some(p)) if l == p => return Ok(Found::Same),
        (Some(l), Some(p)) => {
            if let (Some(le), Some(pe)) = (entry(store, &l, buffer)?, entry(store, &p, buffer)?) {
                if pe.seq > le.seq && reaches(store, &p, &l, le.seq, steps, buffer)? { return Ok(Found::Ahead); }
                if le.seq > pe.seq && reaches(store, &l, &p, pe.seq, steps, buffer)? { return Ok(Found::Behind); }
                return Ok(Found::Conflict);
            }
        }
        _ => {}
    }
    if local.0 == 0 { return Ok(Found::Ahead); }
    let (there, here) = last;
    if there == 0 { return Ok(Found::Conflict); }
    Ok(match (s.version > there, local.0 > here) {
        (true, false) => Found::Ahead,
        (false, true) => Found::Behind,
        _ => Found::Conflict,
    })
}

enum Followed { To(u64), Moved, Cannot }

// Moves the local name to what `s` states, from the version it was read at: a removal removes it; a journal is published
// one entry after another from the local head, so each version is its head's sequence; anything else is published.
fn follow<S: Store>(store: &mut S, s: &Statement, local: (u64, Option<Cid>), steps: u64, buffer: &mut [u8; CHUNK]) -> Result<Followed, dag::Error> {
    let name = s.name.as_str();
    let moved = |done: Option<u64>| done.map_or(Followed::Moved, Followed::To);
    let Some(p) = s.root else { return Ok(moved(store.remove(name, local.0)?)) };
    let Some(head) = entry(store, &p, buffer)? else { return Ok(moved(store.publish(name, local.0, &p)?)) };
    let mut version = match local.1 {
        None if local.0 == 0 => 0,
        Some(l) => match entry(store, &l, buffer)? { Some(e) if e.seq == local.0 => local.0, _ => return Ok(Followed::Cannot) },
        None => return Ok(Followed::Cannot),
    };
    let mut run = [None; RUN];
    while version < head.seq {
        // The lowest RUN entries above the local head, found from the peer's head down.
        let (mut cid, mut e, mut left) = (p, head, steps);
        let n = (head.seq - version).min(RUN as u64) as usize;
        loop {
            if e.seq <= version + n as u64 { run[(e.seq - version - 1) as usize] = Some(cid); }
            if e.seq == version + 1 { break; }
            left = left.checked_sub(1).ok_or(dag::Error::TooLarge)?;
            let prev = e.prev.ok_or(dag::Error::Shape)?;
            let before = entry(store, &prev, buffer)?.ok_or(dag::Error::Shape)?;
            // An entry the journal's check would refuse here is not published.
            if before.seq + 1 != e.seq || later(&before, &e) { return Ok(Followed::Cannot); }
            (cid, e) = (prev, before);
        }
        for next in run.iter().take(n) {
            match store.publish(name, version, &next.ok_or(dag::Error::Shape)?)? {
                Some(v) if v == version + 1 => version = v,
                Some(_) => return Err(dag::Error::Shape),
                None => return Ok(Followed::Moved),
            }
        }
    }
    Ok(Followed::To(version))
}

// `peer/<peer>/`: where a peer's names are kept.
fn prefix(peer: &Peer) -> Name {
    let mut text = [0u8; journal::NAME_MAX];
    let (p, n) = (PEERS.as_bytes(), peer.as_str().as_bytes());
    text[..p.len()].copy_from_slice(p);
    text[p.len()..p.len() + n.len()].copy_from_slice(n);
    text[p.len() + n.len()] = b'/';
    Name::new(core::str::from_utf8(&text[..p.len() + n.len() + 1]).unwrap_or("")).unwrap_or(Name::new(PEERS).unwrap())
}

// Each page of the names kept from `peer`, in order, until one comes back empty.
fn pages<S: Store>(store: &mut S, peer: &Peer, mut each: impl FnMut(&mut S, &Name, u64, &Cid) -> Result<(), dag::Error>) -> Result<(), dag::Error> {
    let under = prefix(peer);
    let mut after: Option<Name> = None;
    loop {
        let (mut page, mut n) = ([(under, 0, Cid::of(Codec::Raw, &[])); PAGE], 0);
        store.names(under.as_str(), after.as_ref().map_or("", |a| a.as_str()), &mut |name, version, root| {
            if let (Some(name), true) = (Name::new(name), n < PAGE) { page[n] = (name, version, *root); n += 1; }
        })?;
        if n == 0 { return Ok(()); }
        for (name, version, root) in &page[..n] { each(store, name, *version, root)?; }
        after = Some(page[n - 1].0);
    }
}

/// What is kept from `peer`: each name kept, its version, and its record and statement (none: not of their schemas).
pub fn list<S: Store>(store: &mut S, peer: &Peer, buffer: &mut [u8; CHUNK], mut each: impl FnMut(&Name, u64, Option<(Record, Statement)>)) -> Result<usize, dag::Error> {
    let mut count = 0;
    pages(store, peer, |store, name, version, root| {
        each(name, version, read(store, root, buffer)?);
        count += 1;
        Ok(())
    })?;
    Ok(count)
}

/// Forgets `peer`: removes every name kept from it (`each` hears each with its removal's version), so the next collection
/// frees what they alone retained. A name that moved meanwhile is left. Returns how many were removed.
pub fn forget<S: Store>(store: &mut S, peer: &Peer, mut each: impl FnMut(&Name, u64)) -> Result<usize, dag::Error> {
    let mut removed = 0;
    pages(store, peer, |store, name, version, _| {
        if let Some(v) = store.remove(name.as_str(), version)? {
            each(name, v);
            removed += 1;
        }
        Ok(())
    })?;
    Ok(removed)
}
