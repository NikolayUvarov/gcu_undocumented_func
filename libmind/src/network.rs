//! Badges of network stack clients (idl/socket.wit 2.0, issue 102): who may do what is part of the capability.

/// The operator (the shell): every destination, no term or volume.
pub const BADGE_OPERATOR: u16 = 0xFFFE;
/// The policy broker's control client: registers and drops grants, opens no flows.
pub const BADGE_POLICY: u16 = 0xFFFF;
/// Application flow grants of the broker use badges from 1 up to this one (264-NET-0118).
pub const BADGE_APP_LAST: u16 = 0xFEFF;
/// Boot-service flow grants (prepared by `init`, PID 1) use badges from this one up to `BADGE_GRANT_LAST` (264-NET-0118).
pub const BADGE_BOOT_FIRST: u16 = 0xFF00;
/// Flow grants of the broker use badges from 1 up to this one.
pub const BADGE_GRANT_LAST: u16 = 0xFFFC;
/// The stack's own calls to itself, from the threads that hold its cards' `wait` (205-NET-0146): given to nobody.
pub const BADGE_LOOP: u16 = 0xFFFD;

/// Whether a stack client with `badge` belongs to a boot service or the operator, so it may draw on the boot-service
/// reserve (264-NET-0118, MC-5.2).
pub const fn boot_badge(badge: u16) -> bool {
    badge == BADGE_OPERATOR || (badge >= BADGE_BOOT_FIRST && badge <= BADGE_GRANT_LAST)
}

/// Socket and TLS session pool bounds and boot-service reserves (264-NET-0118, MC-5.2).
pub const SOCKETS_TOTAL: usize = 64;
pub const SOCKETS_BOOT_RESERVE: usize = 16;
pub const SOCKETS_PER_APP: usize = 24;
pub const SOCKETS_PER_BOOT: usize = 32;

pub const TLS_SESSIONS_TOTAL: usize = 48;
pub const TLS_SESSIONS_BOOT_RESERVE: usize = 12;
pub const TLS_SESSIONS_PER_APP: usize = 20;
pub const TLS_SESSIONS_PER_BOOT: usize = 24;

/// Why a socket or TLS session pool refused a request at its bound (264-NET-0118, MC-5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundRefusal {
    /// The client holds its own per-client maximum (`max`).
    ClientMax(usize),
    /// Non-boot clients hold `app_max`, keeping `reserve` for boot services (MC-5.2).
    BootReserve { app_max: usize, reserve: usize },
    /// The whole pool (`total`) is full.
    PoolMax(usize),
}

/// Pool capacity, boot-service reserve, and per-client bounds (264-NET-0118).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoolBounds { pub total: usize, pub boot_reserve: usize, pub per_app: usize, pub per_boot: usize }

pub const SOCKET_BOUNDS: PoolBounds = PoolBounds {
    total: SOCKETS_TOTAL, boot_reserve: SOCKETS_BOOT_RESERVE, per_app: SOCKETS_PER_APP, per_boot: SOCKETS_PER_BOOT,
};
pub const TLS_BOUNDS: PoolBounds = PoolBounds {
    total: TLS_SESSIONS_TOTAL, boot_reserve: TLS_SESSIONS_BOOT_RESERVE, per_app: TLS_SESSIONS_PER_APP, per_boot: TLS_SESSIONS_PER_BOOT,
};

impl PoolBounds {
    /// Maximum slots all non-boot application clients may hold together, leaving `boot_reserve` for boot services.
    pub const fn app_pool_max(self) -> usize { self.total - self.boot_reserve }
    /// Admits one more slot for a client (`boot`: boot service or operator), given `total_used`, `app_used` (all open
    /// non-boot slots), and `client_used` (this client's open slots).
    pub const fn admit(self, boot: bool, total_used: usize, app_used: usize, client_used: usize) -> Result<(), BoundRefusal> {
        let per_client = if boot { self.per_boot } else { self.per_app };
        if client_used >= per_client { return Err(BoundRefusal::ClientMax(per_client)); }
        if !boot && app_used >= self.app_pool_max() {
            return Err(BoundRefusal::BootReserve { app_max: self.app_pool_max(), reserve: self.boot_reserve });
        }
        if total_used >= self.total { return Err(BoundRefusal::PoolMax(self.total)); }
        Ok(())
    }
}

/// A client of the network policy broker that may only launch (idl/netpolicy.wit 1.2, 800-NET-0038): it prepares, takes
/// and binds grants and reads the policy, but may not change the policy or revoke a grant. The shell's has no badge.
pub const BADGE_LAUNCH: u16 = 1;

