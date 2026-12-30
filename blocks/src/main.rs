#![no_std]
#![no_main]
// blocks: the block store from the shell (300-STO-0003, docs/storage). Puts a file or a test pattern as an object
// (mind::dag), reads one back with every block checked, publishes, resolves, lists (300-STO-0018) and removes names,
// changes several at once (304-STO-0007), pins objects, shows what the caller retains, collects, fills the store, and imports a model disk's
// speech models (251-STO-0014, models.rs). A console program: it asks the shell for the store's client (REQUEST_BLOCKSTORE),
// the user's files (REQUEST_FILES) and the parser service (REQUEST_PARSE, for a model disk's MANIFEST.json). Makes, lists
// and forgets memory domains, and runs any command in one (`-d <id>`, 308-STO-0023). Asks for a scrub and shows the last
// one's findings (309-STO-0025). Reads and changes a directory tree under a name, each change one publication by
// compare-and-swap (`tree`, 311-STO-0029). Copies named roots into a file as a CAR v1 and back, a damaged block repaired
// from the copy (`export`, `import`, 309-STO-0031). Appends to a journal under a name and checks it from its head
// (`journal`, 312-STO-0034). Builds a text index of a journal, searches it with each answer checked against the journal,
// and checks it by a rebuild (`index`, 312-STO-0035). Says things about objects in a journal, lists what is said of one
// and withdraws them (`assert`, 312-STO-0038). Turns a name's copy on the store's second medium on or off and shows what
// the copy holds (`copies`, `copy stat`, 309-STO-0040). Says what of the copy's names the store lost, and brings back
// each one the copy holds whole (`rebuild`, 309-STO-0041). Reads every file of a tree whole, each block checked
// (`check <cid> tree`, 351-UPD-0033). Records a camera's segments into an archive and lists and checks it (`archive`,
// 307-STO-0062).
use core::sync::atomic::{AtomicUsize, Ordering};
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_BLOCKSTORE, SLOT_BLOCKSTORE_READ, SLOT_FILE};
use mind::cid::{Cid, Codec};
use mind::dag::{self, Blocks, Builder, CHUNK};
use mind::fs::File;
use mind::idl::blockstore::{self, Error, Standing, Update, Walked};
use mind::idl::codec::{List, Text};
use mind::ipc::Endpoint;

mod archive;
mod peer;
mod assertion;
mod car;
mod index;
mod journal;
mod models;
mod tree;
mod vector;

mind::request!(REQUEST_CONSOLE | REQUEST_FILES | REQUEST_BLOCKSTORE | REQUEST_PARSE);

// The store's client every command uses: the shell's, or after `-d <id>` that domain's, received in a slot `blocks` never
// fills otherwise (it does not ask for the read-only client).
static CLIENT: AtomicUsize = AtomicUsize::new(SLOT_BLOCKSTORE);
const DOMAIN_CLIENT: usize = SLOT_BLOCKSTORE_READ;
pub(crate) fn store() -> Endpoint { Endpoint(CLIENT.load(Ordering::Relaxed)) }
// Whether the commands work in a memory domain (`-d`).
pub(crate) fn in_domain() -> bool { CLIENT.load(Ordering::Relaxed) == DOMAIN_CLIENT }

static mut BUILDER: Builder = Builder::new();
static mut BUFFER: [u8; CHUNK] = [0; CHUNK];
static mut DATA: [u8; CHUNK] = [0; CHUNK];

/// The store's client as the blocks of `dag`; what the store says is kept for the message, and how far a publication
/// reached (`tree`).
struct Remote { last: Option<Error>, durability: u8 }
impl Remote {
    fn fail(&mut self, error: Error) -> dag::Error {
        self.last = Some(error);
        match error { Error::NotFound => dag::Error::NotFound, Error::Corrupt => dag::Error::Corrupt, Error::Full => dag::Error::Full, _ => dag::Error::Store }
    }
}
impl Blocks for Remote {
    fn put(&mut self, codec: Codec, data: &[u8]) -> Result<Cid, dag::Error> {
        let codec = match codec { Codec::Raw => blockstore::Codec::Raw, Codec::DagCbor => blockstore::Codec::DagCbor };
        let mut out = [0u8; 36];
        match blockstore::put(store(), codec, data, &mut out) {
            Ok(Ok(n)) => Cid::from_bytes(&out[..n]).map_err(|_| dag::Error::Store),
            Ok(Err(e)) => Err(self.fail(e)),
            Err(_) => Err(dag::Error::Store),
        }
    }
    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, dag::Error> {
        match blockstore::get(store(), &cid.to_bytes(), out) { Ok(Ok(n)) => Ok(n), Ok(Err(e)) => Err(self.fail(e)), Err(_) => Err(dag::Error::Store) }
    }
    fn has(&mut self, cid: &Cid) -> Result<bool, dag::Error> {
        match blockstore::has(store(), &cid.to_bytes()) { Ok(Ok(h)) => Ok(h), Ok(Err(e)) => Err(self.fail(e)), Err(_) => Err(dag::Error::Store) }
    }
}

