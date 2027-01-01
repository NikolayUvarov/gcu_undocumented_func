// The board's decoder of pictures, where init gave the gateway a client of it (idl/picture.wit; the A733's `sunxi_ve`,
// 205-DRV-0186): a Motion JPEG frame decoded and scaled into the stream's pixels while the gateway takes packets. What it
// does not decode, or fails at, the gateway decodes itself, as on every other machine; when it is asked at all is trust.rs's.
// Two frames are with it at once where both have room, so that it works while the first is made pixels (205-DRV-0202).
use mind::abi::{CAP_GRANT, CAP_READ, CAP_WRITE};
use mind::idl::picture::{self, Error};
use mind::ipc::{self, Endpoint};
use mind::mem::Pages;
use mind::time::monotonic_ns;
use super::trust::Trust;

/// `held`: what it takes, and as many bytes to lend it a frame in, asked for with the first frame: init starts it when it will.
pub struct Engine { client: Endpoint, held: Option<(picture::Limits, Pages)> }

/// What became of a frame: it is picture N, it has no room beside the one kept, or the gateway decodes it.
pub enum Started { Yes(u32), NoRoom, No }

// Lends `pages` for one call, to be read only or written too, and takes them back.
fn lend<T>(pages: &Pages, writable: bool, call: impl FnOnce(usize) -> mind::Result<T>) -> mind::Result<T> {
    let root = pages.share()?;
    let result = ipc::mint(root, if writable { CAP_READ | CAP_WRITE | CAP_GRANT } else { CAP_READ }, 0, 0).and_then(call);
    let _ = ipc::revoke(root);
    let _ = ipc::drop_cap(root);
    result
}

impl Engine {
    pub fn new(client: Endpoint) -> Engine { Engine { client, held: None } }

    fn ready(&mut self) -> Option<&mut (picture::Limits, Pages)> {
        if self.held.is_none() {
            let Ok(Ok(limits)) = picture::limits(self.client) else { return None };
            self.held = Some((limits, Pages::new(limits.bytes as usize)?));
            mind::println!("[VIDEO] MJPEG GOES TO THE VIDEO ENGINE, UP TO {}X{}", limits.width, limits.height);
        }
        self.held.as_mut()
    }

    /// Starts on `jpeg`, a frame of `size`, beside picture `keep` (0: none), which is still to be taken.
    pub fn start(&mut self, jpeg: &[u8], size: (usize, usize), keep: u32, trust: &mut Trust) -> Started {
        if !trust.asks(monotonic_ns()) { return Started::No; }
        let client = self.client;
        let Some((limits, data)) = self.ready() else { trust.failed(monotonic_ns()); return Started::No };
        if jpeg.len() > limits.bytes as usize || size.0 > limits.width as usize || size.1 > limits.height as usize { trust.never("PAST ITS LIMITS"); return Started::No; }
        data.as_mut_slice()[..jpeg.len()].copy_from_slice(jpeg);
        match lend(data, false, |slot| picture::start(client, jpeg.len() as u32, keep, slot)) {
            Ok(Ok(number)) => Started::Yes(number),
            Ok(Err(Error::Busy)) => Started::NoRoom,
            Ok(Err(Error::Unsupported)) => { trust.never("NOT A PICTURE IT DECODES"); Started::No }
            _ => { trust.failed(monotonic_ns()); Started::No }
        }
    }

    /// Picture `number`, waited for and written into `pixels` at `width` x `height`; whether it was.
    pub fn take(&mut self, number: u32, pixels: &Pages, width: usize, height: usize, trust: &mut Trust) -> bool {
        let client = self.client;
        let taken = matches!(lend(pixels, true, |slot| picture::take(client, number, width as u16, height as u16, slot)), Ok(Ok(_)));
        if taken { trust.decoded(); } else { trust.failed(monotonic_ns()); }
        taken
    }
}
