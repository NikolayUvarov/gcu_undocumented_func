// Bench-only observation of the two pins seen before the A150 update, after confirmation and before trim.
use super::*;

const TARGETS: [(u32, u64); 2] = [(126, 148), (127, 149)];
const LIMIT_MS: usize = 90_000;

fn release_files(u: &Updater, root: &Cid, version: u64) -> Result<([u8; 32], Vec<release::File>), Error> {
    let (keys, trusted) = u.trusted.as_ref().ok_or(Error::Signature)?;
    let source = Source::Store(*root);
    let mut parser = parser();
    if source.small("keys/current", KEYS_MAX, &mut parser)? != *trusted { return Err(Error::Signature); }
    let name = kept::channel(&mut Store, root, &mut chunk()).map_err(|_| Error::Digest)?;
    let channel_file = source.small(&format!("channels/{}", name), CHANNEL_MAX, &mut parser)?;
    let channel = channel_of(&channel_file, keys, parser.endpoint())?;
    if channel.version != version || channel.name.as_str() != name { return Err(Error::Digest); }
    let path = format!("releases/{}/{}/MANIFEST", version, ARCH);
    let manifest = source.small(&path, MANIFEST_MAX, &mut parser)?;
    let digest = mind::sha256::digest(&manifest);
    if channel.manifest(ARCH) != Some(digest) { return Err(Error::Digest); }
    let sig = source.small(&format!("{}.SIG", path), 64, &mut parser)?;
    if !boot_signed(keys, &manifest, &sig) { return Err(Error::Signature); }
    let files = slot_files(&manifest, parser.endpoint())?;
    if files.is_empty() || files.len() > 256 { return Err(Error::Malformed); }
    Ok((digest, files))
}

fn one(u: &Updater, id: u32, version: u64, root: Cid, until: usize) -> Result<(), Error> {
    let started = mind::time::uptime_ms();
    if started >= until { return Err(Error::Digest); }
    let (digest, files) = release_files(u, &root, version)?;
    let mut total = 0u64;
    let (mut scratch, mut data) = (chunk(), chunk());
    for (i, f) in files.iter().enumerate() {
        total = total.checked_add(f.size).filter(|n| *n <= 64 << 20).ok_or(Error::Malformed)?;
        let result = readback::check(&mut Store, &root, &f.digest, f.size, &mut scratch, &mut data, || mind::time::uptime_ms() >= until);
        if let Err(e) = result {
            mind::println!("[POCO BENCH] PIN {} FILE {} OF {} OBJECT {} ERROR {:?} TIME LIMIT {}", id, i + 1, files.len(), short(&f.digest), e, mind::time::uptime_ms() >= until);
            return Err(Error::Digest);
        }
    }
    mind::println!("[POCO BENCH] PIN {} VERSION {} ROOT {} MANIFEST {} VERIFIED {} FILES {} BYTES IN {} MS", id, version, root, short(&digest), files.len(), total, mind::time::uptime_ms() - started);
    Ok(())
}

// The fallback is read directly from the other slot, with no key refresh and no repair from the store.
fn fallback(u: &Updater, until: usize) -> Result<(), Error> {
    if mind::time::uptime_ms() >= until { return Err(Error::Digest); }
    let slot = u.other();
    let manifest = slot_file(slot, "MANIFEST", MANIFEST_MAX).ok_or(Error::Missing)?;
    let sig = slot_file(slot, "MANIFEST.SIG", 64).ok_or(Error::Missing)?;
    let parser = parser();
    let keys = slot_keys(slot, plan::keys(u.records()), parser.endpoint()).map_err(|_| Error::Signature)?;
    if !boot_signed(&keys, &manifest, &sig) { return Err(Error::Signature); }
    let digest = mind::sha256::digest(&manifest);
    let channel = u.kept(slot, Some(digest), parser.endpoint()).ok_or(Error::Digest)?;
    if channel.version != 149 { return Err(Error::Digest); }
    let files = slot_files(&manifest, parser.endpoint())?;
    drop(parser);
    let mut total = 0u64;
    if files.is_empty() || files.len() > 256 { return Err(Error::Malformed); }
    for f in &files {
        if mind::time::uptime_ms() >= until { return Err(Error::Digest); }
        total = total.checked_add(f.size).filter(|n| *n <= 64 << 20).ok_or(Error::Malformed)?;
        let file = File::open(&format!("MIND/{}/{}", slot, plan::in_slot(f.path.as_str()))).map_err(|_| Error::Missing)?;
        if file.size() as u64 != f.size || sha256(&file) != Some(f.digest) { return Err(Error::Digest); }
    }
    mind::println!("[POCO BENCH] FALLBACK {} VERSION {} MANIFEST {} VERIFIED {} FILES {} BYTES", slot, channel.version, short(&digest), files.len(), total);
    Ok(())
}

// Compare only the three known firmware payloads, never the unit's calibration or owner binding.
fn radio_files() {
    let expected = [
        ("modem.pil", 46440448, b"f8c793bd685c25b318010365d75e4ccfb998d205d8e384db7a27b4d94a14a8f1"),
        ("wlanmdsp.mbn", 4041588, b"6f2dd651bcc54d91a52bf3bd3efee6609b2658c4593bb8fa0c27c99832cfa6f0"),
        ("bdwlan.bin", 26328, b"f163dec7ee8e027c6c711663cfb1c8a400103049c7fac6086296349e6ab6f9c1"),
    ];
    for (name, bytes, digest) in expected {
        let path = format!("data/firmware/qcom/jr510/{}", name);
        let result = match File::open(&path) {
            Err(_) => "OPEN FAILED",
            Ok(f) if f.size() != bytes => "LENGTH MISMATCH",
            Ok(f) => match sha256(&f) {
                None => "READ FAILED",
                Some(actual) if Some(actual) == hex::<32>(digest) => "VERIFIED",
                Some(_) => "DIGEST MISMATCH",
            },
        };
        mind::println!("[POCO BENCH] WCN {} {}", name, result);
    }
}

pub fn check(u: &Updater) -> bool {
    radio_files();
    let started = mind::time::uptime_ms();
    let until = started + LIMIT_MS;
    let records = u.records();
    if !paired_slot::confirmed_pair(records, u.slot) {
        mind::println!("[POCO BENCH] EXPECTED A CONFIRMED SLOT WITH THE OTHER AS FALLBACK");
        return false;
    }
    for (i, record) in records.iter().enumerate() {
        if let Some(r) = record {
            mind::println!("[POCO BENCH] BOOT{} SEQ {} SLOT {} FALLBACK {} CONFIRMED {} TRIES {}", i, r.sequence, r.slot as char, r.fallback as char, r.confirmed, r.tries);
        }
    }
    let pins = u.stored();
    let mut ok = true;
    for (id, version) in TARGETS {
        let result = match pins.iter().find(|p| p.0 == id && p.2 == version) {
            Some(&(_, root, _)) => one(u, id, version, root, until),
            None => Err(Error::Missing),
        };
        if let Err(e) = result {
            mind::println!("[POCO BENCH] PIN {} VERSION {} NOT VERIFIED {:?}", id, version, e);
            ok = false;
        }
    }
    if let Err(e) = fallback(u, until) {
        mind::println!("[POCO BENCH] FALLBACK NOT VERIFIED {:?}", e);
        ok = false;
    }
    let passed = ok && records == u.records() && mind::time::uptime_ms() < until;
    mind::println!("[POCO BENCH] READBACK PASSED {} IN {} MS", passed, mind::time::uptime_ms() - started);
    passed
}