// The reference pattern of tests/dag_host.rs and the Python reference: byte i is (i * 31 + 7) mod 251.
fn pattern(at: u64, out: &mut [u8]) { for (i, b) in out.iter_mut().enumerate() { *b = ((at + i as u64) * 31 + 7).rem_euclid(251) as u8; } }

fn report(what: &str, error: dag::Error, remote: &Remote) {
    match remote.last { Some(e) => mind::println!("blocks: {}: {:?} (the store: {:?})", what, error, e), None => mind::println!("blocks: {}: {:?}", what, error) }
}

fn cid(text: &str) -> Option<Cid> {
    let cid = Cid::from_text(text.as_bytes()).ok();
    if cid.is_none() { mind::println!("blocks: not a CID: {}", text); }
    cid
}

fn store_silent(e: mind::Error) { mind::println!("blocks: the store does not answer: {:?}", e); }

// commit <name> <expected> <cid|->...: every change at once, or none (`-` removes the name).
fn commit<'a>(mut words: impl Iterator<Item = &'a str>) {
    let mut updates = [Update::default(); 8];
    let mut n = 0;
    while let Some(name) = words.next() {
        let (Some(expected), Some(root)) = (words.next(), words.next()) else { mind::println!("blocks: commit <name> <expected> <cid|->..."); return };
        let Ok(expected) = expected.parse::<u64>() else { mind::println!("blocks: not a version: {}", expected); return };
        let root = if root == "-" { List::default() } else { let Some(c) = cid(root) else { return }; List::from_slice(&c.to_bytes()).unwrap_or_default() };
        let (Some(text), true) = (Text::new(name), n < updates.len()) else { mind::println!("blocks: commit: at most 8 names of at most 64 bytes"); return };
        updates[n] = Update { name: text, expected, root };
        n += 1;
    }
    match blockstore::commit(store(), &updates[..n]) {
        Ok(Ok(done)) => for (u, v) in updates.iter().zip(done.versions.as_slice()) {
            let class = mind::blockstore::class(done.durability as u8);
            if u.root.is_empty() { mind::println!("COMMITTED {} VERSION {} REMOVED ({})", u.name, v, class) } else { mind::println!("COMMITTED {} VERSION {} ({})", u.name, v, class) }
        },
        Ok(Err(e)) => mind::println!("blocks: commit: {:?}", e),
        Err(e) => store_silent(e),
    }
}

// snapshot <name>...: the names as one point between commits saw them.
fn snapshot<'a>(words: impl Iterator<Item = &'a str>) {
    let mut names = [Text::<64>::default(); 8];
    let mut n = 0;
    for name in words {
        let (Some(text), true) = (Text::new(name), n < names.len()) else { mind::println!("blocks: snapshot: at most 8 names of at most 64 bytes"); return };
        names[n] = text;
        n += 1;
    }
    match blockstore::snapshot(store(), &names[..n]) {
        Ok(Ok(heads)) => for (name, head) in names.iter().zip(heads.as_slice()) {
            match Cid::from_bytes(head.root.as_slice()) {
                Ok(root) => mind::println!("{} VERSION {} ROOT {}", name, head.version, root),
                Err(_) if head.version == 0 => mind::println!("{} NONE", name),
                Err(_) => mind::println!("{} VERSION {} REMOVED", name, head.version),
            }
        },
        Ok(Err(e)) => mind::println!("blocks: snapshot: {:?}", e),
        Err(e) => store_silent(e),
    }
}

// names [prefix]: every current name with the prefix, asked for a page of 16 at a time after the last one.
fn names(prefix: &str) {
    let (mut after, mut count, mut pages) = (Text::<64>::default(), 0, 0);
    loop {
        match blockstore::names(store(), prefix, after.as_str()) {
            Ok(Ok(page)) => {
                pages += 1;
                for n in page.as_slice() {
                    match Cid::from_bytes(n.root.as_slice()) {
                        Ok(root) => mind::println!("{} VERSION {} ROOT {}", n.name, n.version, root),
                        Err(_) => mind::println!("{} VERSION {}", n.name, n.version),
                    }
                }
                count += page.as_slice().len();
                match page.as_slice().last() { Some(last) if page.as_slice().len() == 16 => after = last.name, _ => break }
            }
            Ok(Err(e)) => return mind::println!("blocks: names: {:?}", e),
            Err(e) => return store_silent(e),
        }
    }
    mind::println!("{} NAMES IN {} PAGES", count, pages);
}

