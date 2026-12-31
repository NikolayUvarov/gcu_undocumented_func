// A program's own keys (idl/keystore.wit 1.10, 261-NET-0143): made or brought in on its secrets client, used here for it,
// and never given back. They are kept as its secrets are (secrets.rs), in a file of their own under a label of its own,
// so `secret-get` and `secret-list` never reach one. The `ownkeys` crate does what is done with a key; here are the
// file, the limits a minute and the log, which names the program, the key and what was asked, never a digest, a
// message's key or what was derived.
use crate::secret_file::{self, wipe};
use crate::secrets::{self, Owner};
use alloc::vec::Vec;
use mind::idl::codec::{List, Text};
use mind::idl::keystore::{Agreement, Error, OwnKey as Listed, OwnKeyKind, SignedData};
use ownkeys::{Form, Kind, OwnKey, Refused, PUBLIC, SECRET, WRAP};

const SIGNATURES: u32 = 60; // a minute, for one program
const AGREEMENTS: u32 = 240; // a minute, for one program: a folder of messages opened one after another
const MINUTE_MS: u64 = 60_000;

/// The programs that used a key in the last minute, with what each used: a program started again starts no new minute.
#[derive(Default)]
pub struct Used { programs: Vec<(Text<{ secret_file::PROGRAM_MAX }>, u64, [u32; 2])> }

impl Used {
    // One more signature (0) or agreement (1) of `program`: its number this minute, None past `limit`.
    fn take(&mut self, program: &str, what: usize, limit: u32) -> Option<u32> {
        let now = mind::time::uptime_ms() as u64;
        self.programs.retain(|(_, since, _)| now.saturating_sub(*since) < MINUTE_MS);
        let at = match self.programs.iter().position(|(name, ..)| name.as_str() == program) {
            Some(at) => at,
            None => { self.programs.push((Text::new(program)?, now, [0; 2])); self.programs.len() - 1 }
        };
        let used = &mut self.programs[at].2[what];
        if *used >= limit { return None; }
        *used += 1;
        Some(*used)
    }
}

fn kind(kind: OwnKeyKind) -> Kind { match kind { OwnKeyKind::Ed25519 => Kind::Ed25519, OwnKeyKind::X25519 => Kind::X25519 } }

// A refusal in the log: `why` for a name keystore takes, else no name.
fn refuse(what: &str, owner: &Owner, pid: u64, name: &str, why: &str, error: Error) -> Error {
    mind::println!("[KEYSTORE] REFUSED {} {} OF {} FOR PID {}: {}", what, if secret_file::name_ok(name.as_bytes()) { name } else { "(A NAME REFUSED)" }, owner.name(), pid, why);
    error
}

fn keep(seed: &[u8; 32], owner: &Owner, pid: u64, name: &str, key: &OwnKey, how: &str) -> Result<[u8; PUBLIC], Error> {
    let mut kept = secrets::load(seed, owner)?;
    // A key under the name stays: written over, it could never be had back.
    if kept.get(name.as_bytes()).is_some() { return Err(refuse("KEY", owner, pid, name, "ONE OF THE NAME IS KEPT", Error::Invalid)); }
    let mut record = key.encode();
    let put = kept.put(name.as_bytes(), &record);
    wipe(&mut record);
    put.map_err(|error| refuse("KEY", owner, pid, name, if error == secret_file::Refused::Full { "AS MANY KEPT AS MAY BE" } else { "ITS NAME" }, secrets::refused(error)))?;
    secrets::store(seed, owner, &kept)?;
    mind::println!("[KEYSTORE] KEY {} OF {} ({:?}) {} FOR PID {} ({} KEPT)", name, owner.name(), key.kind(), how, pid, kept.names().count());
    Ok(key.public())
}

/// A new key of the program's; its public part.
pub fn create(seed: &[u8; 32], owner: &Owner, pid: u64, name: &str, of: OwnKeyKind) -> Result<[u8; PUBLIC], Error> {
    let mut secret = [0; SECRET];
    if !mind::random::fill(&mut secret) { return Err(refuse("KEY", owner, pid, name, mind::random::source(), Error::NoKey)); }
    let key = OwnKey::new(kind(of), secret);
    wipe(&mut secret);
    keep(seed, owner, pid, name, &key, "MADE")
}

/// A key the program has from elsewhere, kept from now on; its public part.
pub fn import(seed: &[u8; 32], owner: &Owner, pid: u64, name: &str, of: OwnKeyKind, secret: &[u8]) -> Result<[u8; PUBLIC], Error> {
    let mut secret: [u8; SECRET] = secret.try_into().map_err(|_| refuse("KEY", owner, pid, name, "NOT 32 BYTES", Error::Invalid))?;
    let key = OwnKey::new(kind(of), secret);
    wipe(&mut secret);
    keep(seed, owner, pid, name, &key, "BROUGHT IN")
}