/// Whether a client of the policy broker with `badge` may change the policy and revoke grants: only one with no badge,
/// whose holder asks its user first (the shell, 108). A badge this version does not know changes nothing either.
pub fn may_change_policy(badge: u16) -> bool { badge == 0 }

/// A network card driver's client that only reads the card (idl/net.wit 1.3, 000-NET-0015): `info`, `counters`,
/// `offloads`.
pub const BADGE_COUNTERS: u16 = 1;

/// The 802.11 station's configuration client (idl/wifi.wit, 550-NET-0018): it reads; with BADGE_WIFI_CHANGE it may
/// also join, leave and forget. A station client without BADGE_WIFI is the network stack's card (idl/net.wit).
pub const BADGE_WIFI: u16 = 0x0100;
pub const BADGE_WIFI_CHANGE: u16 = 0x0300;
/// The station's own calls to itself, from the thread that holds its radio's `wait` (205-NET-0146): given to nobody.
pub const BADGE_WIFI_LOOP: u16 = 0x0400;
/// A radio's bands (idl/wlanhw.wit 1.1 `info`): 2.4 GHz, 5 GHz, and OFDM on 2.4 GHz (802.11g; without it 802.11b there).
pub const BAND_2GHZ: u8 = 1;
pub const BAND_5GHZ: u8 = 2;
pub const BAND_2GHZ_OFDM: u8 = 4;

/// A client of the TLS service that may not offer the device certificate (idl/tls.wit 1.2, 351-NET-0022): the one a
/// launcher lends to a program, so that it cannot sign in as the device.
pub const BADGE_TLS_NO_DEVICE: u16 = 1;
/// A client of the TLS service that may listen, the server role presenting the device certificate, but may not offer it as a
/// client (750-NET-0124): the Effector agent's, for one admitted operation's connection on a private interface.
pub const BADGE_TLS_LISTEN: u16 = 2;
/// Whether a TLS client badged `badge` may offer the device certificate as a client: an unbadged one alone (351-NET-0022, 750-NET-0124).
pub fn tls_client_certificate(badge: u16) -> bool { badge & (BADGE_TLS_NO_DEVICE | BADGE_TLS_LISTEN) == 0 }
/// Whether it may listen, the server role presenting the device certificate: not with BADGE_TLS_NO_DEVICE (tls.wit 1.3).
pub fn tls_listen(badge: u16) -> bool { badge & BADGE_TLS_NO_DEVICE == 0 }

/// The key service's signer (idl/keystore.wit, issue 103): the TLS service's client may ask for signatures.
pub const BADGE_KEY_SIGNER: u16 = 1;
/// The key service's Wi-Fi station (idl/keystore.wit 1.1, 550-NET-0024): `wlan`'s client may keep, list and forget
/// networks and ask for each handshake's keys.
pub const BADGE_KEY_STATION: u16 = 2;
/// The key service's SSH service (idl/keystore.wit 1.2, 351-NET-0027): `ssh`'s client may ask for `ssh-login`
/// signatures, and nothing else of the device key.
pub const BADGE_KEY_SSH: u16 = 3;
/// The key service's loader (idl/keystore.wit 1.4, 000-KRN-0182): the loader's client may ask for a client for each
/// program's secrets, which it lends in SLOT_SECRETS; it reads no secret itself.
pub const BADGE_KEY_LOADER: u16 = 4;
/// The block store's own secrets (idl/keystore.wit 1.5, 308-KRN-0183): `blockstore`'s client, which init alone lends
/// it in its slot 3, keeps and reads the store's volume keys, apart from every program's secrets.
pub const BADGE_KEY_BLOCKSTORE: u16 = 5;
/// The key service's passphrase (idl/keystore.wit 1.6, 308-NET-0055): the client that may `unlock` the device key sealed
/// under the owner's passphrase and set or change that passphrase; init is to lend it to the shell alone (308-KRN-0205).
pub const BADGE_KEY_PASSPHRASE: u16 = 6;
/// The badge of keystore's client init lends the SSH server, `sshd` (keystore.wit 1.8, 112-NET-0072): `sign` for
/// `ssh-host` alone, an SSH key exchange's hash, so the device key serves as the host key without leaving keystore.
pub const BADGE_KEY_SSH_HOST: u16 = 7;

