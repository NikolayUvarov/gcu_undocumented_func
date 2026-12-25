// data/services.txt (173-KRN-0035): which boot services init leaves off at boot, and which wait for another. Read once
// the boot volume is there; a bad line is refused and logged, and never stops the boot.

pub const FILE: &str = "data/services.txt";
pub const MAX: usize = 4096;

// What the file may turn off or order: services init starts after vfs_server, the essential ones aside (the core,
// loader, the link, the Effector services, which data/mode.conf decides, the shell, and tpm, which seals the device key).
pub const CONFIGURABLE: [&str; 49] = ["blockstore", "storefs", "gpio", "battery", "audio_gw", "tts", "video_gw", "virtio_net", "rtl8168", "sun8i_emac", "a733_gmac", "rtw89_wifi", "rtw88_wifi", "bt_hci", "bcm_wifi", "bcm_fmac", "aic8800",
                                      "keystore", "wlansim", "wlan", "netstack", "netpolicy", "timed", "parse", "tls", "httpd", "sshd", "ssh", "windows", "sysmon", "nnd", "updater", "clipboard", "display", "sunxi_display", "sunxi_ir", "sunxi_i2c", "axp_pmic", "sunxi_spi", "spi_nor", "sunxi_ths", "spmi_pmic", "pmic_keys", "nvt_ts", "jr510_accel", "unred", "msgd", "a733_npu", "wcn_wifi"];
// What one cannot work without: turning the second off turns the first off, and the first starts after it.
pub const NEEDS: [(&str, &str); 20] = [("storefs", "blockstore"), ("netpolicy", "netstack"), ("timed", "netpolicy"), ("tls", "netstack"), ("tls", "keystore"), ("ssh", "netstack"), ("ssh", "keystore"), ("tts", "audio_gw"),
                                         ("httpd", "netpolicy"), ("httpd", "tls"), ("httpd", "parse"), ("sshd", "netpolicy"), ("sshd", "keystore"), ("pmic_keys", "spmi_pmic"), ("axp_pmic", "sunxi_i2c"), ("spi_nor", "sunxi_spi"),
                                         ("unred", "netpolicy"), ("msgd", "netpolicy"), ("msgd", "tls"), ("msgd", "parse")];
// What init grants the first only when the second already runs: the first starts after it.
pub const BEFORE: [(&str, &str); 26] = [("wlan", "bcm_wifi"), ("wlan", "bcm_fmac"), ("wlan", "aic8800"), ("wlan", "wcn_wifi"), ("wlan", "rtw88_wifi"), ("wlan", "wlansim"), ("wlan", "keystore"), ("netstack", "virtio_net"), ("netstack", "rtl8168"), ("netstack", "sun8i_emac"), ("netstack", "a733_gmac"),
                                        ("netstack", "wlan"), ("updater", "tls"), ("updater", "parse"), ("updater", "netpolicy"), ("shell", "battery"),
                                        ("shell", "wlan"), ("shell", "ssh"), ("shell", "updater"), ("shell", "blockstore"), ("shell", "gpio"), ("shell", "video_gw"),
                                        ("shell", "nnd"), ("shell", "storefs"), ("blockstore", "keystore"), ("timed", "tls")];
// Units that start elsewhere than their place in BOOT_SERVICES, each right after the one named: the block store's
// secrets client is keystore's (308-KRN-0183), and nothing before keystore needs the store; timed's NTS-KE client is
// tls's (111-NET-0075), and nothing needs timed; sunxi_mmc, placed last so that no index the gateway's lists hold moves,
// serves a disk vfs_server mounts (100004-KRN-0299); usb_hid reads its settings through vfs_server (700-KRN-0300), and
// nothing before vfs_server takes keys; sun8i_emac, placed last as sunxi_mmc is, is a wired card netstack takes, so it
// starts after rtl8168 and before netstack (100004-KRN-0305); bcm_fmac, placed last as they are, is a radio wlan takes,
// so it starts after bcm_wifi, past vfs_server for its firmware and before wlan (100004-KRN-0318); the A733's aic8800 is
// one too, and reads its rails through sunxi_i2c#1, the PMIC's bus, so that instance starts after vfs_server (and usb_hid) and
// aic8800 right after it, both before wlan (205-KRN-0400). A moved unit may follow an instance or another moved one.
pub const MOVED: [(&str, &str); 10] = [("blockstore", "keystore"), ("timed", "tls"), ("sunxi_mmc", "nvme"), ("usb_hid", "vfs_server"), ("sun8i_emac", "rtl8168"), ("a733_gmac", "rtl8168"), ("bcm_fmac", "bcm_wifi"), ("wcn_wifi", "bcm_wifi"),
                                      ("sunxi_i2c#1", "vfs_server"), ("aic8800", "sunxi_i2c#1")];

