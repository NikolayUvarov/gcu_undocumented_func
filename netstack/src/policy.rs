//! Flow grants (issue 102): what a client with a grant's badge may reach, for how long and how much. Registered only
//! by the policy broker; the stack checks every request with a grant's badge against them. A rule of address 0, TCP
//! only, reaches any public address on its port: a browsing grant (socket.wit 2.7, 000-NET-0049), whose every new host
//! is logged. A rule the user gave in answer to a grant's question is added to it (socket.wit 2.8); one given once ends
//! with the grant's first connection through it. A grant may listen on the TCP ports its listening rules name, and take
//! connections from the networks they name (socket.wit 2.9, 110-NET-0052). A grant reads its own rules (socket.wit 2.10),
//! and the host names the broker resolved its addresses from (socket.wit 2.12, 111-NET-0074), and where its proxy listens in the
//! proxy-only mode (socket.wit 2.15, 104000-NET-0121).
#[cfg(test)]
use crate::mind;
use alloc::vec::Vec;
use mind::idl::codec::Text;
use mind::idl::socket::{self, Error, ListenRule, Named, Protocol, Proxy, Rule};
use mind::network::{BADGE_GRANT_LAST, BADGE_OPERATOR, BADGE_POLICY};

pub const GRANTS: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bound { Unbound, First, Pid(u64), Program(Text<64>) }

pub struct Grant { pub badge: u16, rules: Vec<Rule>, expires: u64, budget: u64, pub sent: u64, pub received: u64, pub ended: bool, hosts: Vec<u32>, once: Vec<Rule>,
                  listen: Vec<ListenRule>, names: Vec<Named>, proxy: Proxy, bound: Bound }

// The public hosts a browsing grant has reached that the audit remembers; past them each new one is logged again.
const HOSTS: usize = 256;

pub enum Access { Operator, Policy, Grant(u16), Nothing }

pub fn access(badge: u16) -> Access {
    match badge { BADGE_OPERATOR => Access::Operator, BADGE_POLICY => Access::Policy, 1..=BADGE_GRANT_LAST => Access::Grant(badge), _ => Access::Nothing }
}

#[derive(Default)]
pub struct Policy { grants: Vec<Grant> }

