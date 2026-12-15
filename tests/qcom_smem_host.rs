//! Host tests for qcom_ipc's SMEM v12, TCSR hardware mutex, GLINK-over-SMEM and SMP2P (100005-MOB-0045).
//! Models the exact JR510 SMEM layout observed in `pil4.out` (`mind_wcn smem` after modem PIL auth):
//! 2 MiB window, `$TOC` with 6 partitions, modem-preallocated items 478(0x20), 480(0x4000), 435(0x158) in `0000-0001`.
//! Host models only; nothing here has run on the phone (MC-12.1, MC-12.2).
#![allow(dead_code)]

#[path = "../qcom_ipc/src/shm.rs"]
mod shm;
#[path = "../qcom_ipc/src/smem.rs"]
mod smem;
#[path = "../qcom_ipc/src/glink.rs"]
mod glink;
#[path = "../qcom_ipc/src/glink_smem.rs"]
mod glink_smem;
#[path = "../qcom_ipc/src/smp2p.rs"]
mod smp2p;

use glink::{Event, Glink};
use shm::{Doorbell, Link, Shared};
use smem::{
    Smem, SocInfo, TcsrMutex, HOST_ADSP, HOST_APPS, HOST_GLOBAL, HOST_INVALID, HOST_MODEM,
    ITEM_GLINK_NATIVE_DESC, ITEM_GLINK_NATIVE_FIFO0, ITEM_GLINK_NATIVE_FIFO1,
    ITEM_SMP2P_APPS_TO_MODEM, ITEM_SMP2P_MODEM_TO_APPS, ITEM_SOCINFO, PART_HEADER_SIZE,
    PART_MAGIC, PTABLE_ENTRY_SIZE, PTABLE_HEADER_SIZE, PTABLE_MAGIC, PTABLE_TAIL_SIZE,
    SMEM_INITIALIZED_OFF, SMEM_VERSION_OFF,
};
use smp2p::{InboundChange, Smp2p, FEATURE_SSR_ACK, FLAG_RESTART_DONE, ITEM_SIZE as SMP2P_SIZE};
use std::cell::RefCell;
use std::rc::Rc;