// Keep the passive bench at its old position and move only the opt-in station ahead of wlan.
pub const WCN_STATION: bool = cfg!(target_arch = "aarch64") && matches!(option_env!("MIND_POCO_WCN_STATION"), Some(s) if matches!(s.as_bytes(), b"1")) && option_env!("MIND_POCO_SCAN_BENCH").is_none();

pub fn moves(station: bool) -> impl Iterator<Item = (&'static str, &'static str)> {
    MOVED.iter().copied().filter(move |&(name, _)| station || name != "wcn_wifi")
}

// The only passive SD query has its own opt-in and never exposes the station endpoint.
pub const WCN_SD_POWER: bool = cfg!(target_arch = "aarch64") && option_env!("MIND_POCO_WCN_STATION").is_none()
    && matches!(option_env!("MIND_POCO_SCAN_BENCH"), Some(s) if matches!(s.as_bytes(), b"sd-power8"));

// Only the enrolled USB trial can request the updater's read-only client for this bench.
pub const WCN_COMPARE: bool = cfg!(target_arch = "aarch64") && option_env!("MIND_POCO_WCN_STATION").is_none()
    && option_env!("MIND_POCO_RATE_PROBE").is_none()
    && matches!(option_env!("MIND_POCO_USB_NET"), Some(s) if matches!(s.as_bytes(), b"1"))
    && matches!(option_env!("MIND_POCO_SCAN_BENCH"), Some(s) if matches!(s.as_bytes(), b"sd-compare8"))
    && matches!(option_env!("MIND_POCO_UZ_TRIAL"), Some(s) if matches!(s.as_bytes(), b"B54"));

// Only an opted-in enrolled handset may supply a country when keystore has no selection.
pub fn paired_country(radio: &str, station: bool, enrolled: bool, usb: bool, pinned: bool, country: Option<&str>) -> bool {
    radio == "wcn_wifi" && station && enrolled && usb && pinned && country == Some("UZ")
}

pub fn comparison_trial(live: bool, enrolled: bool, trial: bool, slot_b: bool) -> bool {
    !live && enrolled && trial && slot_b
}

pub fn wcn_allowed(live: bool, enrolled_slot: bool, station: bool, sd_power: bool) -> bool {
    if sd_power { return !live && enrolled_slot && !station; }
    live || (station && enrolled_slot)
}

// The units in init's start order, as positions over `images` then `instances` (init itself left out): BOOT_SERVICES'
// order from 1, each image followed by its further instances, and each of MOVED put just after the unit it follows.
pub struct Order<const N: usize> { units: [usize; N], len: usize }

