// The board's decoder of pictures, where init gave the gateway a client of it (idl/picture.wit; the A733's `sunxi_ve`,
// 205-DRV-0186): a Motion JPEG frame decoded and scaled into the stream's pixels while the gateway takes packets. What it
// does not decode, or fails at, the gateway decodes itself, as on every other machine. when it is
// asked at all is trust.rs's.
use mind::abi::{CAP_GRANT, CAP_READ, CAP_WRITE};
use mind::idl::picture::{self, Error};
use mind::ipc::{self, Endpoint};
use mind::mem::Pages;
use super::trust::Trust;

pub struct Engine { client: Endpoint, data: Pages, limits: picture::Limits }

// Lends `pages` for one call, to be read only or written too, and takes them back.
fn lend<T>(pages: &Pages, writable: bool, call: impl FnOnce(usize) -> mind::Result<T>) -> mind::Result<T> {
    let root = pages.share()?;
    let result = ipc::mint(root, if writable { CAP_READ | CAP_WRITE | CAP_GRANT } else { CAP_READ }, 0, 0).and_then(call);
    let _ = ipc::revoke(root);
    let _ = ipc::drop_cap(root);
    result
}

impl Engine {
    /// The decoder behind `client`, when it answers.
    pub fn new(client: Endpoint) -> Option<Engine> {
        let limits = match picture::limits(client) { Ok(Ok(l)) => l, other => { mind::println!("[VIDEO] THE VIDEO ENGINE IS NOT USED: {:?}", other); return None } };
        let data = Pages::new(limits.bytes as usize)?;
        mind::println!("[VIDEO] MJPEG DECODED BY THE VIDEO ENGINE, UP TO {}X{}", limits.width, limits.height);
        Some(Engine { client, data, limits })
    }

    /// Starts on `jpeg`, a frame of `size`; whether it did.
    pub fn start(&mut self, jpeg: &[u8], size: (usize, usize), trust: &mut Trust) -> bool {
        if !trust.asks() { return false; }
        if jpeg.len() > self.limits.bytes as usize || size.0 > self.limits.width as usize || size.1 > self.limits.height as usize { trust.never("PAST ITS LIMITS"); return false; }
        self.data.as_mut_slice()[..jpeg.len()].copy_from_slice(jpeg);
        let (client, bytes) = (self.client, jpeg.len() as u32);
        match lend(&self.data, false, |slot| picture::start(client, bytes, slot)) {
            Ok(Ok(_)) => true,
            Ok(Err(Error::Unsupported)) => { trust.never("NOT A PICTURE IT DECODES"); false }
            _ => { trust.failed(); false }
        }
    }

    /// The picture started, waited for and written into `pixels` at `width` x `height`; whether it was.
    pub fn take(&mut self, pixels: &Pages, width: usize, height: usize, trust: &mut Trust) -> bool {
        let client = self.client;
        let taken = matches!(lend(pixels, true, |slot| picture::take(client, width as u16, height as u16, slot)), Ok(Ok(_)));
        if taken { trust.decoded(); } else { trust.failed(); }
        taken
    }
}
