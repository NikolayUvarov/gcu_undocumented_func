//! A TCP socket as the stack makes them (205-NET-0150): its buffers, and the congestion control that a send buffer past 8 KiB needs
//! (RFC 9293, 3.8.2). No kernel here: host tests.
use alloc::vec::Vec;
use smoltcp::socket::tcp;

/// What a connection may have on its way unacknowledged. 8 KiB a round trip was the limit of every upload.
pub const SEND: usize = 32 * 1024;
/// What either buffer is where the memory for the whole of it is not there.
pub const LEAST: usize = 8 * 1024;
/// What no buffer is taken from: the rest of the stack goes on with it. The set of a card's sockets alone takes 60 KiB at once as it grows.
pub const SPARE: usize = 128 * 1024;

fn buffer(bytes: usize) -> Option<tcp::SocketBuffer<'static>> {
    let mut data = Vec::new();
    data.try_reserve_exact(bytes).ok()?;
    data.resize(bytes, 0u8);
    Some(tcp::SocketBuffer::new(data))
}

/// A socket that receives into `receive` bytes and sends from SEND, each LEAST where the memory for it is not there; none without that either.
pub fn socket(receive: usize) -> Option<tcp::Socket<'static>> {
    // Held while the buffers are taken: they never have the last of the memory, whose end would be the stack's.
    let mut spare = Vec::<u8>::new();
    spare.try_reserve_exact(SPARE).ok()?;
    core::hint::black_box(&spare);
    let receive = buffer(receive).or_else(|| buffer(LEAST))?;
    let mut socket = tcp::Socket::new(receive, buffer(SEND).or_else(|| buffer(LEAST))?);
    socket.set_congestion_control(tcp::CongestionControl::Reno);
    Some(socket)
}
