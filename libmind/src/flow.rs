//! What the owner of a long-lived flow asks of the network stack about it (550-NET-0127).
use crate::idl::socket::{self, TcpState};
use crate::ipc::Endpoint;
use crate::sys::Result;

/// Whether a connection of `flow` runs on a card that a new one would no longer take: the default route went to another
/// card, as to Wi-Fi that came back, and the connection stays where it is for as long as its card is up. A client that
/// lives long asks this while it is idle and connects anew when it says so. It covers the connections a service made
/// through the flow too (`tls`), since they are the grant's.
pub fn moved(flow: Endpoint) -> Result<core::result::Result<bool, socket::Error>> {
    let cards = match socket::cards(flow)? { Ok(cards) => cards, Err(error) => return Ok(Err(error)) };
    let networks = match socket::interfaces(flow)? { Ok(networks) => networks, Err(error) => return Ok(Err(error)) };
    let default = cards.as_slice().iter().find(|c| c.default).map(|c| c.card);
    let mut start = 0;
    loop {
        let page = match socket::sockets(flow, start)? { Ok(page) => page, Err(error) => return Ok(Err(error)) };
        let up = |s: &&socket::SocketInfo| matches!(s.state, TcpState::Established | TcpState::CloseWait);
        if page.as_slice().iter().filter(up).any(|s| {
            crate::network::moved(s.card, s.remote_address, default, networks.as_slice().iter().map(|i| (i.card, i.address, i.prefix)))
        }) { return Ok(Ok(true)); }
        if page.as_slice().len() < 32 { return Ok(Ok(false)); }
        start += 32;
    }
}
