// A local choice on a USB PC with two slots (352-UPD-0048). The clean ISO and its index are pinned at packaging.
use super::*;
use sha2::{Digest, Sha256};

const INDEX: &str = include_str!(env!("MIND_INSTALL_INDEX"));
const FILE: &str = "INSTALL\\MIND-X64.ISO";
const OFFSET: usize = 1 << 20;

// The build tool checked the El Torito catalog, its single FAT16 extent and these byte ranges before pinning them.
pub struct Live { pub volume: BootVolume, pub address: u64, pub bytes: u64 }

impl Live {
    pub fn read<'a>(&self, name: &str, buf: &'a mut [u8]) -> Result<&'a [u8], &'static str> {
        let mut fields = INDEX.lines().skip(1).find_map(|line| {
            let mut f = line.split_ascii_whitespace();
            (f.next() == Some(name)).then_some(f)
        }).ok_or("file not found")?;
        let mut word = || fields.next().and_then(|x| x.parse::<usize>().ok()).ok_or("invalid ISO index");
        let (at, n) = (word()?, word()?);
        if n == 0 || n >= buf.len() || at.checked_add(n).is_none_or(|end| end > self.bytes as usize) { return Err("invalid ISO extent"); }
        // The pinned extent is held in loader pages until the handover and only copied from here.
        let bytes = unsafe { core::slice::from_raw_parts((self.address as usize + at) as *const u8, n) };
        buf[..n].copy_from_slice(bytes);
        Ok(&buf[..n])
    }
}

fn choose(table: &mut SystemTable<Boot>) -> bool {
    say(table, format_args!("[I] INSTALLER   [ENTER] START MIND CORE (DEFAULT IN 4 S)"));
    let _ = writeln!(Serial, "BOOT: USB INSTALLER CHOICE\r");
    for _ in 0..80 {
        if let Ok(Some(key)) = table.stdin().read_key() {
            match key {
                Key::Printable(c) if matches!(char::from(c), 'i' | 'I') => return true,
                Key::Printable(c) if char::from(c) == '\r' => return false,
                Key::Special(ScanCode::ESCAPE) => return false,
                _ => {}
            }
        }
        table.boot_services().stall(50_000);
    }
    false
}

fn usb(services: &BootServices, image: Handle) -> Option<()> {
    use uefi::proto::device_path::{DevicePath, DeviceSubType, DeviceType};
    let handle = loaded_image(services, image)?.device()?;
    let params = OpenProtocolParams { handle, agent: image, controller: None };
    let path = unsafe { services.open_protocol::<DevicePath>(params, OpenProtocolAttributes::GetProtocol) }.ok()?;
    let present = path.node_iter().any(|n| n.full_type() == (DeviceType::MESSAGING, DeviceSubType::MESSAGING_USB));
    present.then_some(())
}

pub fn offered(services: &BootServices, image: Handle) -> bool {
    if usb(services, image).is_none() || boot_volume(services, image).kind != VOLUME_MBR { return false; }
    let Some(mut root) = own_file_system(services, image).and_then(|mut fs| fs.open_volume().ok()) else { return false };
    root.open(uefi::cstr16!("INSTALL\\MIND-X64.ISO"), FileMode::Read, FileAttribute::empty()).is_ok()
}

pub fn start(table: &mut SystemTable<Boot>, image: Handle) -> Option<(Live, release::Role)> {
    if !choose(table) { return None; }
    say(table, format_args!("READING THE CLEAN LIVE SYSTEM. NO DISK IS SELECTED."));
    let _ = writeln!(Serial, "BOOT: READING USB INSTALLER\r");
    match read_iso(table.boot_services(), image) {
        Ok(live) => {
            say(table, format_args!("AT MIND> TYPE install TO LIST DISKS. INSTALLATION ERASES THE SELECTED DISK."));
            Some(live)
        }
        Err(why) => {
            let _ = writeln!(Serial, "BOOT: INSTALLER REFUSED: {}\r", why);
            say(table, format_args!("INSTALLER REFUSED: {}. STARTING THE NORMAL SYSTEM.", why));
            table.boot_services().stall(2_000_000);
            None
        }
    }
}

