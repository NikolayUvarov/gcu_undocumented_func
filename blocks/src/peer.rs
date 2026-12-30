// blocks offer | pull | peer (315-STO-0061, docs/storage): a store's names offered in a copy as its statements, pulled
// by another store and kept apart under peer/<peer>/, compared with its own names, which move forward only with --adopt
// and only where the statement is proven ahead of them.
use mind::car::{self, Refused};
use mind::cid::Cid;
use mind::dag::{self, CHUNK};
use mind::fs::File;
use mind::hostname;
use mind::idl::blockstore::{self, Error};
use mind::journal::{Clock, Statement};
use mind::peer::{self, Found, Outcome, Why};

use crate::car::{refused, steps, Input, Output};
use crate::models::hex;
use crate::{in_domain, report, store, store_silent, Remote};

const USAGE: &str = "Usage: blocks offer [--as <peer>] <file> <name>... | pull [--adopt] <file> | peer list <peer> | peer forget <peer>";

/// The store as a pull needs it: a name removed by compare-and-swap, and names listed a page at a time.
impl peer::Store for Remote {
    fn remove(&mut self, name: &str, expected: u64) -> Result<Option<u64>, dag::Error> {
        match blockstore::unpublish(store(), name, expected) {
            Ok(Ok(done)) => Ok(Some(done.version)),
            // At another version, or removed since.
            Ok(Err(Error::Conflict | Error::NotFound)) => Ok(None),
            Ok(Err(e)) => Err(self.fail(e)),
            Err(_) => Err(dag::Error::Store),
        }
    }
    fn names(&mut self, prefix: &str, after: &str, each: &mut dyn FnMut(&str, u64, &Cid)) -> Result<usize, dag::Error> {
        match blockstore::names(store(), prefix, after) {
            Ok(Ok(page)) => {
                for n in page.as_slice() { each(n.name.as_str(), n.version, &Cid::from_bytes(n.root.as_slice()).map_err(|_| dag::Error::Store)?); }
                Ok(page.as_slice().len())
            }
            Ok(Err(e)) => Err(self.fail(e)),
            Err(_) => Err(dag::Error::Store),
        }
    }
}

pub fn command<'a>(which: &str, mut words: impl Iterator<Item = &'a str>, buffer: &mut [u8; CHUNK], data: &mut [u8; CHUNK], remote: &mut Remote) {
    match (which, words.next()) {
        // A copy is not sealed, and would outlive the domain's forgetting (308-STO-0023).
        ("offer", Some(_)) if in_domain() => mind::println!("blocks: offer: a memory domain is not copied: its copy would be in the clear and outlive its forgetting"),
        ("offer", Some(first)) => {
            let (label, path) = if first == "--as" { (words.next(), words.next()) } else { (None, Some(first)) };
            let Some(path) = path else { return mind::println!("{}", USAGE) };
            let Some(me) = label.map_or_else(machine, |l| peer::label(l).or_else(|| { mind::println!("blocks: offer: not a peer's label: {} (1 to {} of a-z 0-9 -)", l, peer::PEER_MAX); None })) else { return };
            // One more than a copy holds, so that many is refused by mind::peer as too many.
            let mut names = [""; car::NAMES + 1];
            let mut n = 0;
            for name in words {
                if n == names.len() { return mind::println!("blocks: offer: at most {} names", car::NAMES); }
                names[n] = name;
                n += 1;
            }
            offer(path, &me, &names[..n], buffer, data, remote)
        }
        ("pull", Some("--adopt")) => match (words.next(), words.next()) {
            (Some(path), None) => pull(path, true, buffer, data, remote),
            _ => mind::println!("{}", USAGE),
        },
        ("pull", Some(path)) if words.next().is_none() => pull(path, false, buffer, data, remote),
        ("peer", Some(what @ ("list" | "forget"))) => match (words.next().map(|l| (l, peer::label(l))), words.next()) {
            (Some((_, Some(p))), None) if what == "list" => list(&p, buffer, remote),
            (Some((_, Some(p))), None) => forget(&p, remote),
            (Some((l, None)), None) => mind::println!("blocks: peer: not a peer's label: {}", l),
            _ => mind::println!("{}", USAGE),
        },
        _ => mind::println!("{}", USAGE),
    }
}