// Memory domains of the caller's owner (308-STO-0023): `domains` lists them, `domain new` makes one, with a limit of its
// own in KiB when one is given (312-STO-0046), `domain usage <id>` says what one retains, `domain forget <id>` destroys
// its key; `domain term <id> [<mode> <until>]` reads or sets its term and mode (312-STO-0050).
fn domains(mut words: core::str::SplitWhitespace) {
    match (words.next(), words.next(), words.next(), words.next()) {
        (Some("domains"), None, ..) => match blockstore::domains(store()) {
            Ok(Ok(list)) => {
                for d in list.as_slice() { mind::println!("DOMAIN {} {}", d.id, if d.forgotten { "FORGOTTEN" } else { "LIVE" }); }
                mind::println!("{} DOMAINS", list.len());
            }
            Ok(Err(e)) => mind::println!("blocks: domains: {:?}", e),
            Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
        },
        (Some("domain"), Some("new"), None, _) => match blockstore::domain_create(store()) {
            Ok(Ok(id)) => mind::println!("DOMAIN {} MADE", id),
            Ok(Err(e)) => mind::println!("blocks: domain new: {:?}", e),
            Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
        },
        (Some("domain"), Some("new"), Some(kib), None) => match kib.parse::<u32>() {
            Ok(kib) => match blockstore::domain_create_limited(store(), kib) {
                Ok(Ok(id)) => mind::println!("DOMAIN {} MADE, RETAINING AT MOST {} KIB", id, kib),
                Ok(Err(e)) => mind::println!("blocks: domain new: {:?}", e),
                Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
            },
            Err(_) => mind::println!("blocks: domain new [KiB]"),
        },
        (Some("domain"), Some("usage"), Some(id), None) => match id.parse::<u16>() {
            Ok(id) => match blockstore::domain_usage(store(), id) {
                Ok(Ok(u)) if u.quota == 0 => mind::println!("DOMAIN {} RETAINS {} BYTES, NO LIMIT OF ITS OWN, {} NAMES, {} PINS", id, u.retained, u.names, u.pins),
                Ok(Ok(u)) => mind::println!("DOMAIN {} RETAINS {} OF {} BYTES, {} NAMES, {} PINS", id, u.retained, u.quota, u.names, u.pins),
                Ok(Err(e)) => mind::println!("blocks: domain usage {}: {:?}", id, e),
                Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
            },
            Err(_) => mind::println!("blocks: domain usage <number>"),
        },
        (Some("domain"), Some("forget"), Some(id), None) => match id.parse::<u16>() {
            Ok(id) => match blockstore::domain_forget(store(), id) {
                Ok(Ok(())) => mind::println!("DOMAIN {} FORGOTTEN", id),
                Ok(Err(e)) => mind::println!("blocks: domain forget {}: {:?}", id, e),
                Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
            },
            Err(_) => mind::println!("blocks: domain forget <number>"),
        },
        (Some("domain"), Some("term"), Some(id), None) => match id.parse::<u16>() {
            Ok(id) => match blockstore::domain_term(store(), id) {
                Ok(Ok(t)) => {
                    let clock = if !t.clock { "NO CALENDAR CLOCK" } else if t.passed { "PASSED" } else { "NOT PASSED" };
                    mind::println!("DOMAIN {} {}, MODE {}, {}", id, Until(t.until), term_mode_name(t.mode), clock);
                }
                Ok(Err(e)) => mind::println!("blocks: domain term {}: {:?}", id, e),
                Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
            },
            Err(_) => mind::println!("blocks: domain term <number>"),
        },
        (Some("domain"), Some("term"), Some(id), Some(mode)) => {
            let (Ok(id), Some(mode), Some(until), None) = (id.parse::<u16>(), term_mode(mode), words.next().and_then(term_until), words.next()) else {
                return mind::println!("blocks: domain term <id> forget|release|report <seconds since 1970 UTC | +seconds from now | 0>");
            };
            match blockstore::domain_set_term(store(), id, mode, until) {
                Ok(Ok(())) => mind::println!("DOMAIN {} TERM SET: {}, MODE {}", id, Until(until), term_mode_name(mode)),
                Ok(Err(e)) => mind::println!("blocks: domain term {}: {:?}", id, e),
                Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
            }
        }
        _ => mind::println!("blocks: domains | domain new [KiB] | domain usage <id> | domain term <id> [forget|release|report <until>] | domain forget <id>"),
    }
}

// A term's mode by its name, or by the maintainer's number: 1 forget, 2 release, 3 report (312-STO-0050).
fn term_mode(word: &str) -> Option<blockstore::TermMode> {
    match word { "forget" | "1" => Some(blockstore::TermMode::Forget), "release" | "2" => Some(blockstore::TermMode::Release), "report" | "3" => Some(blockstore::TermMode::Report), _ => None }
}
fn term_mode_name(mode: blockstore::TermMode) -> &'static str {
    match mode { blockstore::TermMode::Forget => "FORGET", blockstore::TermMode::Release => "RELEASE", blockstore::TermMode::Report => "REPORT" }
}

// A term: seconds since 1970 UTC, 0 for none, or `+<seconds>` from the calendar time this program reads now.
fn term_until(word: &str) -> Option<u64> {
    match word.strip_prefix('+') {
        Some(ahead) => {
            let ahead = ahead.parse::<u64>().ok()?;
            let (days, seconds) = mind::rtc::local_now_in(mind::rtc::Zone::UTC)?;
            Some((days as u64 + 10957) * 86_400 + seconds as u64 + ahead)
        }
        None => word.parse::<u64>().ok(),
    }
}

