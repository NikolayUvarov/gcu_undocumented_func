#![no_std]
#![no_main]
//! Test-only driver (QEMU `dma` suite, 205-KRN-0476), run in `usb_host`'s place as it holds registers (SLOT_DEV0) and a
//! DMA region of more than DMA_SYNC_MAX (SLOT_MEM): which capabilities MEM_MAP_CACHED takes, which ranges and directions
//! DMA_SYNC takes, and that both mappings of the region hold the same bytes. Each line ends in what it found, as init's log
//! shows it. Its callers are then answered as by a host with no device: usb_storage waits for its claim, and vfs_server for
//! usb_storage. Never packaged into the normal OS.
use mind::abi::*;
use mind::dev::{cap_info, Dma};
use mind::idl::{usb, wire};
use mind::ipc::Endpoint;
use mind::mem::{Mapping, Pages};
use mind::sys::{syscall, Error};

const FREE: usize = 60; // a slot nothing is in
const RECEIVED: usize = 61;

fn map(slot: usize, flags: usize) -> usize { syscall(SYSCALL_MEM_MAP, slot, flags, [0; 4]).result }
fn sync(address: usize, bytes: usize, direction: usize) -> usize { syscall(SYSCALL_DMA_SYNC, address, bytes, [direction, 0, 0, 0]).result }

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    check();
    mind::println!("[DMA] ENDED");
    loop {
        let Ok(request) = Endpoint::SERVICE.recv(RECEIVED) else { continue };
        match usb::decode(&request, RECEIVED) {
            Ok((usb::Request::Attach { buffer }, call)) => { let _ = mind::ipc::drop_cap(buffer); let _ = usb::reply_attach(call, Ok(())); }
            Ok((_, call)) => { let _ = usb::reply_claim(call, Err(Error::NotFound)); }
            Err(reason) => if request.is_call { let _ = wire::reject(reason); },
        }
    }
}

fn check() {
    let kinds = cap_info(SLOT_DEV0).0 == CAP_KIND_MMIO && cap_info(SLOT_MEM).0 == CAP_KIND_DMA;
    let (Some(own), Ok(registers), Ok(plain)) = (Pages::new(4096), Mapping::new(SLOT_DEV0), Mapping::new(SLOT_MEM)) else { mind::println!("[DMA] NOTHING TO TEST"); return };
    let memory = own.share().unwrap_or(FREE);
    let refused = map(SLOT_DEV0, MEM_MAP_CACHED) == ERR_INVALID && map(memory, MEM_MAP_CACHED) == ERR_INVALID
        && map(SLOT_MEM, MEM_MAP_CACHED | MEM_MAP_PRIVATE) == ERR_INVALID && map(SLOT_MEM, 4) == ERR_INVALID && map(FREE, MEM_MAP_CACHED) == ERR_RIGHTS;
    mind::println!("[DMA] KINDS={} MAPPINGS REFUSED={}", kinds, refused);

    let Ok(cached) = Mapping::new_cached(SLOT_MEM) else { mind::println!("[DMA] NOT MAPPED CACHED"); return };
    let (at, len) = (cached.address(), cached.len());
    let taken = [DMA_TO_DEVICE, DMA_FROM_DEVICE].iter().all(|&way| {
        sync(at, DMA_SYNC_MAX, way) == 0 && sync(at + len - DMA_SYNC_MAX, DMA_SYNC_MAX, way) == 0 && sync(at + len - 1, 1, way) == 0 && sync(at + 100, 4096, way) == 0
    });
    let wrong = [DMA_TO_DEVICE, DMA_FROM_DEVICE].iter().all(|&way| {
        let ranges = [(at, 0), (at, DMA_SYNC_MAX + 1), (at, DMA_SYNC_MAX + 64), (at, len), (at + len - 64, 65), (at + len, 1), (at - 1, 2), (at, usize::MAX), (at + 64, usize::MAX - at), (0, 64), (usize::MAX, 1)];
        // Memory of its own, its image, the registers and the same region mapped without the flag.
        let others = [own.address(), main as *const () as usize, registers.address(), plain.address()];
        ranges.iter().all(|&(address, bytes)| sync(address, bytes, way) == ERR_INVALID) && others.iter().all(|&address| sync(address, 64, way) == ERR_INVALID)
    });
    let ways = [0, 3, usize::MAX].iter().all(|&way| sync(at, 64, way) == ERR_INVALID);
    mind::println!("[DMA] {} BYTES: TAKEN={} RANGES REFUSED={} DIRECTIONS REFUSED={}", len, taken, wrong, ways);

    // Through libmind, which goes over the region in calls the kernel takes.
    let Ok(mut region) = Dma::map_cached(SLOT_MEM) else { mind::println!("[DMA] NO REGION"); return };
    let raw = |mapping: &Mapping, i: usize| unsafe { core::ptr::read_volatile((mapping.address() + i) as *const u8) };
    let pattern = |i: usize, salt: usize| ((i * 31 + (i >> 8) + salt) % 251) as u8;
    for (i, byte) in region.bytes(0, len).iter_mut().enumerate() { *byte = pattern(i, 1); }
    let out = region.to_device(0, len).is_ok() && (0..len).all(|i| raw(&plain, i) == pattern(i, 1));
    let before = region.from_device(0, len).is_ok();
    for i in 0..len { unsafe { core::ptr::write_volatile((plain.address() + i) as *mut u8, pattern(i, 2)) } }
    let back = before && region.from_device(0, len).is_ok() && region.bytes(0, len).iter().enumerate().all(|(i, &byte)| byte == pattern(i, 2));
    let past = region.to_device(len - 64, 128).is_err();
    drop(region);
    drop(cached);
    let gone = sync(at, 64, DMA_TO_DEVICE) == ERR_INVALID;
    mind::println!("[DMA] WRITTEN={} READ={} PAST THE END REFUSED={} UNMAPPED REFUSED={}", out, back, past, gone);
}