/// Whether `address` (IPv4, its first byte in bits 24-31) is a public unicast address, which a browsing grant's rule
/// reaches (idl/socket.wit 2.7, a rule's address 0, 000-NET-0049). Not public: this network (0/8), the private ranges
/// (10/8, 172.16/12, 192.168/16), shared space (100.64/10), loopback (127/8), link-local (169.254/16), the IETF's
/// assignments (192.0.0/24), documentation (192.0.2/24, 198.51.100/24, 203.0.113/24), benchmarking (198.18/15),
/// multicast (224/4) and the reserved block with the broadcast address (240/4).
pub const fn public(address: u32) -> bool {
    const NOT_PUBLIC: [(u32, u32); 14] = [
        (0x0000_0000, 8), (0x0A00_0000, 8), (0x6440_0000, 10), (0x7F00_0000, 8), (0xA9FE_0000, 16), (0xAC10_0000, 12),
        (0xC000_0000, 24), (0xC000_0200, 24), (0xC0A8_0000, 16), (0xC612_0000, 15), (0xC633_6400, 24), (0xCB00_7100, 24),
        (0xE000_0000, 4), (0xF000_0000, 4),
    ];
    let mut i = 0;
    while i < NOT_PUBLIC.len() {
        let (network, bits) = NOT_PUBLIC[i];
        if address >> (32 - bits) == network >> (32 - bits) { return false; }
        i += 1;
    }
    true
}

/// Whether `address` is in the network of `prefix` bits of `network` (0 bits: every address; over 32: none).
pub const fn in_network(address: u32, network: u32, prefix: u8) -> bool {
    match prefix { 0 => true, 1..=32 => address >> (32 - prefix as u32) == network >> (32 - prefix as u32), _ => false }
}

/// The networks a listening grant's port may name at most (110-NET-0052).
pub const LISTEN_NETWORKS: usize = 4;

/// A listening grant's line of the network policy (110-NET-0052): `listen <program> tcp <port> from
/// <a.b.c.d>/<bits>[,<a.b.c.d>/<bits>...] [<seconds> [<bytes>]]`, at most LISTEN_NETWORKS networks, port not 0, each
/// network's host bits 0. Its program, port, networks (address, bits), how many, term and volume, or None.
pub fn listen_line(line: &str) -> Option<(&str, u16, [(u32, u8); LISTEN_NETWORKS], usize, Option<u32>, Option<u64>)> {
    let mut words = line.split_whitespace();
    if !words.next()?.eq_ignore_ascii_case("listen") { return None; }
    let program = words.next().filter(|p| (1..=16).contains(&p.len()))?;
    if !words.next()?.eq_ignore_ascii_case("tcp") { return None; }
    let port = words.next()?.parse::<u16>().ok().filter(|&p| p != 0)?;
    if !words.next()?.eq_ignore_ascii_case("from") { return None; }
    let (mut networks, mut count) = ([(0u32, 0u8); LISTEN_NETWORKS], 0);
    for network in words.next()?.split(',') {
        let (address, bits) = network.split_once('/')?;
        let mut octets = [0u8; 4];
        let mut parts = address.split('.');
        for octet in octets.iter_mut() { *octet = parts.next()?.parse().ok()?; }
        if parts.next().is_some() { return None; }
        let (address, bits) = (u32::from_be_bytes(octets), bits.parse::<u8>().ok().filter(|&b| b <= 32)?);
        // The host bits stay 0, so that a line says exactly which network it means.
        if bits < 32 && address & (u32::MAX >> bits) != 0 { return None; }
        if count == LISTEN_NETWORKS || networks[..count].contains(&(address, bits)) { return None; }
        networks[count] = (address, bits);
        count += 1;
    }
    let seconds = match words.next() { Some(s) => Some(s.parse().ok()?), None => None };
    let bytes = match words.next() { Some(b) => Some(b.parse().ok()?), None => None };
    if words.next().is_some() { return None; }
    Some((program, port, networks, count, seconds, bytes))
}

/// The ports a browsing grant may use at most.
pub const BROWSE_PORTS: usize = 4;

/// A rule line's term in seconds and volume in bytes (`<program> <address> <protocol> [<port> [<seconds> [<bytes>]]]`),
/// read whether its address resolves at the grant or waits for the network (100004-NET-0105).
pub fn line_limits(words: &[&str]) -> (Option<u32>, Option<u64>) {
    (words.get(4).and_then(|s| s.parse().ok()), words.get(5).and_then(|b| b.parse().ok()))
}

/// A browsing grant's target name (000-NET-0049, 264-NET-0117): a boot-disk program (1 to 16 bytes, no `/`), or a
/// helper inside an installed package (`<package>/<helper>`, up to 63 bytes, without `.elf`).
pub fn browse_target_ok(program: &str) -> bool {
    if !program.contains('/') {
        return (1..=16).contains(&program.len()) && program.bytes().all(|b| b.is_ascii_graphic());
    }
    if program.len() > 63 { return false; }
    let Some((pkg, helper)) = program.split_once('/') else { return false };
    let pkg_ok = (1..=32).contains(&pkg.len()) && !pkg.starts_with('-')
        && pkg.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let no_elf = !(helper.len() >= 4 && helper.as_bytes()[helper.len() - 4..].eq_ignore_ascii_case(b".elf"));
    let helper_ok = !helper.is_empty() && no_elf
        && helper.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'))
        && helper.split('/').all(|part| !part.is_empty() && part != "." && part != "..");
    pkg_ok && helper_ok
}