// A term as `UNTIL <seconds> (<date> UTC)`, or `NO TERM`.
struct Until(u64);
impl core::fmt::Display for Until {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        if self.0 == 0 { return f.write_str("NO TERM"); }
        let (y, m, d) = mind::rtc::civil_from_days((self.0 / 86_400).saturating_sub(10957).min(u32::MAX as u64) as u32);
        let rest = self.0 % 86_400;
        write!(f, "UNTIL {} ({:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC)", self.0, y, m, d, rest / 3600, rest / 60 % 60, rest % 60)
    }
}

// The store's recovery keys (308-STO-0028): how many records it holds, and `try`, which asks each call that needs
// BADGE_RECOVER and prints what the store answers. It shows no key, as the console reaches the serial line: the shell
// lends `blocks` its own client, which may not recover, and a key made all the same would be dropped unread.
fn recovery(mut words: core::str::SplitWhitespace) {
    fn answer<T>(call: &str, got: mind::Result<Result<T, blockstore::Error>>) {
        match got {
            Ok(Ok(_)) => mind::println!("{} ALLOWED", call),
            Ok(Err(e)) => mind::println!("{} {:?}", call, e),
            Err(e) => mind::println!("{}: the store does not answer: {:?}", call, e),
        }
    }
    match (words.next(), words.next()) {
        (None, _) => match blockstore::recoveries(store()) {
            Ok(Ok(n)) => mind::println!("RECOVERY RECORDS {}", n),
            Ok(Err(e)) => mind::println!("blocks: recoveries: {:?}", e),
            Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
        },
        (Some("try"), None) => {
            // A well-formed key that opens no record, so a call's right is what decides its answer.
            let none = mind::blockstore::recovery_text(&[0; mind::blockstore::RECOVERY_KEY]);
            let none = core::str::from_utf8(&none).unwrap_or("");
            answer("RECOVERY-NEW", blockstore::recovery_new(store()));
            answer("RECOVERY-KEEP", blockstore::recovery_keep(store(), none));
            answer("RECOVER", blockstore::recover(store(), none));
            answer("RECOVERY-FORGET", blockstore::recovery_forget(store()));
            // Layout 0 is no store's: with the right too, nothing is emptied (310-STO-0068).
            answer("RENEW", blockstore::renew(store(), 0, false));
        }
        _ => mind::println!("blocks: recovery | recovery try"),
    }
}

// A name's copy on the store's second medium (309-STO-0040): `copies <name> on|off` turns it on or off and prints the
// class the reply gives; `copy stat` shows what the copy holds.
fn copies(mut words: core::str::SplitWhitespace) {
    match (words.next(), words.next(), words.next(), words.next()) {
        (Some("copies"), Some(name), Some(which @ ("on" | "off")), None) => match blockstore::copy(store(), name, which == "on") {
            Ok(Ok(reached)) => mind::println!("COPY {} {} ({})", if which == "on" { "ON" } else { "OFF" }, name, mind::blockstore::class(reached as u8)),
            Ok(Err(e)) => mind::println!("blocks: copies {} {}: {:?}", name, which, e),
            Err(e) => store_silent(e),
        },
        (Some("copy"), Some("stat"), None, _) => match blockstore::copy_stat(store()) {
            Ok(Ok(s)) => mind::println!("BLOCKS={} NAMES={} SECTORS={}/{} BEHIND={} REPAIRED_FROM_COPY={} REPAIRED_FROM_STORE={}", s.blocks, s.names, s.used, s.sectors, s.behind, s.from_copy, s.from_store),
            Ok(Err(e)) => mind::println!("blocks: copy stat: {:?}", e),
            Err(e) => store_silent(e),
        },
        _ => mind::println!("blocks: copies <name> on|off | copy stat"),
    }
}