// The machine's name as the offering peer's label (data/machine/name, else `mindcore`), when it is one.
fn machine() -> Option<mind::journal::Peer> {
    let mut bytes = [0u8; 2 * hostname::MAX];
    let n = File::open(hostname::FILE).and_then(|mut f| f.read(&mut bytes)).unwrap_or(0);
    let text = core::str::from_utf8(&bytes[..n]).unwrap_or("");
    let line = text.strip_suffix('\n').unwrap_or(text);
    let name = if line.is_empty() { hostname::DEFAULT } else { line };
    let label = peer::label(name);
    if label.is_none() { mind::println!("blocks: offer: the machine's name {} is no peer's label (1 to {} of a-z 0-9 -): give --as <peer>", name, peer::PEER_MAX); }
    label
}

fn root(r: Option<Cid>) -> Shown { Shown(r) }
// A root, or a removal.
struct Shown(Option<Cid>);
impl core::fmt::Display for Shown {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result { match &self.0 { Some(c) => write!(f, "ROOT {}", c), None => f.write_str("REMOVED") } }
}

fn clock(c: Clock) -> &'static str { match c { Clock::None => "NO CLOCK", Clock::Chip => "CHIP", Clock::Network => "NETWORK" } }

// offer: each name's version and root, then the blocks and bytes written and the file's SHA-256.
fn offer(path: &str, me: &mind::journal::Peer, names: &[&str], buffer: &mut [u8; CHUNK], data: &mut [u8; CHUNK], remote: &mut Remote) {
    let Some(steps) = steps("offer") else { return };
    let mut output = Output::new(path);
    let done = peer::offer(remote, me, names, crate::journal::now(), &mut output, steps, buffer, data, |name, version, r| match (version, r) {
        (0, _) => mind::println!("blocks: offer: {}: no such name", name),
        _ => mind::println!("OFFER {} VERSION {} {}", name, version, root(r)),
    }).map(|(_, written)| written);
    let whole = output.close(done.is_ok());
    match done {
        Ok(w) if whole => mind::println!("OFFERED {} NAMES AS {}: {} BLOCKS, {} BYTES TO {}; SHA-256 {}", w.names, me, w.blocks, w.bytes, path, hex(&w.digest)),
        Ok(_) => mind::println!("blocks: offer: writing {} failed; it is removed", path),
        Err(car::Error::Name) => mind::println!("blocks: offer: 1 to {} names the store takes, each once, none of a peer's (peer/)", car::NAMES),
        Err(car::Error::Missing) => mind::println!("blocks: offer: nothing written"),
        Err(car::Error::Store(e)) => report("offer", e, remote),
        Err(e) => mind::println!("blocks: offer: {:?}", e),
    }
}

// What a pull found, as a word.
fn word(found: Found) -> &'static str {
    match found { Found::Same => "SAME", Found::Ahead => "AHEAD", Found::Followed => "FOLLOWED", Found::Behind => "BEHIND", Found::Conflict => "CONFLICT" }
}