impl<const N: usize> Order<N> {
    pub fn of(images: &[&str], instances: &[&str]) -> Self {
        Self::for_station(images, instances, WCN_STATION)
    }
    pub fn for_station(images: &[&str], instances: &[&str], station: bool) -> Self {
        let mut order = Self { units: [0; N], len: 0 };
        let moved = |n: &str| moves(station).any(|(name, _)| name == n);
        for i in (1..images.len()).filter(|&i| !moved(images[i])) { order.place(images, instances, i, 0, station); }
        order
    }
    fn name<'a>(images: &[&'a str], instances: &[&'a str], u: usize) -> &'a str { if u < images.len() { images[u] } else { instances[u - images.len()] } }
    // `u`, its instances when an image, then the units MOVED puts after it, each with its own in turn.
    fn place(&mut self, images: &[&str], instances: &[&str], u: usize, depth: usize, station: bool) {
        if self.len >= N || depth > MOVED.len() { return; }
        self.units[self.len] = u; self.len += 1;
        let name = Self::name(images, instances, u);
        let moved = |n: &str| moves(station).any(|(m, _)| m == n);
        if u < images.len() {
            for k in (0..instances.len()).filter(|&k| base(instances[k]) == name && !moved(instances[k])) { self.place(images, instances, images.len() + k, depth, station); }
        }
        for (m, _) in moves(station).filter(|(_, after)| *after == name) {
            if let Some(v) = (0..images.len() + instances.len()).find(|&v| Self::name(images, instances, v) == m) { self.place(images, instances, v, depth + 1, station); }
        }
    }
    /// The positions in start order.
    pub fn units(self) -> impl Iterator<Item = usize> { (0..self.len).map(move |p| self.units[p]) }
    /// How many units have their place: every one but init, unless `of` stopped at N or `place` at a cycle in MOVED.
    pub fn placed(&self) -> usize { self.len }
}

// A unit's image name: `virtio_net#1` is an instance of `virtio_net`.
pub fn base(name: &str) -> &str { name.split('#').next().unwrap_or(name) }
pub fn configurable(name: &str) -> bool { CONFIGURABLE.contains(&base(name)) }

// The positions a name stands for: the unit itself, and for an image its instances too.
fn matching<'a, const N: usize>(units: &'a [&'a str; N], name: &'a str) -> impl Iterator<Item = usize> + 'a {
    (0..N).filter(move |&u| units[u] == name || (units[u].starts_with(name) && units[u].as_bytes().get(name.len()) == Some(&b'#')))
}