// The store's names brought back from its copy (309-STO-0041): each name of the copy is listed with how it stands; each
// one the store does not hold is checked, and without `--check` each one found whole is brought back. A line per name,
// then the counts, then what the copy cannot hold.
fn rebuild(mut words: core::str::SplitWhitespace) {
    let check = match (words.next(), words.next(), words.next()) {
        (Some("rebuild"), None, _) => false,
        (Some("rebuild"), Some("--check"), None) => true,
        _ => return mind::println!("blocks: rebuild [--check]"),
    };
    let (mut after, mut names, mut whole, mut lost, mut in_step, mut behind, mut unmounted) = (Text::<64>::default(), 0, 0, 0, 0, 0, false);
    loop {
        let page = match blockstore::copy_names(store(), after.as_str()) {
            Ok(Ok(page)) => page,
            Ok(Err(e)) => return mind::println!("blocks: rebuild: {:?}", e),
            Err(e) => return store_silent(e),
        };
        for n in page.as_slice() {
            names += 1;
            let Ok(root) = Cid::from_bytes(n.root.as_slice()) else { mind::println!("blocks: rebuild: no CID for {}", n.name); continue };
            match n.standing {
                Standing::InStep => { in_step += 1; mind::println!("IN STEP {}", n.name) }
                Standing::Behind => { behind += 1; mind::println!("BEHIND {}", n.name) }
                // Only on the copy, or the store not mounted: what the copy would bring back.
                Standing::OnlyOnCopy | Standing::Unknown => {
                    unmounted |= n.standing == Standing::Unknown;
                    let found = match blockstore::rebuild(store(), n.name.as_str(), true) {
                        Ok(Ok(found)) => found,
                        Ok(Err(e)) => { mind::println!("blocks: rebuild {} --check: {:?}", n.name, e); continue }
                        Err(e) => return store_silent(e),
                    };
                    if found.walked != Walked::Whole {
                        lost += 1;
                        lost_line(n.name.as_str(), n.version, &root, found.walked, found.at.as_slice());
                        continue;
                    }
                    whole += 1;
                    if check {
                        mind::println!("WHOLE {} VERSION {} ROOT {}: {} BLOCKS, {} TO PUT", n.name, n.version, root, found.visited, found.lacked);
                        continue;
                    }
                    match blockstore::rebuild(store(), n.name.as_str(), false) {
                        Ok(Ok(r)) if r.walked == Walked::Whole => mind::println!("REBUILT {} VERSION {} ROOT {} ({}): {} BLOCKS PUT", n.name, r.version, root, mind::blockstore::class(r.durability as u8), r.put),
                        // Changed since the check.
                        Ok(Ok(r)) => lost_line(n.name.as_str(), n.version, &root, r.walked, r.at.as_slice()),
                        Ok(Err(e)) => mind::println!("NOT REBUILT {} VERSION {} ROOT {}: {:?}", n.name, n.version, root, e),
                        Err(e) => return store_silent(e),
                    }
                }
            }
        }
        match page.as_slice().last() { Some(last) if page.len() == 16 => after = last.name, _ => break }
    }
    mind::println!("{} {} NAMES ON THE COPY: {} WHOLE, {} LOST, {} IN STEP, {} BEHIND", if check { "CHECKED" } else { "REBUILT" }, names, whole, lost, in_step, behind);
    if unmounted && !check { mind::println!("THE STORE IS NOT MOUNTED: NOTHING IS BROUGHT BACK INTO IT UNTIL IT MOUNTS"); }
    mind::println!("NOT ON THE COPY, SO NOT SAID HERE: NAMES THAT HAD NO COPY, VERSIONS OLDER THAN EACH NAME'S ON THE COPY, PINS, AND CHANGES THE COPY WAS BEHIND ON; THESE CANNOT BE TOLD FROM WHAT NEVER EXISTED");
}

