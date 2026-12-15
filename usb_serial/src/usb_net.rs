//! Bench-only net.wit card. One gadget, one stack client and read-only counters.
use super::{gadget::Gadget, usb_ether::{self, Decoder, MAX}, RECEIVED_CAP, POLL_MS};
use mind::idl::{net, wire};
use mind::ipc::Endpoint;

const DEPTH: usize = 16;
struct Rx {
    decoder: Decoder,
    frames: [[u8; MAX]; DEPTH],
    lengths: [usize; DEPTH],
    head: usize,
    count: usize,
    dropped: u64,
}
static mut RX: Rx = Rx {
    decoder: Decoder::new(), frames: [[0; MAX]; DEPTH], lengths: [0; DEPTH],
    head: 0, count: 0, dropped: 0,
};

impl Rx {
    fn push(&mut self, data: &[u8]) {
        for &b in data {
            match self.decoder.feed(b) {
                Ok(Some(frame)) if self.count < DEPTH => {
                    let tail = (self.head + self.count) % DEPTH;
                    self.frames[tail][..frame.len()].copy_from_slice(frame);
                    self.lengths[tail] = frame.len();
                    self.count += 1;
                }
                Ok(None) => (),
                _ => self.dropped += 1,
            }
        }
    }
    fn reset(&mut self) {
        self.decoder = Decoder::new();
        self.dropped += self.count as u64;
        self.count = 0;
    }
    fn room(&self) -> usize { if self.count == DEPTH { 0 } else { 4096 } }
}

fn online(g: &Gadget) -> bool { g.configured && g.dtr && !g.suspended }

pub fn serve(mut g: Gadget) {
    // The single service thread takes the static frame store exactly once.
    let rx = unsafe { &mut *core::ptr::addr_of_mut!(RX) };
    let mut scratch = [0u8; net::REQUEST_MAX];
    let mut tx = [0u8; usb_ether::ENCODED];
    let (mut sent, mut received) = (0, 0);
    let (mut up, mut resets) = (false, g.resets);
    mind::println!("[USB_NET] JR510 ACM ETHERNET V1");
    loop {
        g.serve(rx.room(), &mut |data| rx.push(data));
        if resets != g.resets || up != online(&g) {
            rx.reset();
            resets = g.resets;
            up = online(&g);
            mind::println!("[USB_NET] LINK {} TX={} RX={} DROP={}", up, sent, received, rx.dropped);
        }
        let Ok(msg) = Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, POLL_MS) else { continue };
        if msg.irq.is_some() { continue; }
        let reader = msg.badge & mind::network::BADGE_COUNTERS != 0;
        let (request, call) = match net::decode(&msg, RECEIVED_CAP, &mut scratch) {
            Ok(decoded) => decoded,
            Err(reason) => { if msg.is_call { let _ = wire::reject(reason); } continue; }
        };
        let unsupported = if reader { net::Error::Denied } else { net::Error::Invalid };
        let _ = match request {
            net::Request::Info => net::reply_info(call, Ok(&net::Info { mac: 0x024d43504f01, mtu: 1500, link: up })),
            net::Request::Counters => net::reply_counters(call, &net::Counters { sent, received, dropped: rx.dropped, interrupts: 0 }),
            net::Request::Offloads => net::reply_offloads(call, 0),
            net::Request::Attach { ring } => { let _ = mind::ipc::drop_cap(ring); net::reply_attach(call, Err(unsupported)) }
            net::Request::SendPartial { .. } => net::reply_send_partial(call, Err(unsupported)),
            net::Request::Kick => net::reply_kick(call, Err(unsupported)),
            net::Request::Wait if reader => wire::reject(wire::Reject::Invalid),
            net::Request::Wait => net::reply_wait(call, rx.count as u32),
            net::Request::Receive if reader => net::reply_receive(call, Err(net::Error::Denied)),
            net::Request::Receive if !up || rx.count == 0 => net::reply_receive(call, Err(net::Error::Empty)),
            net::Request::Receive => {
                let i = rx.head;
                rx.head = (i + 1) % DEPTH;
                rx.count -= 1;
                received += 1;
                net::reply_receive(call, Ok(&rx.frames[i][..rx.lengths[i]]))
            }
            net::Request::Send { frame } => {
                let result = if reader { Err(net::Error::Denied) } else if !up { Err(net::Error::NoDevice) }
                    else if let Some(n) = usb_ether::encode(frame, &mut tx) {
                        match g.write(&tx[..n], rx.room(), &mut |data| rx.push(data)) {
                            Ok(()) if resets == g.resets && online(&g) => { sent += 1; Ok(()) }
                            _ => Err(net::Error::Busy),
                        }
                    } else { Err(net::Error::Invalid) };
                net::reply_send(call, result)
            }
        };
    }
}
