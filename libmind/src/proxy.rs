//! Where a client connects for a URL (104000-NET-0123): its server, or, in the proxy-only mode, its grant's proxy.
use crate::http::Url;
use crate::idl::socket;
use crate::ipc::Endpoint;

/// The address and port to connect to for `url`, whose host `address` is (0: the proxy looks it up, as
/// `socket::resolve` says it). Plain HTTP to a flow that has a proxy goes to the proxy, and `url` is marked for it. TLS keeps
/// its server's: the TLS service asks the flow itself and tunnels (tls.wit 2.2).
pub fn way(flow: Endpoint, url: &mut Url, address: u32) -> (u32, u16) {
    if url.https { return (address, url.port); }
    match socket::grant_proxy(flow) {
        Ok(Ok(proxy)) if proxy.port != 0 => { url.proxied = true; (proxy.address, proxy.port) }
        _ => { url.proxied = false; (address, url.port) }
    }
}