// A name the copy holds incomplete or damaged: where its walk stopped, and why.
fn lost_line(name: &str, version: u64, root: &Cid, walked: Walked, at: &[u8]) {
    let why = if walked == Walked::Corrupt { "CORRUPT" } else { "INCOMPLETE" };
    match Cid::from_bytes(at) {
        Ok(at) => mind::println!("LOST {} VERSION {} ROOT {}: {} AT {}", name, version, root, why, at),
        Err(_) => mind::println!("LOST {} VERSION {} ROOT {}: {}", name, version, root, why),
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("blocks — the block store: objects by content (CID), names, statistics, memory domains.\nUsage: blocks [-d <domain> | -dr <domain>] stat | put <file> | pattern <bytes> | get <cid> <file> | check <cid> [pattern | tree] | publish <name> <cid> [expected version] | resolve <name> | history <name> | names [prefix] | unpublish <name> <version> | commit <name> <expected> <cid|->... | snapshot <name>... | pin <cid> | unpin <id> | pins | usage | collect | scrub | scrubbed | fill [blocks] | models import [id] | models get <id> <path> <file> | models map <id> <path> | domains | domain new [KiB] | domain usage <id> | domain term <id> [forget|release|report <until>] | domain forget <id> | tree ls <name> [path] | tree cat <name> <path> <file> | tree put <name> <file> <path> [expected] | tree mkdir <name> <path> [expected] | tree rm <name> <path> [expected] | tree mv <name> <from> <to> [expected] | export <file> <name>... | import [--check] <file> | offer [--as <peer>] <file> <name>... | pull [--adopt] <file> | peer list|forget <peer> | journal append <name> <kind> <text> | journal append <name> <kind> -f <file> | journal check <name> | journal list <name> [n] | archive record <prefix> <camera> <kbit/s> <segment s> <total s> [per generation] [generations] [reserve KiB] | archive bench <prefix> <camera> <segment KiB> <segments> [per generation] [generations] | archive list|check <prefix> <camera> | archive find <prefix> <camera> <segment> | index build <journal> [name] | index search <journal> <word> [name] | index check <journal> [name] | assert add <journal> <cid> <type> <text> | assert add <journal> <cid> <type> -c <cid> | assert about <journal> <cid> | assert retract <journal> <assertion> | vector add <journal> <cid> <model> <vector> | vector build <journal> <model> <dims> [name] | vector near <journal> <model> <vector> <k> [name] | vector scan <journal> <model> <vector> <k> | vector check <journal> [name] | recovery | recovery try | copies <name> on|off | copy stat | rebuild [--check]");
    if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT { mind::fs::use_endpoint(Endpoint(SLOT_FILE)); }
    if mind::dev::cap_info(SLOT_BLOCKSTORE).0 != CAP_KIND_ENDPOINT { mind::println!("blocks: no client of the block store"); return; }
    let (builder, buffer, data) = unsafe { (&mut *core::ptr::addr_of_mut!(BUILDER), &mut *core::ptr::addr_of_mut!(BUFFER), &mut *core::ptr::addr_of_mut!(DATA)) };
    let mut remote = Remote { last: None, durability: 0 };
    let mut args = mind::process::args_str();
    // `-d <id>`: every command after it works in that memory domain, through a client the store lends for it; `-dr <id>`
    // through one that may only read (312-STO-0049).
    let only_read = args.starts_with("-dr ");
    if let Some(after) = args.strip_prefix("-d ").or_else(|| args.strip_prefix("-dr ")) {
        let (id, rest) = after.trim_start().split_once(' ').unwrap_or((after.trim_start(), ""));
        let Ok(id) = id.parse::<u16>() else { mind::println!("blocks: -d <domain number> | -dr <domain number>"); return };
        let lent = if only_read { blockstore::domain_client_with(Endpoint(SLOT_BLOCKSTORE), id, mind::blockstore::BADGE_GET, DOMAIN_CLIENT) } else { blockstore::domain_client(Endpoint(SLOT_BLOCKSTORE), id, DOMAIN_CLIENT) };
        match lent {
            Ok(Ok(())) => CLIENT.store(DOMAIN_CLIENT, Ordering::Relaxed),
            Ok(Err(e)) => { mind::println!("blocks: domain {}: {:?}", id, e); return }
            Err(e) => { mind::println!("blocks: the store does not answer: {:?}", e); return }
        }
        args = rest;
    }
    let mut words = args.split_whitespace();
    let mut rest = words.clone();
    match rest.next() {
        Some("commit") => return commit(rest),
        Some("snapshot") => return snapshot(rest),
        Some("names") => return match (rest.next(), rest.next()) {
            (prefix, None) => names(prefix.unwrap_or("")),
            _ => mind::println!("blocks: names [prefix]"),
        },
        Some("models") => return models::command(rest, builder, buffer, data, &mut remote),
        Some("tree") => return tree::command(rest, builder, buffer, data, &mut remote),
        Some(which @ ("export" | "import")) => return car::command(which, rest, buffer, data, &mut remote),
        Some(which @ ("offer" | "pull" | "peer")) => return peer::command(which, rest, buffer, data, &mut remote),
        Some("journal") => return journal::command(rest, builder, buffer, data, &mut remote),
        Some("archive") => return archive::command(rest, builder, buffer, data, &mut remote),
        Some("index") => return index::command(rest, &mut remote),
        Some("assert") => return assertion::command(rest, buffer, data, &mut remote),
        Some("vector") => return vector::command(rest, buffer, &mut remote),
        Some("domain") | Some("domains") => return domains(words),
        Some("recovery") => return recovery(rest),
        Some("copies") | Some("copy") => return copies(words),
        Some("rebuild") => return rebuild(words),
        _ => {}
    }
    match (words.next(), words.next(), words.next(), words.next()) {
        (Some("stat"), None, ..) => match blockstore::stat(store()) {
            Ok(Ok(s)) => mind::println!("BLOCKS={} NAMES={} BYTES={} SECTORS={}/{} CORRUPT={} DAMAGED={} CAPACITY={} DURABILITY={}", s.blocks, s.names, s.bytes, s.used, s.sectors, s.corrupt, s.damaged, s.capacity, mind::blockstore::class(s.durability as u8)),
            Ok(Err(e)) => mind::println!("blocks: stat: {:?}", e),
            Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
        },
        (Some("put"), Some(path), None, _) => {
            let Ok(mut file) = File::open(path) else { mind::println!("blocks: cannot open {}", path); return };
            loop {
                let n = match file.read(data) { Ok(n) => n, Err(e) => { mind::println!("blocks: reading {}: {:?}", path, e); return } };
                if n == 0 { break; }
                if let Err(e) = builder.write(&mut remote, &data[..n]) { return report("put", e, &remote); }
            }
            match builder.finish(&mut remote) { Ok((root, size)) => mind::println!("PUT {} SIZE {}", root, size), Err(e) => report("put", e, &remote) }
        }
        (Some("pattern"), Some(bytes), None, _) => {
            let Ok(total) = bytes.parse::<u64>() else { mind::println!("blocks: not a size: {}", bytes); return };
            let mut at = 0;
            while at < total {
                let n = (total - at).min(CHUNK as u64) as usize;
                pattern(at, &mut data[..n]);
                if let Err(e) = builder.write(&mut remote, &data[..n]) { return report("pattern", e, &remote); }
                at += n as u64;
            }
            match builder.finish(&mut remote) { Ok((root, size)) => mind::println!("PUT {} SIZE {}", root, size), Err(e) => report("pattern", e, &remote) }
        }
        (Some("get"), Some(text), Some(path), None) => {
            let Some(root) = cid(text) else { return };
            let size = match dag::size(&mut remote, &root, buffer) { Ok(size) => size, Err(e) => return report("get", e, &remote) };
            let Ok(mut file) = File::create(path) else { mind::println!("blocks: cannot create {}", path); return };
            let mut at = 0;
            while at < size {
                let n = match dag::read_at(&mut remote, &root, at, data, buffer) { Ok(n) => n, Err(e) => return report("get", e, &remote) };
                if file.write(&data[..n]).ok() != Some(n) { mind::println!("blocks: writing {} failed", path); return; }
                at += n as u64;
            }
            let _ = file.flush();
            mind::println!("GOT {} BYTES", size);
        }
        (Some("check"), Some(text), compare, None) => {
            let Some(root) = cid(text) else { return };
            if compare == Some("tree") { return tree::check(&mut remote, &root, buffer, data); }
            let against = match compare { None => false, Some("pattern") => true, Some(other) => { mind::println!("blocks: check <cid> [pattern | tree], not {}", other); return } };
            // Each node once and each chunk in one get, in order (300-STO-0016); the first byte unlike the pattern stops it.
            let mut differs = None;
            let checked = dag::each_chunk(&mut remote, &root, buffer, data, |at, chunk| {
                if !against { return Ok(()); }
                let mut expected = [0u8; 256];
                for (k, part) in chunk.chunks(256).enumerate() {
                    pattern(at + (k * 256) as u64, &mut expected[..part.len()]);
                    if part != &expected[..part.len()] { differs = Some(at + (k * 256) as u64); return Err(dag::Error::Shape); }
                }
                Ok(())
            });
            match (checked, differs) {
                (_, Some(at)) => mind::println!("blocks: check: differs from the pattern near byte {}", at),
                (Ok(size), None) => mind::println!("CHECKED {} BYTES{}", size, if against { " = PATTERN" } else { "" }),
                (Err(e), None) => report("check", e, &remote),
            }
        }
        (Some("publish"), Some(name), Some(text), expected) => {
            let Some(root) = cid(text) else { return };
            let expected = match expected.map(|e| e.parse::<u64>()) { None => 0, Some(Ok(v)) => v, Some(Err(_)) => { mind::println!("blocks: not a version"); return } };
            match blockstore::publish(store(), name, expected, &root.to_bytes()) {
                Ok(Ok(done)) => mind::println!("PUBLISHED {} VERSION {} ({})", name, done.version, mind::blockstore::class(done.durability as u8)),
                Ok(Err(e)) => mind::println!("blocks: publish {}: {:?}", name, e),
                Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
            }
        }
        (Some("resolve"), Some(name), None, _) => match blockstore::resolve(store(), name) {
            Ok(Ok(head)) => match Cid::from_bytes(head.root.as_slice()) {
                Ok(root) => mind::println!("{} VERSION {} ROOT {}", name, head.version, root),
                Err(_) => mind::println!("blocks: resolve {}: the store answered no CID", name),
            },
            Ok(Err(e)) => mind::println!("blocks: resolve {}: {:?}", name, e),
            Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
        },
        (Some("history"), Some(name), None, _) => match blockstore::history(store(), name) {
            Ok(Ok(kept)) => for k in kept.as_slice() {
                match Cid::from_bytes(k.root.as_slice()) {
                    Ok(root) => mind::println!("{} VERSION {} ROOT {}", name, k.version, root),
                    Err(_) => mind::println!("{} VERSION {} REMOVED", name, k.version),
                }
            },
            Ok(Err(e)) => mind::println!("blocks: history {}: {:?}", name, e),
            Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
        },
        (Some("unpublish"), Some(name), Some(version), None) => {
            let Ok(expected) = version.parse::<u64>() else { mind::println!("blocks: not a version"); return };
            match blockstore::unpublish(store(), name, expected) {
                Ok(Ok(done)) => mind::println!("REMOVED {} VERSION {} ({})", name, done.version, mind::blockstore::class(done.durability as u8)),
                Ok(Err(e)) => mind::println!("blocks: unpublish {}: {:?}", name, e),
                Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
            }
        }
        (Some("pin"), Some(text), None, _) => {
            let Some(root) = cid(text) else { return };
            match blockstore::pin(store(), &root.to_bytes()) {
                Ok(Ok(pin)) => mind::println!("PINNED {} AS {} ({})", root, pin.id, mind::blockstore::class(pin.durability as u8)),
                Ok(Err(e)) => mind::println!("blocks: pin: {:?}", e),
                Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
            }
        }
        (Some("unpin"), Some(id), None, _) => {
            let Ok(id) = id.parse::<u32>() else { mind::println!("blocks: not a pin id"); return };
            match blockstore::unpin(store(), id) {
                Ok(Ok(())) => mind::println!("UNPINNED {}", id),
                Ok(Err(e)) => mind::println!("blocks: unpin {}: {:?}", id, e),
                Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
            }
        }
        (Some("pins"), None, ..) => match blockstore::pins(store()) {
            Ok(Ok(pins)) => {
                for p in pins.as_slice() {
                    if let Ok(root) = Cid::from_bytes(p.root.as_slice()) { mind::println!("PIN {} ROOT {} SIZE {}", p.id, root, p.size); }
                }
                mind::println!("{} PINS", pins.as_slice().len());
            }
            Ok(Err(e)) => mind::println!("blocks: pins: {:?}", e),
            Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
        },
        (Some("usage"), None, ..) => match blockstore::usage(store()) {
            Ok(Ok(u)) => mind::println!("RETAINED {} OF {} BYTES, {} NAMES, {} PINS", u.retained, u.quota, u.names, u.pins),
            Ok(Err(e)) => mind::println!("blocks: usage: {:?}", e),
            Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
        },
        (Some("collect"), None, ..) => match blockstore::collect(store()) {
            Ok(Ok(c)) => mind::println!("COLLECTED {} BLOCKS {} NAMES {} SECTORS, {} FREE", c.blocks, c.names, c.sectors, c.free),
            Ok(Err(e)) => mind::println!("blocks: collect: {:?}", e),
            Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
        },
        (Some(which @ ("scrub" | "scrubbed")), None, ..) => match if which == "scrub" { blockstore::scrub(store()) } else { blockstore::scrubbed(store()) } {
            Ok(Ok(s)) => mind::println!("SCRUBBED {} RECORDS: {} CORRUPT, {} DAMAGED SECTORS; PASS {}, ENDED {} MS AGO", s.records, s.corrupt, s.damaged, s.passes, s.ago_ms),
            Ok(Err(e)) => mind::println!("blocks: {}: {:?}", which, e),
            Err(e) => mind::println!("blocks: the store does not answer: {:?}", e),
        },
        (Some("fill"), most, None, _) => {
            let Ok(most) = most.map_or(Ok(u64::MAX), |m| m.parse::<u64>()) else { mind::println!("blocks: fill [blocks]"); return };
            // Distinct blocks of CHUNK bytes until the store refuses one: what a full medium answers. The time makes
            // them new on every run, so a second fill does not just find the first one's blocks.
            let (mut count, start) = (0u64, mind::time::monotonic_ns());
            while count < most {
                data.fill(0xA5);
                data[..8].copy_from_slice(&count.to_le_bytes());
                data[8..16].copy_from_slice(&start.to_le_bytes());
                match remote.put(Codec::Raw, data) {
                    Ok(_) => count += 1,
                    Err(e) => { mind::println!("FILLED {} BLOCKS, THEN {:?} ({:?})", count, e, remote.last); return; }
                }
            }
            mind::println!("FILLED {} BLOCKS", count);
        }
        _ => mind::println!("Usage: blocks [-d <domain> | -dr <domain>] stat | put <file> | pattern <bytes> | get <cid> <file> | check <cid> [pattern | tree] | publish <name> <cid> [expected version] | resolve <name> | history <name> | names [prefix] | unpublish <name> <version> | commit <name> <expected> <cid|->... | snapshot <name>... | pin <cid> | unpin <id> | pins | usage | collect | scrub | scrubbed | fill [blocks] | models import [id] | models get <id> <path> <file> | models map <id> <path> | domains | domain new [KiB] | domain usage <id> | domain term <id> [forget|release|report <until>] | domain forget <id> | tree ls <name> [path] | tree cat <name> <path> <file> | tree put <name> <file> <path> [expected] | tree mkdir <name> <path> [expected] | tree rm <name> <path> [expected] | tree mv <name> <from> <to> [expected] | export <file> <name>... | import [--check] <file> | offer [--as <peer>] <file> <name>... | pull [--adopt] <file> | peer list|forget <peer> | journal append <name> <kind> <text> | journal append <name> <kind> -f <file> | journal check <name> | journal list <name> [n] | archive record <prefix> <camera> <kbit/s> <segment s> <total s> [per generation] [generations] [reserve KiB] | archive bench <prefix> <camera> <segment KiB> <segments> [per generation] [generations] | archive list|check <prefix> <camera> | archive find <prefix> <camera> <segment> | index build <journal> [name] | index search <journal> <word> [name] | index check <journal> [name] | assert add <journal> <cid> <type> <text> | assert add <journal> <cid> <type> -c <cid> | assert about <journal> <cid> | assert retract <journal> <assertion> | vector add <journal> <cid> <model> <vector> | vector build <journal> <model> <dims> [name] | vector near <journal> <model> <vector> <k> [name] | vector scan <journal> <model> <vector> <k> | vector check <journal> [name] | recovery | recovery try | copies <name> on|off | copy stat | rebuild [--check]"),
    }
}