fn key(kept: &secret_file::Secrets, owner: &Owner, pid: u64, name: &str) -> Result<OwnKey, Error> {
    let record = kept.get(name.as_bytes()).ok_or_else(|| refuse("THE USE OF KEY", owner, pid, name, "NONE KEPT", Error::Missing))?;
    OwnKey::decode(record).ok_or_else(|| refuse("THE USE OF KEY", owner, pid, name, "DAMAGED", Error::NoKey))
}

pub fn list(seed: &[u8; 32], owner: &Owner, out: &mut List<Listed, 16>) -> Result<(), Error> {
    let kept = secrets::load(seed, owner)?;
    for name in kept.names() {
        let Some(key) = kept.get(name).and_then(OwnKey::decode) else { continue };
        let mut public = List::default();
        for byte in key.public() { public.push(byte); }
        out.push(Listed { name: Text::new(core::str::from_utf8(name).unwrap_or("")).unwrap_or_default(), kind: match key.kind() { Kind::Ed25519 => OwnKeyKind::Ed25519, Kind::X25519 => OwnKeyKind::X25519 }, public });
    }
    Ok(())
}

pub fn delete(seed: &[u8; 32], owner: &Owner, pid: u64, name: &str) -> Result<bool, Error> {
    let mut kept = secrets::load(seed, owner)?;
    if !kept.delete(name.as_bytes()) { return Ok(false); }
    secrets::store(seed, owner, &kept)?;
    mind::println!("[KEYSTORE] KEY {} OF {} FORGOTTEN FOR PID {}: WHAT ONLY IT OPENS STAYS CLOSED", name, owner.name(), pid);
    Ok(true)
}

fn why(refused: Refused) -> &'static str {
    match refused { Refused::Kind => "A KEY OF THE OTHER KIND", Refused::Digest => "NO DIGEST OF 32, 48 OR 64 BYTES", Refused::Parameters => "NOT THE STANDARD'S PARAMETERS", Refused::Point => "A POINT OF LOW ORDER" }
}

pub fn sign(seed: &[u8; 32], used: &mut Used, owner: &Owner, pid: u64, name: &str, data: SignedData, digest: &[u8]) -> Result<[u8; 64], Error> {
    let SignedData::OpenpgpDigest = data;
    let key = key(&secrets::load(seed, owner)?, owner, pid, name)?;
    let Some(number) = used.take(owner.name(), 0, SIGNATURES) else { return Err(refuse("A SIGNATURE BY KEY", owner, pid, name, "THIS MINUTE'S ARE USED", Error::Budget)) };
    let signature = key.sign(digest).map_err(|error| refuse("A SIGNATURE BY KEY", owner, pid, name, why(error), Error::Invalid))?;
    mind::println!("[KEYSTORE] KEY {} OF {} SIGNED AN OPENPGP DIGEST FOR PID {} ({} OF {} THIS MINUTE)", name, owner.name(), pid, number, SIGNATURES);
    Ok(signature)
}

/// The key that wraps one message's session key, which the caller wipes once it is sent.
pub fn agree(seed: &[u8; 32], used: &mut Used, owner: &Owner, pid: u64, name: &str, form: Agreement, ephemeral: &[u8], parameters: &[u8]) -> Result<[u8; WRAP], Error> {
    let key = key(&secrets::load(seed, owner)?, owner, pid, name)?;
    let Some(number) = used.take(owner.name(), 1, AGREEMENTS) else { return Err(refuse("A MESSAGE'S KEY BY KEY", owner, pid, name, "THIS MINUTE'S ARE USED", Error::Budget)) };
    let form = match form { Agreement::OpenpgpX25519 => Form::OpenPgp, Agreement::OpenpgpEcdh => Form::OpenPgpLegacy };
    let ephemeral: &[u8; PUBLIC] = ephemeral.try_into().map_err(|_| refuse("A MESSAGE'S KEY BY KEY", owner, pid, name, "NO POINT OF 32 BYTES", Error::Invalid))?;
    let wrapping = key.agree(form, ephemeral, parameters).map_err(|error| refuse("A MESSAGE'S KEY BY KEY", owner, pid, name, why(error), Error::Invalid))?;
    mind::println!("[KEYSTORE] KEY {} OF {} OPENED A MESSAGE'S KEY FOR PID {} ({} OF {} THIS MINUTE)", name, owner.name(), pid, number, AGREEMENTS);
    Ok(wrapping)
}
