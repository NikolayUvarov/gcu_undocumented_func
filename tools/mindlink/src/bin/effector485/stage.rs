//! What effector485's `stage` reads of the other end's log after it put a release (351-LNK-0013): the updater's lines,
//! from the release staged in the other slot, across the trial restart, to the slot confirmed or the update refused. The
//! rules are those of scripts/link_update.py (351-KRN-0141, 000-LNK-0049), which follows the same lines.
use crate::json::{parse, s, Value};
use linkproto::sha256;

/// What an updater without update.txt says at its start; one that takes data/link/rel all the same names it (801-LNK-0044).
pub const NO_SOURCE: &str = "[UPDATER] NO update.txt: IT ACTS ONLY WHEN ASKED, AND HAS NO SOURCE";

/// What the updater's lines said so far; kept in the operation's result, so that a restarted daemon goes on with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Verdict {
    /// The release's version, where the tree names one.
    pub version: Option<u64>,
    /// The slot it was staged in.
    pub slot: Option<String>,
    /// The version the boot whose log is read runs on trial.
    pub trial: Option<u64>,
    /// The version the updater's last check read.
    pub checked: Option<u64>,
}

#[derive(Debug, PartialEq)]
pub enum End { Confirmed, Refused }

/// The number at the start of `text`.
fn number(text: &str) -> Option<u64> { text[..text.bytes().take_while(u8::is_ascii_digit).count()].parse().ok() }

/// What follows `mark` in `line`.
fn after<'a>(line: &'a str, mark: &str) -> Option<&'a str> { line.split_once(mark).map(|(_, rest)| rest) }

impl Verdict {
    pub fn load(result: &Value) -> Verdict {
        let n = |k: &str| result.num(k).map(|n| n as u64);
        Verdict { version: n("version"), slot: result.str("slot").map(str::to_string), trial: n("trial_version"), checked: n("checked_version") }
    }

    pub fn store(&self, result: &mut Value) {
        for (name, value) in [("version", self.version), ("trial_version", self.trial), ("checked_version", self.checked)] {
            if let Some(v) = value { result.set(name, Value::Num(v as f64)); }
        }
        if let Some(slot) = &self.slot { result.set("slot", s(slot)); }
    }

    /// One line of the log: how the update ended, if that line says so.
    pub fn line(&mut self, line: &str) -> Option<End> {
        let said = after(line, "[UPDATER] ")?;
        let ours = |v: Option<u64>| self.version.is_none() || v.is_none() || v == self.version;
        if let Some((head, slot)) = said.split_once(" STAGED IN SLOT ") {
            if ours(after(head, "VERSION ").and_then(number)) { self.slot = slot.get(..1).map(str::to_string); }
        } else if let Some(rest) = said.strip_prefix("CHECK ").and_then(|r| after(r, ": VERSION ")) {
            self.checked = number(rest);
        } else if let Some(rest) = said.strip_prefix("SLOT ").and_then(|r| after(r, " ON TRIAL, VERSION ")) {
            self.trial = number(rest);
        } else if let Some(slot) = said.strip_prefix("SLOT ").filter(|r| r.get(1..).is_some_and(|r| r.starts_with(" CONFIRMED ON THE DISK"))) {
            // Of another slot, or in a boot that tries another version, it is an earlier update's.
            if self.slot.as_deref().is_none_or(|own| slot.starts_with(own)) && ours(self.trial) { return Some(End::Confirmed); }
        } else if let Some(error) = after(said, ": REFUSED: ") {
            // A check before the release was whole finds it missing; one that read another version, or one on the trial
            // itself, finds nothing newer.
            let older = error.starts_with("Older") && (self.trial.is_some() || !ours(self.checked));
            if !older && !error.starts_with("Missing") { return Some(End::Refused); }
        } else if let Some(rest) = after(said, "'S TRIAL ").filter(|r| r.contains("FELL BACK TO THIS SLOT")) {
            if !rest.contains("AT AN EARLIER BOOT") && ours(rest.strip_prefix("OF VERSION ").and_then(number)) { return Some(End::Refused); }
        } else if let Some(rest) = said.strip_prefix("VERSION ").filter(|r| r.contains(" WAS REFUSED ON TRIAL")) {
            if ours(number(rest)) { return Some(End::Refused); }
        } else if said.starts_with("INIT REFUSED THE TRIAL BOOT") || said.starts_with("ROLLBACK: VERSION") {
            return Some(End::Refused);
        }
        None
    }
}

