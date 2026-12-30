#![no_std]
#![no_main]
//! Standalone parallel-phase `imagedecoder.elf` helper (`264-LBD-0003`) using `mind::png` over the exact
//! `LbdImgHeader` IPC/SHM protocol when `libladybird_mind_imagedecoder.a` has not been built yet.

extern crate alloc;

#[path = "../ipc_proto.rs"]
mod ipc_proto;

use ipc_proto::*;
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_NETWORK};
use mind::idl::socket;
use mind::ipc::{self, Endpoint, Message};
use mind::mem::Mapping;
use mind::png;

const RECV_IGNORE_SLOT: usize = 47;

mind::request!(0, memory: 64);

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("imagedecoder — Ladybird capability-isolated ImageDecoder helper (264-LBD-0003).");
    let mapping = match Mapping::new(LBD_SLOT_SHM) {
        Ok(m) if m.len() >= LBD_IMG_SHM_BYTES => m,
        _ => mind::process::exit_with(10),
    };
    let base = mapping.as_ptr::<u8>();
    let ep = Endpoint(LBD_SLOT_CMD_EP);

    loop {
        let Ok(req) = ep.recv(RECV_IGNORE_SLOT) else {
            continue;
        };
        if req.cap_received {
            let _ = ipc::drop_cap(RECV_IGNORE_SLOT);
        }
        if !req.is_call {
            continue;
        }
        let hdr = unsafe { &mut *base.cast::<LbdImgHeader>() };
        match req.data[0] {
            IMG_CMD_PING => {
                let _ = ipc::reply(&Message::new(0, 1));
            }
            IMG_CMD_DECODE => {
                let enc_len = hdr.encoded_len as usize;
                hdr.status = -1;
                hdr.width = 0;
                hdr.height = 0;
                hdr.pixels_len = 0;
                hdr.error_msg.fill(0);
                if enc_len == 0 || enc_len > LBD_IMG_ENC_CAP {
                    write_cstr(&mut hdr.error_msg, "encoded_len out of bounds");
                    let _ = ipc::reply(&Message::new(usize::MAX, 0));
                    continue;
                }
                let enc_slice = unsafe { core::slice::from_raw_parts(base.add(LBD_IMG_ENC_OFF), enc_len) };
                let pix_slice = unsafe { core::slice::from_raw_parts_mut(base.add(LBD_IMG_PIX_OFF), LBD_IMG_PIX_CAP) };
                let fmt = hdr.out_format;
                let Some((pw, ph)) = png::size(enc_slice) else {
                    write_cstr(&mut hdr.error_msg, "unsupported or malformed PNG");
                    let _ = ipc::reply(&Message::new(usize::MAX, 0));
                    continue;
                };
                let total = pw.saturating_mul(ph).saturating_mul(4);
                if pw == 0 || ph == 0 || total > LBD_IMG_PIX_CAP {
                    write_cstr(&mut hdr.error_msg, "decoded image exceeds SHM");
                    let _ = ipc::reply(&Message::new(usize::MAX, 0));
                    continue;
                }
                match png::decode(enc_slice, 0x00FF_FFFF, 2048, &mut |row_y, row_px| {
                    let row_off = row_y * pw * 4;
                    for (x, &rgb) in row_px.iter().enumerate() {
                        let r = ((rgb >> 16) & 0xFF) as u8;
                        let g = ((rgb >> 8) & 0xFF) as u8;
                        let b = (rgb & 0xFF) as u8;
                        let o = row_off + x * 4;
                        if fmt == LBD_IMG_FMT_BGRA8888 {
                            pix_slice[o] = b;
                            pix_slice[o + 1] = g;
                            pix_slice[o + 2] = r;
                            pix_slice[o + 3] = 0xFF;
                        } else {
                            pix_slice[o] = r;
                            pix_slice[o + 1] = g;
                            pix_slice[o + 2] = b;
                            pix_slice[o + 3] = 0xFF;
                        }
                    }
                }) {
                    Ok((w, h)) => {
                        hdr.status = 0;
                        hdr.width = w as u32;
                        hdr.height = h as u32;
                        hdr.pixels_len = (w * h * 4) as u32;
                        let packed = ((w) << 32) | h;
                        let _ = ipc::reply(&Message::new(0, packed));
                    }
                    Err(why) => {
                        write_cstr(&mut hdr.error_msg, why);
                        let _ = ipc::reply(&Message::new(usize::MAX, 0));
                    }
                }
            }
            IMG_CMD_PROBE_ISOLATION => {
                hdr.probe_caps_mask = current_caps_mask();
                let no_net_cap = mind::dev::cap_info(SLOT_NETWORK).0 != CAP_KIND_ENDPOINT;
                let net_call_failed = !matches!(socket::udp_open(Endpoint(SLOT_NETWORK), 0), Ok(Ok(_)));
                hdr.probe_net_denied = u32::from(no_net_cap && net_call_failed && (hdr.probe_caps_mask & (LBD_CAP_MASK_NET | LBD_CAP_MASK_TLS)) == 0);
                let _ = ipc::reply(&Message::new(hdr.probe_net_denied as usize, hdr.probe_caps_mask as usize));
            }
            IMG_CMD_SHUTDOWN => {
                let _ = ipc::reply(&Message::new(0, 0));
                drop(mapping);
                mind::process::exit_with(0);
            }
            _ => {
                let _ = ipc::reply(&Message::new(usize::MAX, 0));
            }
        }
    }
}
