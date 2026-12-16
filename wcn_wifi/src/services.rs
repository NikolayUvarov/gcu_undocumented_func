//! JR510 modem services share one QRTR router and one ordered GLINK reply queue (100005-MOB-0045).
use crate::qcom_ipc::{qrtr::{self, Router, RxEvent, LOCAL_NODE_AP}, rmtfs, servloc, tftp};
use crate::replies::Replies;

const STORAGE_PORT: u32 = 14;
const RESPONSE: usize = 25;

pub trait ModemStorage {
    fn respond(&mut self, node: u32, port: u32, input: &[u8], out: &mut [u8]) -> Option<usize>;
}

impl<W: rmtfs::Window> ModemStorage for rmtfs::Storage<'_, W> {
    fn respond(&mut self, node: u32, port: u32, input: &[u8], out: &mut [u8]) -> Option<usize> {
        self.handle(node, port, input, out).ok()
    }
}

pub struct Services<'a> {
    pub router: Router,
    storage: Option<&'a mut dyn ModemStorage>,
}

impl<'a> Services<'a> {
    pub fn new(storage: Option<&'a mut dyn ModemStorage>) -> Result<Self, qrtr::Error> {
        let mut router = Router::new(LOCAL_NODE_AP);
        router.register_server(servloc::SERVICE_ID, servloc::INSTANCE_WORD, servloc::DEFAULT_PORT)?;
        for instance in [0, tftp::INSTANCE_WORD, 3] {
            router.register_server(tftp::SERVICE_ID, instance, tftp::DEFAULT_PORT)?;
        }
        if storage.is_some() {
            router.register_server(rmtfs::SERVICE_ID, rmtfs::INSTANCE, STORAGE_PORT)?;
        }
        Ok(Self { router, storage })
    }

    /// Consume storage requests here and leave the other application endpoints to their own state machines.
    pub fn receive<'b>(&mut self, wire: &'b [u8], replies: &mut Replies) -> Result<Option<RxEvent<'b>>, qrtr::Error> {
        let Ok(event) = self.router.on_rx(wire) else { return Ok(None); };
        let RxEvent::Data { src_node, src_port, dst_node, dst_port, payload } = event else { return Ok(None); };
        if dst_node != LOCAL_NODE_AP || src_node != 0 { return Ok(None); }
        if dst_port != STORAGE_PORT { return Ok(Some(event)); }
        let Some(storage) = self.storage.as_deref_mut() else { return Ok(None); };
        if self.router.remote_node() != Some(src_node) { return Ok(None); }
        let end = qrtr::HEADER_SIZE + payload.len();
        if wire.len() != end && wire.len() != ((end + 3) & !3) { return Ok(None); }
        // A full reply queue must never turn into an unacknowledged change to a modem volume.
        if replies.full() { return Err(qrtr::Error::TableFull); }
        let mut out = [0; RESPONSE];
        if let Some(n) = storage.respond(src_node, src_port, payload, &mut out) {
            let response = out.get(..n).ok_or(qrtr::Error::BufferTooSmall)?;
            replies.push(STORAGE_PORT, src_node, src_port, response)?;
        }
        Ok(None)
    }
}