/// A place in the other end's log: the cursor of the last answer that held text, and that text's length and SHA-256.
/// Read again from there, the same boot's log begins with the same text; another boot's does not (its lines carry other
/// times), nor does one that no longer holds that place, whose every line is newer. Both are read from their start.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place { pub cursor: u64, len: usize, sha: String }

fn digest(text: &[u8]) -> String { sha256::digest(text).iter().map(|b| format!("{b:02x}")).collect() }

impl Place {
    pub fn at(cursor: u64, text: &[u8]) -> Place { Place { cursor, len: text.len(), sha: if text.is_empty() { String::new() } else { digest(text) } } }

    /// What is new in the answer `text` to a read from this place; none when the log is another one.
    pub fn fresh<'a>(&self, text: &'a [u8]) -> Option<&'a [u8]> {
        if self.len == 0 { return Some(text); }
        (text.len() >= self.len && digest(&text[..self.len]) == self.sha).then(|| &text[self.len..])
    }

    pub fn text(&self) -> String { format!("{} {} {}", self.cursor, self.len, self.sha) }

    pub fn parse(text: &str) -> Option<Place> {
        let mut words = text.split(' ');
        Some(Place { cursor: words.next()?.parse().ok()?, len: words.next()?.parse().ok()?, sha: words.next()?.to_string() })
    }
}