// Reading the records here only chooses floors. Never execute a trial write on the Live path.
fn floors(root: &mut uefi::proto::media::file::Directory) -> Result<(u64, u64), &'static str> {
    let mut records = [None; 2];
    for (entry, name) in records.iter_mut().zip(RECORD_FILES) {
        let mut buf = [0; slots::RECORD + 1];
        let data = read_file(root, "", name, &mut buf)?;
        if slots::Record::other_format(data).is_some() { return Err("OLD BOOT RECORD FORMAT"); }
        *entry = slots::Record::parse(data);
    }
    let plan = slots::plan(records);
    if plan.chosen.is_none() { return Err("NO VALID BOOT RECORD"); }
    Ok((plan.floor, plan.keys))
}

fn read_iso(services: &BootServices, image: Handle) -> Result<(Live, release::Role), &'static str> {
    let mut root = own_file_system(services, image).and_then(|mut fs| fs.open_volume().ok()).ok_or("NO USB VOLUME")?;
    let (floor, keys) = floors(&mut root)?;
    let mut path = [0; 64];
    let f = root.open(path16("", FILE, &mut path)?, FileMode::Read, FileAttribute::empty()).map_err(|_| "NO ISO")?;
    let FileType::Regular(mut f) = f.into_type().map_err(|_| "ISO NOT A FILE")? else { return Err("ISO NOT A FILE") };
    let mut fields = INDEX.lines().next().ok_or("NO INDEX")?.split_ascii_whitespace();
    if fields.next() != Some("MIND-USB-ISO-1") { return Err("UNKNOWN ISO INDEX"); }
    let len = fields.next().and_then(|x| x.parse::<usize>().ok()).ok_or("NO ISO LENGTH")?;
    if len <= OFFSET || len % 4096 != 0 || len - OFFSET > LIVE_MAX as usize { return Err("BAD ISO LENGTH"); }
    let expected = fields.next().ok_or("NO ISO DIGEST")?;
    let pages = len / 4096;
    let base = services.allocate_pages(AllocateType::MaxAddress(0xffff_ffff), MemoryType::LOADER_DATA, pages).map_err(|_| "OUT OF MEMORY")?;
    let result = (|| {
        let data = unsafe { core::slice::from_raw_parts_mut(base as *mut u8, len) };
        for part in data.chunks_mut(1024 * 1024) {
            if f.read(part).ok() != Some(part.len()) { return Err("ISO SHORT READ"); }
        }
        if f.read(&mut [0]).ok() != Some(0) { return Err("ISO LENGTH CHANGED"); }
        if expected.len() != 64 || !Sha256::digest(&*data).iter().zip(expected.as_bytes().chunks_exact(2)).all(|(&b,p)| {
            let hex = b"0123456789abcdef";
            [hex[(b >> 4) as usize], hex[(b & 15) as usize]] == p
        }) { return Err("ISO DOES NOT MATCH THIS LOADER"); }
        let bytes = (len - OFFSET) as u64;
        let volume = BootVolume { kind: VOLUME_ELTORITO, partition: 0, start: (OFFSET / 2048) as u64, sectors: bytes / 2048, signature: [0; 16] };
        let live = Live { volume, address: base + OFFSET as u64, bytes };
        let boot = checked_keys("INSTALL/", keys, |name, buf| live.read(name, buf).map(|b| b.len())).map_err(|(_, why)| why)?;
        let at = services.allocate_pages(AllocateType::MaxAddress(0xffff_ffff), MemoryType::LOADER_DATA, MANIFEST_PAGES).map_err(|_| "NO MANIFEST BUFFER")?;
        let buf = unsafe { core::slice::from_raw_parts_mut(at as *mut u8, MANIFEST_PAGES * 4096) };
        let mut sig = [0; 128];
        let verified = (|| {
            let manifest = verify::Manifest::verified(live.read("MANIFEST", buf)?, live.read("MANIFEST.SIG", &mut sig)?, &boot)?;
            if manifest.version() < floor { return Err("INSTALLER BELOW VERSION FLOOR"); }
            Ok(())
        })();
        let _ = unsafe { services.free_pages(at, MANIFEST_PAGES) };
        verified?;
        Ok((live, boot))
    })();
    if result.is_err() { let _ = unsafe { services.free_pages(base, pages) }; }
    result
}