struct Mem(Rc<RefCell<Vec<u8>>>);
impl Mem {
    fn new(size: usize) -> Self { Self(Rc::new(RefCell::new(vec![0u8; size]))) }
    fn clone_handle(&self) -> Self { Self(self.0.clone()) }
}
impl Shared for Mem {
    fn len(&self) -> usize { self.0.borrow().len() }
    fn read32(&self, at: usize) -> u32 {
        assert_eq!(at & 3, 0);
        let b = self.0.borrow();
        u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
    }
    fn write32(&mut self, at: usize, value: u32) {
        assert_eq!(at & 3, 0);
        let mut b = self.0.borrow_mut();
        b[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
}

/// Models TCSR mutex hardware: writing nonzero acquires only if currently 0; writing 0 releases.
struct TcsrHw {
    regs: Rc<RefCell<Vec<u32>>>,
}
impl TcsrHw {
    fn new(count: usize) -> Self { Self { regs: Rc::new(RefCell::new(vec![0u32; count])) } }
    fn clone_handle(&self) -> Self { Self { regs: self.regs.clone() } }
    fn force_owner(&self, idx: usize, owner: u32) { self.regs.borrow_mut()[idx] = owner; }
}
impl Shared for TcsrHw {
    fn len(&self) -> usize { self.regs.borrow().len() * 4 }
    fn read32(&self, at: usize) -> u32 { self.regs.borrow()[at / 4] }
    fn write32(&mut self, at: usize, value: u32) {
        let mut r = self.regs.borrow_mut();
        let slot = &mut r[at / 4];
        if value == 0 { *slot = 0; }
        else if *slot == 0 { *slot = value; }
    }
}

#[derive(Clone)]
struct Bell(Rc<RefCell<usize>>);
impl Bell {
    fn new() -> Self { Self(Rc::new(RefCell::new(0))) }
    fn count(&self) -> usize { *self.0.borrow() }
}
impl Doorbell for Bell {
    fn ring(&mut self) { *self.0.borrow_mut() += 1; }
}

/// Builds a 2 MiB SMEM v12 image matching `pil4.out` after modem PIL boot.
fn build_pil4_smem() -> (Mem, TcsrHw) {
    let mut m = Mem::new(0x20_0000);
    m.write32(SMEM_VERSION_OFF, 12 << 16);
    m.write32(SMEM_INITIALIZED_OFF, 1);

    let toc = 0x20_0000 - PTABLE_TAIL_SIZE;
    m.write32(toc, PTABLE_MAGIC);
    m.write32(toc + 4, 1);
    let parts: &[(u32, u32, u16, u16, bool)] = &[
        (0x1ff000, 0x1000, HOST_INVALID, HOST_INVALID, false),
        (0x1cf000, 0x30000, HOST_APPS, HOST_ADSP, true),
        (0x153000, 0x7c000, HOST_APPS, HOST_MODEM, true),
        (0x133000, 0x20000, HOST_MODEM, HOST_ADSP, true),
        (0x001000, 0x132000, HOST_GLOBAL, HOST_GLOBAL, true),
        (0x000000, 0x1000, HOST_INVALID, HOST_INVALID, false),
    ];
    m.write32(toc + 8, parts.len() as u32);
    for (i, &(off, sz, h0, h1, has_prt)) in parts.iter().enumerate() {
        let e = toc + PTABLE_HEADER_SIZE + i * PTABLE_ENTRY_SIZE;
        m.write32(e, off);
        m.write32(e + 4, sz);
        m.write32(e + 8, 0);
        m.write32(e + 12, (h0 as u32) | ((h1 as u32) << 16));
        if has_prt {
            let p = off as usize;
            m.write32(p, PART_MAGIC);
            m.write32(p + 4, (h0 as u32) | ((h1 as u32) << 16));
            m.write32(p + 8, sz);
            m.write32(p + 12, PART_HEADER_SIZE as u32);
            m.write32(p + 16, sz);
        }
    }

    let tcsr = TcsrHw::new(8);
    let mut modem_lock = TcsrMutex::new(tcsr.clone_handle(), 3 * 4, 2);
    let mut smem = Smem::open(m.clone_handle()).unwrap();
    // Modem pre-allocates 605(0x20), 478(0x20), 480(0x4000), 435(0x158), 611(0x1000) in 0000-0001.
    let _ = smem.alloc(&mut modem_lock, HOST_APPS, HOST_MODEM, 605, 0x20, 4).unwrap();
    let _ = smem.alloc(&mut modem_lock, HOST_APPS, HOST_MODEM, ITEM_GLINK_NATIVE_DESC, 0x20, 4).unwrap();
    let _ = smem.alloc(&mut modem_lock, HOST_APPS, HOST_MODEM, ITEM_GLINK_NATIVE_FIFO1, 0x4000, 4).unwrap();
    let smp_in = smem.alloc(&mut modem_lock, HOST_APPS, HOST_MODEM, ITEM_SMP2P_MODEM_TO_APPS, SMP2P_SIZE, 4).unwrap();
    assert_eq!(smp_in.padded_size, 0x158);
    let _ = smem.alloc(&mut modem_lock, HOST_APPS, HOST_MODEM, 611, 0x1000, 4).unwrap();
    // Global socinfo (item 137) as reported in pil4.out.
    let soc = smem.alloc(&mut modem_lock, HOST_GLOBAL, HOST_GLOBAL, ITEM_SOCINFO, 0x28, 4).unwrap();
    smem.shm.write32(soc.offset, 0x3);
    smem.shm.write32(soc.offset + 4, 1);
    smem.shm.write32(soc.offset + 8, 0x0302_05ff);
    (m, tcsr)
}

#[test]
fn smem_v12_parses_pil4_layout_and_adopts_modem_items() {
    let (mem, tcsr) = build_pil4_smem();
    let mut smem = Smem::open(mem.clone_handle()).expect("valid SMEM v12");
    assert_eq!(smem.version, 12);
    assert_eq!(smem.toc_version, 1);
    assert_eq!(smem.socinfo(), Some(SocInfo { format: 3, id: 1, version: 0x0302_05ff }));

    // Existing modem items found without allocation.
    let desc = smem.get(HOST_APPS, HOST_MODEM, ITEM_GLINK_NATIVE_DESC).unwrap().unwrap();
    let fifo1 = smem.get(HOST_APPS, HOST_MODEM, ITEM_GLINK_NATIVE_FIFO1).unwrap().unwrap();
    let smp_in = smem.get(HOST_APPS, HOST_MODEM, ITEM_SMP2P_MODEM_TO_APPS).unwrap().unwrap();
    assert_eq!((desc.padded_size, fifo1.padded_size, smp_in.padded_size), (0x20, 0x4000, 0x158));
    assert_eq!(smem.get(HOST_APPS, HOST_MODEM, ITEM_GLINK_NATIVE_FIFO0).unwrap(), None);

    // Contended TCSR mutex 3 fails cleanly without modifying SMEM.
    tcsr.force_owner(3, 2); // held by modem
    let mut ap_lock = TcsrMutex::new(tcsr.clone_handle(), 3 * 4, 1);
    assert_eq!(smem.alloc(&mut ap_lock, HOST_APPS, HOST_MODEM, ITEM_GLINK_NATIVE_FIFO0, 0x4000, 3), Err(smem::Error::LockBusy));
    tcsr.force_owner(3, 0);

    // Adopting existing item returns the exact same offset; allocating 479 creates a fresh 0x4000 item.
    let desc_again = smem.alloc(&mut ap_lock, HOST_APPS, HOST_MODEM, ITEM_GLINK_NATIVE_DESC, 0x20, 4).unwrap();
    assert_eq!(desc_again.offset, desc.offset);
    let fifo0 = smem.alloc(&mut ap_lock, HOST_APPS, HOST_MODEM, ITEM_GLINK_NATIVE_FIFO0, 0x4000, 4).unwrap();
    assert_eq!(fifo0.padded_size, 0x4000);
    // Unaligned size pads cleanly to 8 bytes with padding_data recorded.
    let odd = smem.alloc(&mut ap_lock, HOST_APPS, HOST_MODEM, 500, 13, 4).unwrap();
    assert_eq!((odd.size, odd.padded_size), (13, 16));
    let found_odd = smem.get(HOST_APPS, HOST_MODEM, 500).unwrap().unwrap();
    assert_eq!(found_odd, odd);
}

#[test]
fn glink_over_smem_communicates_between_ap_and_model_modem() {
    let (mem, tcsr) = build_pil4_smem();
    let mut smem = Smem::open(mem.clone_handle()).unwrap();
    let mut ap_lock = TcsrMutex::new(tcsr.clone_handle(), 3 * 4, 1);

    let fifos = glink_smem::setup_fifos(&mut smem, &mut ap_lock, HOST_MODEM, 0x4000, 8).unwrap();
    assert_eq!((fifos.tx.length, fifos.rx.length), (0x4000, 0x4000));

    let ap_bell = Bell::new();
    let md_bell = Bell::new();
    let mut ap_link = glink_smem::open_link(mem.clone_handle(), fifos, ap_bell.clone());
    // Modem's view swaps tx and rx FIFOs.
    let mut md_link = Link {
        shm: mem.clone_handle(),
        rx: fifos.tx,
        tx: fifos.rx,
        reserve: glink_smem::SMEM_TX_RESERVE,
        door: md_bell.clone(),
    };

    let mut ap: Glink<0x4400> = Glink::new(false);
    let mut md: Glink<0x4400> = Glink::new(false);
    ap.start(&mut ap_link).unwrap();
    md.start(&mut md_link).unwrap();
    for _ in 0..8 {
        let _ = md.poll_one(&mut md_link).unwrap();
        let _ = ap.poll_one(&mut ap_link).unwrap();
    }
    let ap_ch = ap.open_channel(&mut ap_link, b"IPCRTR").unwrap();
    let md_ch = md.open_channel(&mut md_link, b"IPCRTR").unwrap();
    for _ in 0..8 {
        let _ = md.poll_one(&mut md_link).unwrap();
        let _ = ap.poll_one(&mut ap_link).unwrap();
    }
    assert!(ap.is_channel_open(ap_ch) && md.is_channel_open(md_ch));

    // Offer intents both ways and exchange a packet.
    ap.offer_intent(&mut ap_link, ap_ch, 0x800).unwrap();
    md.offer_intent(&mut md_link, md_ch, 0x800).unwrap();
    for _ in 0..4 {
        let _ = md.poll_one(&mut md_link).unwrap();
        let _ = ap.poll_one(&mut ap_link).unwrap();
    }
    ap.send(&mut ap_link, ap_ch, b"hello modem").unwrap();
    let ev = md.poll_one(&mut md_link).unwrap();
    assert_eq!(ev, Some(Event::Data { lcid: md_ch, len: 11 }));
    assert_eq!(md.last_rx(), b"hello modem");
}

#[test]
fn smp2p_ssr_ack_and_wlan_crash_bits() {
    let (mem, tcsr) = build_pil4_smem();
    let mut smem = Smem::open(mem.clone_handle()).unwrap();
    let mut ap_lock = TcsrMutex::new(tcsr.clone_handle(), 3 * 4, 1);

    // Inbound 435 already exists (from modem); AP allocates outbound 428.
    let in_item = smem.get(HOST_APPS, HOST_MODEM, ITEM_SMP2P_MODEM_TO_APPS).unwrap().unwrap();
    let out_item = smem.alloc(&mut ap_lock, HOST_APPS, HOST_MODEM, ITEM_SMP2P_APPS_TO_MODEM, SMP2P_SIZE, 4).unwrap();

    let ap_bell = Bell::new();
    let md_bell = Bell::new();
    let mut ap_smp = Smp2p::init(&mut smem.shm, out_item.offset, Some(in_item.offset), HOST_APPS, HOST_MODEM, ap_bell.clone()).unwrap();
    let master = ap_smp.add_outbound(&mut smem.shm, b"master-kernel").unwrap();

    // Model modem initializes item 435 with slave-kernel and wlan entries, and raises RESTART_DONE.
    let mut md_smp = Smp2p::init(&mut smem.shm, in_item.offset, Some(out_item.offset), HOST_MODEM, HOST_APPS, md_bell.clone()).unwrap();
    let slave = md_smp.add_outbound(&mut smem.shm, b"slave-kernel").unwrap();
    let wlan = md_smp.add_outbound(&mut smem.shm, b"wlan").unwrap();
    // Simulate modem toggling RESTART_DONE in item 435's flags word (+16).
    smem.shm.write32(in_item.offset + 16, FLAG_RESTART_DONE);

    let mut changes = [InboundChange { name: [0; 16], name_len: 0, old: 0, new: 0 }; 4];
    let n = ap_smp.poll(&mut smem.shm, &mut changes);
    assert_eq!(n, 0);
    assert!(ap_smp.ssr_ack_negotiated());
    // AP mirrored RESTART_DONE into RESTART_ACK (bit 1) in item 428's flags word (+16).
    assert_eq!(smem.shm.read32(out_item.offset + 16), smp2p::FLAG_RESTART_ACK);
    assert_eq!(smem.shm.read32(out_item.offset + 4), 1 | (FEATURE_SSR_ACK << 8));

    // Modem raises slave-kernel ready bit (0) and wlan force-fatal-error (bit 0) + early-crash (bit 1).
    md_smp.update_outbound(&mut smem.shm, slave, 1, 0).unwrap();
    md_smp.update_outbound(&mut smem.shm, wlan, 0b11, 0).unwrap();
    let n = ap_smp.poll(&mut smem.shm, &mut changes);
    assert_eq!(n, 2);
    assert_eq!(changes[0].name_bytes(), b"slave-kernel");
    assert_eq!(changes[0].raised(), 1);
    assert_eq!(changes[1].name_bytes(), b"wlan");
    assert_eq!(changes[1].raised(), 0b11);
    assert_eq!(ap_smp.inbound_value(b"wlan"), Some(0b11));

    // AP raises force-stop bit on master-kernel and rings doorbell.
    let bells_before = ap_bell.count();
    ap_smp.update_outbound(&mut smem.shm, master, 1 << 0, 0).unwrap();
    assert_eq!(ap_bell.count(), bells_before + 1);
    let n_md = md_smp.poll(&mut smem.shm, &mut changes);
    assert_eq!(n_md, 1);
    assert_eq!(changes[0].name_bytes(), b"master-kernel");
    assert_eq!(changes[0].raised(), 1);
}

fn modem_header(smem: &mut Smem<Mem>) -> usize {
    let input = smem.get(HOST_APPS, HOST_MODEM, ITEM_SMP2P_MODEM_TO_APPS).unwrap().unwrap().offset;
    for (i, w) in [0x504d_5324, 0x101, 1, 16, 0].iter().enumerate() {
        smem.shm.write32(input + 4 * i, *w);
    }
    input
}

#[test]
fn jr510_claim_waits_for_the_modem_and_publishes_ipa_in_the_first_notification() {
    let (mem, tcsr) = build_pil4_smem();
    let mut smem = Smem::open(mem.clone_handle()).unwrap();
    let mut lock = TcsrMutex::new(tcsr.clone_handle(), 12, 1);
    let before = mem.0.borrow().clone();
    assert_eq!(glink_smem::claim_jr510(&mut smem, &mut lock), Ok(None));
    assert_eq!(*mem.0.borrow(), before);
    let expected = modem_header(&mut smem);
    tcsr.force_owner(3, 2);
    assert_eq!(glink_smem::claim_jr510(&mut smem, &mut lock), Ok(None));
    assert_eq!(tcsr.read32(12), 2);
    tcsr.force_owner(3, 0);
    let (fifos, out, input) = glink_smem::claim_jr510(&mut smem, &mut lock).unwrap().unwrap();
    assert_eq!((fifos.desc_offset, fifos.tx.data, out, input), (0x153060, 0x158380, 0x158218, expected));
    assert_eq!(input, 0x1570a0);
    assert_eq!(tcsr.read32(12), 0);
    let bell = Bell::new();
    let mut ap = Smp2p::jr510(&mut smem.shm, out, input, bell.clone()).unwrap();
    assert_eq!(bell.count(), 1);
    assert_eq!(mem.read32(out + 12), 0x20010);
    assert_eq!(&mem.0.borrow()[out+20..out+33], b"master-kernel");
    assert_eq!(&mem.0.borrow()[out+40..out+44], b"ipa\0");
    assert_eq!(mem.read32(out + 56), 1);
    let owned = mem.0.borrow().clone();
    assert_eq!(glink_smem::claim_jr510(&mut smem, &mut lock), Err(glink_smem::Error::AlreadyOwned));
    assert_eq!(*mem.0.borrow(), owned);
    let mut md = Smp2p::init(&mut smem.shm, input, Some(out), HOST_MODEM, HOST_APPS, Bell::new()).unwrap();
    let slave = md.add_outbound(&mut smem.shm, b"slave-kernel").unwrap();
    md.update_outbound(&mut smem.shm, slave, 6, 0).unwrap();
    for i in 1..5 {
        let e = md.add_outbound(&mut smem.shm, &[b'a' + i]).unwrap();
        md.update_outbound(&mut smem.shm, e, 1, 0).unwrap();
    }
    let wlan = md.add_outbound(&mut smem.shm, b"wlan").unwrap();
    ap.poll(&mut smem.shm, &mut []);
    assert!(!ap.jr510_fatal());
    md.update_outbound(&mut smem.shm, wlan, 2, 0).unwrap();
    ap.poll(&mut smem.shm, &mut []);
    assert!(ap.jr510_fatal());
    md.update_outbound(&mut smem.shm, wlan, 0, 2).unwrap();
    md.update_outbound(&mut smem.shm, slave, 1, 0).unwrap();
    ap.poll(&mut smem.shm, &mut []);
    assert!(ap.jr510_fatal());
}

#[test]
fn jr510_claim_does_not_create_remote_items_or_adopt_live_fifos() {
    for (offset, value, wait) in [
        (0x15300c, 0x20, true), (0x15300c, 0x4090, true), (0x15300c, 0x5207, false),
        (0x153010, 0x6000, false), (0x153060, 8, false), (0x15306c, 0x4000, false),
        (0x157098, 8, false), (0x157098, 1 << 16, false), (0x1570a8, 0x10000, false),
        (0x1570ac, 0x110010, false), (0x153004, 0x20000, false),
    ] {
        let (mem, tcsr) = build_pil4_smem();
        let mut smem = Smem::open(mem.clone_handle()).unwrap();
        let mut lock = TcsrMutex::new(tcsr.clone_handle(), 12, 1);
        modem_header(&mut smem);
        smem.shm.write32(offset, value);
        let before = mem.0.borrow().clone();
        let result = glink_smem::claim_jr510(&mut smem, &mut lock);
        if wait { assert_eq!(result, Ok(None)); } else { assert!(result.is_err(), "offset={offset:x}"); }
        assert_eq!(*mem.0.borrow(), before);
        assert_eq!(tcsr.read32(12), 0);
    }
}

#[test]
fn smp2p_rejects_overlapping_unaligned_and_wrapping_ranges_before_writing() {
    let mut mem = Mem::new(1024);
    let bell = Bell::new();
    for (out, input) in [(0, 336), (2, 512), (0, 513), (usize::MAX - 3, 0), (0, usize::MAX - 3)] {
        assert!(Smp2p::jr510(&mut mem, out, input, bell.clone()).is_err());
    }
    assert_eq!(bell.count(), 0);
    assert!(mem.0.borrow().iter().all(|v| *v == 0));
}