/// The version a tree's channel file names: the first line of channels/<name>, as scripts/release.py writes it. None when
/// the tree holds several channels, or none that says it: any version's verdict then counts.
pub fn version(tree: &mindlink::tree::Tree, top: &str) -> Option<u64> {
    let channels: Vec<_> = tree.files.iter().filter(|f| f.1.strip_prefix(top).is_some_and(|n| n.starts_with("/channels/"))).collect();
    let [channel] = channels[..] else { return None };
    let text = std::fs::read_to_string(&channel.0).ok()?;
    parse(text.lines().next()?).ok()?.num("version").map(|v| v as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The end `lines` give, and which of them gave it.
    fn end(v: &mut Verdict, lines: &[&str]) -> Option<(usize, End)> { lines.iter().enumerate().find_map(|(i, l)| v.line(l).map(|e| (i, e))) }
    fn of(version: u64) -> Verdict { Verdict { version: Some(version), ..Verdict::default() } }

    #[test]
    fn an_update_from_its_check_to_its_confirmation() {
        let mut v = of(6);
        let staged = ["41.200 updater: [UPDATER] CHECK stable: VERSION 6, MINIMUM 1, EXPIRES 2027-01-30T00:00:00Z; RUNNING 5",
                      "41.300 updater: [UPDATER] FETCH: VERSION 6 INTO SLOT B: 40 BOOT FILES AND 90 APPLICATIONS, MANIFEST ab12",
                      "44.000 updater: [UPDATER] FETCH: VERSION 6 STAGED IN SLOT B: 163 FILES, 1 BYTES FETCHED",
                      "44.100 updater: [UPDATER] APPLY: VERSION 6 IN SLOT B ON TRIAL WITH 3 TRIES, FALLING BACK TO A"];
        assert_eq!(end(&mut v, &staged), None);
        // The daemon stopped here: what it kept is what it goes on with.
        let mut kept = Value::Obj(Vec::new());
        v.store(&mut kept);
        let mut v = Verdict::load(&kept);
        assert_eq!((v.slot.as_deref(), v.checked, v.trial), (Some("B"), Some(6), None));
        let trial = ["0.900 updater: [UPDATER] SLOT B ON TRIAL, VERSION 6; THE NEWER RECORD: B",
                     "0.910 updater: [UPDATER] TRIAL BOOT: CONFIRMED ON THE DISK ONLY ONCE INIT CONFIRMS IT",
                     "3.000 updater: [UPDATER] CHECK: REFUSED: Older",
                     "4.000 updater: [UPDATER] SLOT B CONFIRMED ON THE DISK: INIT CONFIRMED THE TRIAL"];
        assert_eq!(end(&mut v, &trial), Some((3, End::Confirmed)));
    }

    #[test]
    fn what_refuses_an_update() {
        for line in ["[UPDATER] FETCH: REFUSED: Signature", "[UPDATER] CHECK: REFUSED: Older", "[UPDATER] INIT REFUSED THE TRIAL BOOT: vfs did not start",
                     "[UPDATER] ROLLBACK: VERSION 5 IN SLOT A ON TRIAL, FALLING BACK TO B", "[UPDATER] VERSION 6 WAS REFUSED ON TRIAL (system/updater/refused): NOT STAGED",
                     "[UPDATER] SLOT B'S TRIAL OF VERSION 6 FELL BACK TO THIS SLOT: a fault; KEPT IN system/updater/refused",
                     "[UPDATER] SLOT B'S TRIAL FELL BACK TO THIS SLOT; THE KERNEL RECORDED NO FAULT OF ITS RUN, NOR THE WATCHDOG A RESTART"] {
            assert_eq!(of(6).line(line), Some(End::Refused), "{line}");
        }
    }

    #[test]
    fn what_is_not_this_updates() {
        for line in ["[UPDATER] CHECK: REFUSED: Missing", "[UPDATER] A TRIAL REFUSED BEFORE (system/updater/refused): refused version 4; a fault",
                     "[UPDATER] VERSION 4 WAS REFUSED ON TRIAL (system/updater/refused): NOT STAGED", "[UPDATER] INSTALL REFUSED TO THE EFFECTOR GATEWAY (PID 9): no",
                     "[UPDATER] SLOT B'S TRIAL FELL BACK TO THIS SLOT AT AN EARLIER BOOT (RECORD 7): WHAT ENDED IT WAS ASKED THEN",
                     "[UPDATER] SLOT A: update-period REFUSED (a number)", "[SHELL] [UPDATE] REFUSED: Older", "x: FETCH: REFUSED: Signature", ""] {
            assert_eq!(of(6).line(line), None, "{line}");
        }
        // The channel as it was before the put is older; the release's own check refused so is the update's end.
        assert_eq!(end(&mut of(6), &["[UPDATER] CHECK stable: VERSION 5, MINIMUM 1", "[UPDATER] CHECK: REFUSED: Older"]), None);
        assert!(end(&mut of(6), &["[UPDATER] CHECK stable: VERSION 6, MINIMUM 1", "[UPDATER] CHECK: REFUSED: Older"]).is_some());
        // An earlier update's confirmation: another slot's, or in a boot that tries another version.
        assert_eq!(end(&mut of(6), &["[UPDATER] FETCH: VERSION 6 STAGED IN SLOT B: 1", "[UPDATER] SLOT A CONFIRMED ON THE DISK: x"]), None);
        assert_eq!(end(&mut of(6), &["[UPDATER] SLOT A ON TRIAL, VERSION 5; x", "[UPDATER] SLOT A CONFIRMED ON THE DISK: x"]), None);
    }

    #[test]
    fn a_place_known_again_only_in_its_own_log() {
        let place = Place::at(7, b"1.000 a: one\n");
        assert_eq!(Place::parse(&place.text()), Some(place.clone()));
        assert_eq!(place.fresh(b"1.000 a: one\n2.000 a: two\n"), Some(&b"2.000 a: two\n"[..]));
        assert_eq!(place.fresh(b"1.000 a: one\n"), Some(&b""[..]));
        for other in [&b""[..], b"1.000", b"1.001 a: one\n2.000 a: two\n"] { assert_eq!(place.fresh(other), None); }
        assert_eq!(Place::default().fresh(b"any"), Some(&b"any"[..]));
        assert_eq!(Place::parse(&Place::default().text()), Some(Place::default()));
    }

    #[test]
    fn the_version_a_tree_names() {
        let d = std::env::temp_dir().join(format!("effector485-version-{}", std::process::id()));
        std::fs::create_dir_all(d.join("channels")).unwrap();
        let version = || version(&mindlink::tree::walk(&d, "rel").unwrap(), "rel");
        assert_eq!(version(), None);
        for (text, want) in [("{\"channel\":\"stable\",\"minimum\":1,\"version\":202612302126}\nab cd\n", Some(202612302126)), ("{}\n", None), ("no\n", None), ("", None)] {
            std::fs::write(d.join("channels/stable"), text).unwrap();
            assert_eq!(version(), want, "{text}");
        }
        std::fs::write(d.join("channels/beta"), "{\"version\":6}\n").unwrap();
        assert_eq!(version(), None);
        std::fs::remove_dir_all(&d).ok();
    }
}