// pull: each statement and what became of it, then the copy's blocks and the conflicts.
fn pull(path: &str, adopt: bool, buffer: &mut [u8; CHUNK], data: &mut [u8; CHUNK], remote: &mut Remote) {
    let Ok(file) = File::open(path) else { return mind::println!("blocks: cannot open {}", path) };
    let Some(steps) = steps("pull") else { return };
    let mut conflicts = 0;
    let done = peer::pull(remote, Input(file), crate::journal::now(), adopt, steps, buffer, data, |p| {
        let s: &Statement = &p.statement;
        let kept = p.kept.as_ref().map_or("", |k| k.as_str());
        match p.outcome {
            Outcome::Kept { record, found, here, stuck } => {
                if found == Found::Conflict { conflicts += 1; }
                let (lv, lr) = p.local;
                mind::print!("{} {}: THERE VERSION {} {}, ", word(found), s.name, s.version, root(s.root));
                if lv == 0 { mind::print!("HERE NO NAME"); } else { mind::print!("HERE VERSION {} {}", lv, root(lr)); }
                match found {
                    Found::Followed => mind::print!(", NOW VERSION {}", here),
                    Found::Conflict => mind::print!("; BOTH KEPT"),
                    Found::Ahead if stuck => mind::print!("; NOT FOLLOWED: A JOURNAL GOES ON ONLY FROM NO NAME OR FROM ITS HEAD"),
                    _ => {}
                }
                match record {
                    Some(v) => mind::println!("; KEPT AS {} VERSION {}", kept, v),
                    None => mind::println!("; KEPT AS {} ALREADY", kept),
                }
            }
            Outcome::Refused(why) => {
                mind::print!("REFUSED {} VERSION {} FROM {}: ", s.name, s.version, s.peer);
                match why {
                    Why::TooLong => mind::println!("peer/{}/{} IS LONGER THAN A NAME THE STORE TAKES", s.peer, s.name),
                    Why::Older(v) => mind::println!("OLDER THAN VERSION {} HELD IN {}", v, kept),
                    Why::Another(v) => mind::println!("ANOTHER ROOT AT VERSION {} HELD IN {}: ITS STORE STARTED AGAIN, OR THE COPY IS NOT ITS; FORGET THE PEER TO TAKE IT", v, kept),
                    Why::NotRecord => mind::println!("{} HOLDS NO RECORD OF IT", kept),
                    Why::Moved => mind::println!("A NAME MOVED WHILE IT WAS PULLED; PULL AGAIN"),
                }
            }
        }
    });
    match done {
        Ok(d) => {
            let (i, c) = (d.imported, d.imported.checked);
            mind::println!("PULLED {} FROM {}: {} NAMES, {} BLOCKS ({} STORED, {} REPAIRED, {} HELD), {} BYTES; SHA-256 {}; {} CONFLICTS", path, d.peer, c.names, c.blocks, i.stored, i.repaired, i.held, c.bytes, hex(&c.digest), conflicts);
            match i.collected {
                Some(Ok(freed)) => mind::println!("COLLECTED {} BLOCKS: THE DAMAGED COPIES FREED", freed),
                Some(Err(e)) => report("pull: collect", e, remote),
                None => {}
            }
        }
        Err(Refused { error: car::Error::Store(e), .. }) => report("pull", e, remote),
        Err(Refused { error: car::Error::Block, .. }) => mind::println!("blocks: pull: {} is not an offer: its roots are not one peer's statements of its names", path),
        Err(r) => refused("pull", path, r),
    }
}

// peer list: each name kept from the peer and what its record says.
fn list(p: &mind::journal::Peer, buffer: &mut [u8; CHUNK], remote: &mut Remote) {
    let listed = peer::list(remote, p, buffer, |name, version, kept| match kept {
        Some((r, s)) => mind::println!("KEPT {} VERSION {}: {}; STATED VERSION {} {} AT {} ({}), PULLED AT {} ({}); THE SAME LAST AT THERE {} HERE {}; COPY {}",
                                       name, version, word(r.found), s.version, root(s.root), s.stated, clock(s.clock), r.pulled, clock(r.clock), r.there, r.here, hex(&r.copy)),
        None => mind::println!("KEPT {} VERSION {}: NOT A RECORD", name, version),
    });
    match listed {
        Ok(n) => mind::println!("{} NAMES KEPT FROM {}", n, p),
        Err(e) => report("peer list", e, remote),
    }
}

// peer forget: every name kept from the peer removed, then a collection.
fn forget(p: &mind::journal::Peer, remote: &mut Remote) {
    match peer::forget(remote, p, |name, v| mind::println!("REMOVED {} AT VERSION {}", name, v)) {
        Ok(n) => mind::println!("FORGOT {}: {} NAMES REMOVED", p, n),
        Err(e) => return report("peer forget", e, remote),
    }
    match blockstore::collect(store()) {
        Ok(Ok(c)) => mind::println!("COLLECTED {} BLOCKS", c.blocks),
        Ok(Err(e)) => mind::println!("blocks: peer forget: collect: {:?}", e),
        Err(e) => store_silent(e),
    }
}