impl Policy {
    pub fn set(&mut self, badge: u16, rules: &[Rule], seconds: u32, bytes: u64, now: u64) -> Result<(), Error> {
        if !(1..=BADGE_GRANT_LAST).contains(&badge) || rules.iter().any(|r| r.address == 0 && (r.protocol != Protocol::Tcp || r.port == 0)) { return Err(Error::Invalid); }
        // One set again keeps the task or the helper it is tied to (socket.wit 2.19).
        let bound = self.grants.iter().find(|g| g.badge == badge).map_or(Bound::Unbound, |g| g.bound);
        self.grants.retain(|g| g.badge != badge);
        if self.grants.len() >= GRANTS { return Err(Error::Limit); }
        self.grants.push(Grant { badge, rules: rules.to_vec(), expires: now + seconds as u64 * 1000, budget: bytes, sent: 0, received: 0, ended: false, hosts: Vec::new(), once: Vec::new(),
                                 listen: Vec::new(), names: Vec::new(), proxy: Proxy::default(), bound });
        Ok(())
    }
    pub fn drop(&mut self, badge: u16) -> bool { let before = self.grants.len(); self.grants.retain(|g| g.badge != badge); before != self.grants.len() }
    pub fn usage(&self, badge: u16, now: u64, sockets: u32) -> Option<socket::Usage> {
        self.grants.iter().find(|g| g.badge == badge).map(|g| socket::Usage { sent: g.sent, received: g.received, sockets, left_ms: g.expires.saturating_sub(now).min(u32::MAX as u64) as u32,
                                                                                      task: if let Bound::Pid(pid) = g.bound { pid } else { 0 } })
    }
    fn live(&self, badge: u16, now: u64) -> Result<&Grant, Error> {
        let grant = self.grants.iter().find(|g| g.badge == badge).ok_or(Error::Denied)?;
        if grant.ended || now >= grant.expires { return Err(Error::Denied); }
        if grant.sent + grant.received >= grant.budget { return Err(Error::Limit); }
        Ok(grant)
    }
    /// Whether grant `badge` may reach `address`:`port` over `protocol` (port 0 asks for any rule of the protocol).
    pub fn allows(&self, badge: u16, protocol: Protocol, address: u32, port: u16, now: u64) -> Result<(), Error> {
        let grant = self.live(badge, now)?;
        let public = address != 0 && mind::network::public(address);
        let matches = |r: &Rule| r.protocol == protocol && (address == 0 || r.address == address || (r.address == 0 && public)) && (r.port == 0 || port == 0 || r.port == port);
        if grant.rules.iter().any(matches) { Ok(()) } else { Err(Error::Denied) }
    }
    /// Whether grant `badge` may resolve a name at `server`:`port` when the stack's configured resolver is `configured`
    /// (socket.wit 2.16, 264-NET-0117): either by an explicit UDP rule, or by a `browse` rule through the configured resolver.
    pub fn allows_resolve(&self, badge: u16, server: u32, port: u16, (cfg_addr, cfg_port): (u32, u16), now: u64) -> Result<(), Error> {
        let target_ip = if server != 0 { server } else { cfg_addr };
        let target_port = if port != 0 { port } else { cfg_port };
        if target_ip != 0 && self.allows(badge, Protocol::Udp, target_ip, target_port, now).is_ok() { return Ok(()); }
        let grant = self.live(badge, now)?;
        let browses = grant.rules.iter().any(|r| r.address == 0 && r.protocol == Protocol::Tcp && r.port != 0);
        let on_configured = (server == 0 || (cfg_addr != 0 && server == cfg_addr)) && (port == 0 || port == cfg_port);
        if browses && on_configured { Ok(()) } else { Err(Error::Denied) }
    }
    /// Ties grant `badge` to task `pid` (`0`: a package helper's grant that latches onto its spawned task and refuses any
    /// second task; socket.wit 2.16, 264-NET-0117). Returns any earlier latched PID that differed from `pid`.
    pub fn bind(&mut self, badge: u16, pid: u64) -> Result<Option<u64>, Error> {
        let grant = self.grants.iter_mut().find(|g| g.badge == badge).ok_or(Error::NotFound)?;
        let displaced = match (grant.bound, pid) {
            (Bound::Pid(old), new) if new != 0 && old != new => Some(old),
            _ => None,
        };
        grant.bound = if pid == 0 { Bound::First } else { Bound::Pid(pid) };
        Ok(displaced)
    }
    /// Ties grant `badge` to verified `<package>/<helper>` identity `program` (socket.wit 2.17, 264-LBD-0003): only a
    /// live caller whose `loader::program-of(pid)` matches `program` latches its PID; any other task is refused `Denied`.
    pub fn bind_program(&mut self, badge: u16, program: &str) -> Result<(), Error> {
        if !program.contains('/') || !mind::network::browse_target_ok(program) { return Err(Error::Invalid); }
        let text = Text::new(program).ok_or(Error::Invalid)?;
        let grant = self.grants.iter_mut().find(|g| g.badge == badge).ok_or(Error::NotFound)?;
        grant.bound = Bound::Program(text);
        Ok(())
    }
    /// The PID grant `badge` is bound to (`0`: unbound; `u64::MAX`: waiting on `policy-program`; socket.wit 2.16–2.17).
    pub fn owner(&self, badge: u16, now: u64) -> Result<u64, Error> {
        let grant = self.live(badge, now)?;
        Ok(match grant.bound { Bound::Pid(pid) => pid, Bound::Program(_) => u64::MAX, Bound::Unbound | Bound::First => 0 })
    }
    /// Checks that `sender` may use grant `badge` directly (`direct`: false for calls a service like `tls` makes on a lent flow).
    pub fn check_caller(&mut self, badge: u16, sender: u64, direct: bool, now: u64) -> Result<(), Error> {
        self.check_caller_with(badge, sender, direct, now, |_| None)
    }
    /// Checks `sender` with `program_of` resolving `loader::program-of(pid)` when grant `badge` is armed by `bind_program`
    /// (socket.wit 2.17, 264-LBD-0003, MC-3.1, MC-3.8).
    pub fn check_caller_with<F>(&mut self, badge: u16, sender: u64, direct: bool, now: u64, mut program_of: F) -> Result<(), Error>
    where
        F: FnMut(u64) -> Option<Text<64>>,
    {
        self.live(badge, now)?;
        let Some(grant) = self.grants.iter_mut().find(|g| g.badge == badge) else { return Err(Error::Denied) };
        match grant.bound {
            Bound::Unbound => Ok(()),
            Bound::First => { if direct { grant.bound = Bound::Pid(sender); } Ok(()) }
            Bound::Pid(pid) if !direct || pid == sender => Ok(()),
            Bound::Pid(_) => Err(Error::Denied),
            Bound::Program(expected) => {
                if !direct || sender == 0 { return Err(Error::Denied); }
                if program_of(sender).is_some_and(|actual| actual.as_str().eq_ignore_ascii_case(expected.as_str())) {
                    grant.bound = Bound::Pid(sender);
                    Ok(())
                } else {
                    Err(Error::Denied)
                }
            }
        }
    }
    /// Admits and latches `pid` as the direct owner of grant `badge` (socket.wit 2.17 `grant-admit`, called by `tls::attach`).
    pub fn admit<F>(&mut self, badge: u16, pid: u64, now: u64, program_of: F) -> Result<(), Error>
    where
        F: FnMut(u64) -> Option<Text<64>>,
    {
        if pid == 0 { return Err(Error::Denied); }
        self.check_caller_with(badge, pid, true, now, program_of)
    }
    /// A connection grant `badge` may make: one that only its browsing rule allows is logged for its first new host.
    pub fn audit(&mut self, badge: u16, address: u32, port: u16) {
        let Some(grant) = self.grants.iter_mut().find(|g| g.badge == badge) else { return };
        if grant.rules.iter().any(|r| r.address == address) || grant.hosts.contains(&address) { return; }
        if grant.hosts.len() == HOSTS { grant.hosts.remove(0); }
        grant.hosts.push(address);
        let [a, b, c, d] = address.to_be_bytes();
        mind::println!("[NETSTACK] GRANT {} BROWSES A NEW PUBLIC HOST {}.{}.{}.{}:{} ({} SO FAR)", badge, a, b, c, d, port, grant.hosts.len());
    }
    /// Adds the TCP rule for `address`:`port` an answer gave grant `badge` (socket.wit 2.8); with `once` it ends with the
    /// grant's first connection through it.
    pub fn add_rule(&mut self, badge: u16, address: u32, port: u16, once: bool, now: u64) -> Result<(), Error> {
        if address == 0 || port == 0 { return Err(Error::Invalid); }
        self.live(badge, now)?;
        let Some(grant) = self.grants.iter_mut().find(|g| g.badge == badge) else { return Err(Error::NotFound) };
        let rule = Rule { address, port, protocol: Protocol::Tcp };
        // Given once and then for longer, it stays.
        if grant.rules.contains(&rule) { if !once { grant.once.retain(|r| *r != rule); } return Ok(()); }
        if grant.rules.len() >= 16 { return Err(Error::Limit); }
        grant.rules.push(rule);
        if once { grant.once.push(rule); }
        Ok(())
    }
    /// A connection grant `badge` makes to `address`:`port`: a rule given once for it ends now (socket.wit 2.8).
    pub fn spend(&mut self, badge: u16, address: u32, port: u16) {
        let Some(grant) = self.grants.iter_mut().find(|g| g.badge == badge) else { return };
        let rule = Rule { address, port, protocol: Protocol::Tcp };
        let Some(index) = grant.once.iter().position(|r| *r == rule) else { return };
        grant.once.remove(index);
        grant.rules.retain(|r| *r != rule);
        let [a, b, c, d] = address.to_be_bytes();
        mind::println!("[NETSTACK] GRANT {}: THE RULE GIVEN ONCE FOR {}.{}.{}.{}:{} ENDS WITH THIS CONNECTION", badge, a, b, c, d, port);
    }
    /// Who may connect to grant `badge`'s listening sockets (socket.wit 2.9), replacing what it had: a port and a network
    /// each, at most LISTEN_NETWORKS networks a port.
    pub fn set_listen(&mut self, badge: u16, rules: &[ListenRule]) -> Result<(), Error> {
        let bad = |r: &ListenRule| r.port == 0 || r.prefix > 32
            || rules.iter().filter(|o| o.port == r.port).count() > mind::network::LISTEN_NETWORKS;
        if rules.iter().any(bad) { return Err(Error::Invalid); }
        let grant = self.grants.iter_mut().find(|g| g.badge == badge).ok_or(Error::NotFound)?;
        grant.listen = rules.to_vec();
        Ok(())
    }
    /// Whether grant `badge` may listen on TCP `port` (socket.wit 2.9).
    pub fn may_listen(&self, badge: u16, port: u16, now: u64) -> Result<(), Error> {
        let grant = self.live(badge, now)?;
        if grant.listen.iter().any(|r| r.port == port) { Ok(()) } else { Err(Error::Denied) }
    }
    /// Whether grant `badge` listens on `port` on loopback (socket.wit 2.14): each of its rules for the port names a
    /// network inside 127.0.0.0/8.
    pub fn listens_on_loopback(&self, badge: u16, port: u16) -> bool {
        self.grants.iter().find(|g| g.badge == badge).is_some_and(|g| {
            let mut rules = g.listen.iter().filter(|r| r.port == port).peekable();
            rules.peek().is_some() && rules.all(|r| r.prefix >= 8 && r.network >> 24 == 127)
        })
    }
    /// Whether a peer at `address` may connect to grant `badge`'s listening socket on `port`: a live grant whose rule for
    /// the port names a network that holds it (socket.wit 2.9).
    pub fn admits(&self, badge: u16, port: u16, address: u32, now: u64) -> bool {
        self.live(badge, now).is_ok_and(|g| g.listen.iter().any(|r| r.port == port && mind::network::in_network(address, r.network, r.prefix)))
    }
    /// The rules of live grant `badge` (socket.wit 2.10): what it may reach, as registered and as the user's answers added.
    pub fn rules(&self, badge: u16, now: u64) -> Result<&[Rule], Error> { self.live(badge, now).map(|g| g.rules.as_slice()) }
    /// The host names behind grant `badge`'s addresses, replacing what it had (socket.wit 2.12): each an address one of
    /// its rules names.
    pub fn set_names(&mut self, badge: u16, names: &[Named]) -> Result<(), Error> {
        let grant = self.grants.iter_mut().find(|g| g.badge == badge).ok_or(Error::NotFound)?;
        if names.iter().any(|n| n.name.as_str().is_empty() || n.address == 0 || !grant.rules.iter().any(|r| r.address == n.address)) { return Err(Error::Invalid); }
        grant.names = names.to_vec();
        Ok(())
    }
    /// Rules added to grant `badge`'s after it was made: its host names that resolved once the network was up (socket.wit
    /// 2.12). Its term and volume stay as they were.
    pub fn add_rules(&mut self, badge: u16, rules: &[Rule]) -> Result<(), Error> {
        if rules.iter().any(|r| r.address == 0) { return Err(Error::Invalid); }
        let grant = self.grants.iter_mut().find(|g| g.badge == badge).ok_or(Error::NotFound)?;
        let new: Vec<Rule> = rules.iter().copied().filter(|r| !grant.rules.contains(r)).collect();
        if grant.rules.len() + new.len() > 16 { return Err(Error::Limit); }
        grant.rules.extend(new);
        Ok(())
    }
    /// Where grant `badge`'s proxy listens, replacing what it had (socket.wit 2.15): on loopback, or none (both 0).
    pub fn set_proxy(&mut self, badge: u16, proxy: Proxy) -> Result<(), Error> {
        let grant = self.grants.iter_mut().find(|g| g.badge == badge).ok_or(Error::NotFound)?;
        let none = proxy == Proxy::default();
        if !none && (proxy.port == 0 || proxy.address >> 24 != 127) { return Err(Error::Invalid); }
        grant.proxy = proxy;
        Ok(())
    }
    /// Where a live grant's proxy listens (socket.wit 2.15).
    pub fn proxy(&self, badge: u16, now: u64) -> Result<Proxy, Error> { self.live(badge, now).map(|g| g.proxy) }
    /// Whether a live grant reaches its servers through a proxy, which then looks up their names (socket.wit 2.18).
    pub fn has_proxy(&self, badge: u16, now: u64) -> bool { self.proxy(badge, now).is_ok_and(|p| p.port != 0) }
    /// A live grant's host names (socket.wit 2.12).
    pub fn names(&self, badge: u16, now: u64) -> Result<&[Named], Error> { self.live(badge, now).map(|g| g.names.as_slice()) }
    /// Any request of a live grant (sockets it already holds).
    pub fn alive(&self, badge: u16, now: u64) -> Result<(), Error> { self.live(badge, now).map(drop) }
    pub fn charge(&mut self, badge: u16, sent: usize, received: usize) {
        if let Some(g) = self.grants.iter_mut().find(|g| g.badge == badge) { g.sent += sent as u64; g.received += received as u64; }
    }
    /// Grants that just ran out of time or volume: their sockets are closed once (the record stays, answering denied).
    pub fn ended(&mut self, now: u64) -> Vec<u16> {
        let mut ended = Vec::new();
        for g in self.grants.iter_mut().filter(|g| !g.ended && (now >= g.expires || g.sent + g.received >= g.budget)) { g.ended = true; ended.push(g.badge); }
        ended
    }
}