/// The program or `<package>/<helper>` identity (lowercased, without `.elf`) that `loader` runs `path` as
/// (264-NET-0117, 264-LBD-0003): `<package>/<helper>` for `data/apps/<package>/[<version>/]<file>` or
/// `apps:<package>/[<version>/]<file>` (matching `loader`'s `installed`), else the bare file stem (1 to 16 bytes,
/// never containing `/`); `None` for a malformed path.
pub fn program_identity<'a>(path: &str, out: &'a mut [u8; 64]) -> Option<&'a str> {
    if path.is_empty() || !path.bytes().all(|b| b.is_ascii_graphic()) { return None; }
    fn strip_elf(s: &str) -> &str {
        if s.len() >= 4 && s.as_bytes()[s.len() - 4..].eq_ignore_ascii_case(b".elf") { &s[..s.len() - 4] } else { s }
    }
    if let Some(rest) = path.strip_prefix("data/apps/").or_else(|| path.strip_prefix("apps:")) {
        if path.len() > 63 { return None; }
        let (pkg, rest) = rest.split_once('/')?;
        let pkg_ok = (1..=32).contains(&pkg.len()) && !pkg.starts_with('-')
            && pkg.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let file = match rest.split_once('/') { Some((v, f)) if digits(v) => f, _ => rest };
        let file_ok = !file.is_empty()
            && file.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'))
            && file.split('/').all(|part| !part.is_empty() && part != "." && part != "..");
        let helper = strip_elf(file);
        if !pkg_ok || !file_ok || helper.is_empty() || pkg.len() + 1 + helper.len() > 63 { return None; }
        for (i, b) in pkg.bytes().enumerate() { out[i] = b; }
        out[pkg.len()] = b'/';
        for (i, b) in helper.bytes().enumerate() { out[pkg.len() + 1 + i] = b.to_ascii_lowercase(); }
        return core::str::from_utf8(&out[..pkg.len() + 1 + helper.len()]).ok();
    }
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = strip_elf(file);
    if !(1..=16).contains(&stem.len()) || stem.contains('/') { return None; }
    for (i, b) in stem.bytes().enumerate() { out[i] = b.to_ascii_lowercase(); }
    core::str::from_utf8(&out[..stem.len()]).ok()
}

/// A browsing grant's line of the network policy (000-NET-0049, 264-NET-0117): `browse <program> public tcp
/// <port>[,<port>...] [<seconds> [<bytes>]]`, `<program>` a bare name (1 to 16 bytes) or `<package>/<helper>` (up to 63
/// bytes), at most BROWSE_PORTS ports, none 0. Its program, ports, term and volume, or None.
pub fn browse_line(line: &str) -> Option<(&str, [u16; BROWSE_PORTS], usize, Option<u32>, Option<u64>)> {
    let mut words = line.split_whitespace();
    if !words.next()?.eq_ignore_ascii_case("browse") { return None; }
    let program = words.next().filter(|p| browse_target_ok(p))?;
    if !words.next()?.eq_ignore_ascii_case("public") || !words.next()?.eq_ignore_ascii_case("tcp") { return None; }
    let (mut ports, mut count) = ([0u16; BROWSE_PORTS], 0);
    for port in words.next()?.split(',') {
        let port = port.parse::<u16>().ok().filter(|&p| p != 0)?;
        if count == BROWSE_PORTS || ports[..count].contains(&port) { return None; }
        ports[count] = port;
        count += 1;
    }
    let seconds = match words.next() { Some(s) => Some(s.parse().ok()?), None => None };
    let bytes = match words.next() { Some(b) => Some(b.parse().ok()?), None => None };
    if words.next().is_some() { return None; }
    Some((program, ports, count, seconds, bytes))
}

/// Whether a connection on `card` to `remote` would leave through another card if it were made now (550-NET-0127): the
/// default card is another one, and `remote` is not on the network of its own. `networks` gives each card's address and
/// prefix. False without a default card, and for loopback, which no card carries.
pub fn moved(card: u8, remote: u32, default: Option<u8>, mut networks: impl Iterator<Item = (u8, u32, u8)>) -> bool {
    let holds = |address: u32, prefix: u8| (1..=32).contains(&prefix) && (address ^ remote) >> (32 - prefix) == 0;
    default.is_some_and(|d| d != card) && remote >> 24 != 127 && !networks.any(|(c, address, prefix)| c == card && holds(address, prefix))
}