// The positions unit `u` starts after by init's own rules.
fn deps<'a, const N: usize>(units: &'a [&'a str; N], u: usize) -> impl Iterator<Item = usize> + 'a {
    // Only earlier providers can lend a client, both when checking cycles and when choosing what to start.
    NEEDS.iter().chain(BEFORE.iter()).filter(move |(who, _)| *who == base(units[u]))
        .flat_map(move |&(_, need)| matching(units, need)).filter(move |&d| d < u)
}

// The plan over the units in boot order (`units[p]` the name at position p): off by the file, off as it needs one that
// is (the position of that one), and the position it waits for.
pub struct Plan<const N: usize> { pub off: [bool; N], pub needs: [Option<usize>; N], pub after: [Option<usize>; N] }

impl<const N: usize> Plan<N> {
    pub fn none() -> Self { Self { off: [false; N], needs: [None; N], after: [None; N] } }
    // What position `p` still waits for, once the positions in `tried` were: the one the file names, or one init's rules
    // start first that waits itself.
    pub fn waits_for(&self, units: &[&str; N], p: usize, tried: &[bool; N]) -> Option<usize> {
        self.after[p].filter(|&a| !tried[a]).or_else(|| deps(units, p).find(|&d| !tried[d]))
    }
    pub fn ready(&self, units: &[&str; N], p: usize, tried: &[bool; N]) -> bool { self.waits_for(units, p, tried).is_none() }
    // How many units the file turns off, how many are off as they need one of those, and how many wait for another.
    pub fn counts(&self) -> (usize, usize, usize) {
        (self.off.iter().filter(|&&o| o).count(), self.needs.iter().flatten().count(), self.after.iter().flatten().count())
    }
}

// The directives of `text` over `units` in boot order; `refused(line, why, text)` for each line left out (line 0: the
// file as a whole).
pub fn parse<const N: usize>(text: &[u8], units: &[&str; N], mut refused: impl FnMut(usize, &'static str, &str)) -> Plan<N> {
    let mut plan = Plan::none();
    let text = if text.len() > MAX { refused(0, "LONGER THAN 4 KiB: THE REST LEFT OUT", ""); &text[..MAX] } else { text };
    for (i, raw) in text.split(|&b| b == b'\n').enumerate() {
        let Some(line) = core::str::from_utf8(raw).ok().filter(|l| l.is_ascii()) else { refused(i + 1, "NOT ASCII", ""); continue };
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() { continue; }
        let mut words = line.split_ascii_whitespace();
        let why = match (words.next(), words.next(), words.next(), words.next()) {
            (Some(verb @ ("disable" | "enable")), Some(name), None, None) => known(units, name).err().or_else(|| {
                for p in matching(units, name) { plan.off[p] = verb == "disable"; }
                None
            }),
            (Some("after"), Some(name), Some(other), None) => known(units, name).err().or_else(|| after(&mut plan, units, name, other).err()),
            _ => Some("NOT disable, enable OR after WITH ITS NAMES"),
        };
        if let Some(why) = why { refused(i + 1, why, line); }
    }
    // Off as it needs one that is off, through any chain of NEEDS (it is acyclic, so N rounds settle it).
    for _ in 0..N {
        for p in 0..N {
            if plan.off[p] || plan.needs[p].is_some() { continue; }
            let base = base(units[p]);
            plan.needs[p] = NEEDS.iter().filter(|(who, _)| *who == base).flat_map(|&(_, need)| matching(units, need)).find(|&q| plan.off[q] || plan.needs[q].is_some());
        }
    }
    plan
}

// A name the file may change: a unit init has, and not an essential one.
fn known<const N: usize>(units: &[&str; N], name: &str) -> Result<(), &'static str> {
    if matching(units, name).next().is_none() { return Err("UNKNOWN SERVICE"); }
    if !configurable(name) { return Err("ESSENTIAL: INIT ALWAYS STARTS IT"); }
    Ok(())
}

// `after name other`: every position of `name` waits for `other`'s first, unless `other` already starts after it by
// init's rules or the file's (a later `after` for the same name replaces an earlier one).
fn after<const N: usize>(plan: &mut Plan<N>, units: &[&str; N], name: &str, other: &str) -> Result<(), &'static str> {
    let first = matching(units, other).next().ok_or("UNKNOWN SERVICE")?;
    if base(name) == base(other) { return Err("A SERVICE AFTER ITSELF"); }
    let (mut kept, mut count) = ([(0, None); N], 0);
    for p in matching(units, name) { kept[count] = (p, plan.after[p].take()); count += 1; }
    let refused = if reaches(plan, units, first, name, false) { Some("CONTRADICTS INIT: THE OTHER NEEDS IT FIRST") }
                  else if reaches(plan, units, first, name, true) { Some("A CYCLE OF after") } else { None };
    for &(p, was) in &kept[..count] { plan.after[p] = if refused.is_some() { was } else { Some(first) }; }
    refused.map_or(Ok(()), Err)
}

// Whether position `from` starts after a position of `name`: through init's rules, and with `afters` the file's too.
fn reaches<const N: usize>(plan: &Plan<N>, units: &[&str; N], from: usize, name: &str, afters: bool) -> bool {
    let (mut seen, mut stack, mut depth) = ([false; N], [0usize; N], 1);
    stack[0] = from; seen[from] = true;
    while depth > 0 {
        depth -= 1;
        let p = stack[depth];
        if matching(units, name).any(|q| q == p) { return true; }
        for next in deps(units, p).chain(plan.after[p].filter(|_| afters)) {
            if !seen[next] { seen[next] = true; stack[depth] = next; depth += 1; }
        }
    }
    false
}

// The drivers whose disks may hold the store's own partition (307-KRN-0177, STO's 307).
pub const STORE_DRIVERS: [&str; 7] = ["nvme", "ahci", "usb_storage", "virtio_blk", "virtio_blk#1", "virtio_blk#2", "sunxi_mmc"];
// The VirtIO disks the block store may take whole, blank or its own.
pub const STORE_DISKS: [&str; 3] = ["virtio_blk", "virtio_blk#1", "virtio_blk#2"];
// The drivers whose disks vfs_server is given, the live system's volume in memory first (352-KRN-0268).
pub const VFS_DRIVERS: [&str; 9] = ["ramdisk#2", "ata", "ahci", "usb_storage", "virtio_blk", "virtio_blk#1", "virtio_blk#2", "nvme", "sunxi_mmc"];
