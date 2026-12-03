// Host cases of the Ryzen GPU's compute driver (178-DRV-0128, phase 1): its register windows against display's
// registers, the PM4 packets read back, one queue's MQD and load against a model of the HQDs, the page tables walked
// as the hub walks them, code objects written here byte by byte, a dispatch run through a model of the CP's SH
// registers, and the microcode headers and PSP buffers at the offsets amdgpu_ucode.h and psp_gfx_if.h give.
#![allow(dead_code)]
extern crate alloc;
#[path = "../gfx9_compute/src/code_object.rs"] mod code_object;
#[path = "../gfx9_compute/src/dispatch.rs"] mod dispatch;
#[path = "../gfx9_compute/src/firmware.rs"] mod firmware;
#[path = "../gfx9_compute/src/msgpack.rs"] mod msgpack;
#[path = "../gfx9_compute/src/pm4.rs"] mod pm4;
#[path = "../gfx9_compute/src/queue.rs"] mod queue;
#[path = "../gfx9_compute/src/regs.rs"] mod regs;
#[path = "../gfx9_compute/src/vm.rs"] mod vm;
// display's register map, to show the two drivers' windows apart.
#[path = "../display/src/timing.rs"] mod timing;
#[path = "../display/src/dcn.rs"] mod dcn;

use std::collections::HashMap;

// --- regs ---

#[test]
fn registers_sit_where_the_headers_put_them() {
    // Byte offsets computed apart from regs.rs, from renoir_ip_offset.h's bases and gc_9_0_offset.h's offsets.
    for (reg, byte) in [(regs::GRBM_STATUS, 0x8010), (regs::GRBM_GFX_CNTL, 0x8088), (regs::CP_MEC_CNTL, 0x8234),
                        (regs::CP_HQD_ACTIVE, 0xC91C), (regs::CP_MQD_BASE_ADDR, 0xC914), (regs::CP_HQD_PQ_WPTR_HI, 0xC9F0),
                        (regs::VM_CONTEXT0_CNTL, 0xA200), (regs::MC_VM_FB_LOCATION_BASE, 0xA600), (regs::RLC_CNTL, 0x3B000),
                        (regs::GRBM_GFX_INDEX, 0x30800), (regs::SCRATCH_REG0, 0x30100), (regs::GPU_HDP_FLUSH_REQ, 0x3898),
                        (regs::GPU_HDP_FLUSH_DONE, 0x389C), (regs::HDP_MEM_COHERENCY_FLUSH_CNTL, 0x385C),
                        (regs::HDP_READ_CACHE_INVALIDATE, 0x3FC4), (regs::MP0_C2PMSG_64, 0x58200), (regs::MP0_C2PMSG_81, 0x58244),
                        (regs::MP1_C2PMSG_66, 0x58A08), (regs::MP1_C2PMSG_90, 0x58A68), (regs::SMUIO_GFX_MISC_CNTL, 0x5A320)] {
        assert_eq!(reg.offset(), byte);
    }
    // The SH registers dispatch.rs names by dword address are GC segment 0's.
    assert_eq!(dispatch::sh::COMPUTE_PGM_LO * 4, 0xB830);
    assert_eq!(dispatch::sh::COMPUTE_USER_DATA_0 * 4, 0xB900);
}

#[test]
fn a_register_outside_the_windows_or_on_displays_mailbox_is_refused() {
    assert_eq!(regs::Reg::new(0x42000), Err(regs::RegError::MsiX));
    assert_eq!(regs::Reg::new(0x8002), Err(regs::RegError::Unaligned));
    assert_eq!(regs::Reg::new(0xD300), Err(regs::RegError::Outside)); // DCN segment 2's first register
    assert_eq!(regs::Reg::new(0x68000), Err(regs::RegError::Outside)); // MMHUB
    for m in regs::DISPLAY_MAILBOX { assert_eq!(regs::Reg::new(m), Err(regs::RegError::DisplaysMailbox)); }
    assert!(regs::Reg::new(0xCFFC).is_ok() && regs::Reg::new(0xD000).is_err());
}

#[test]
fn display_and_compute_share_only_the_mp_page() {
    let in_any = |o: u32, ws: &[std::ops::Range<u32>]| ws.iter().any(|w| w.contains(&o));
    let compute: Vec<_> = regs::WINDOWS.iter().map(|w| w.bytes.clone()).collect();
    let mut seen = 0;
    for r in dcn::ALL {
        for i in 0..r.instances() {
            let Some(reg) = r.at(i) else { continue };
            let o = reg.offset();
            seen += 1;
            assert!(in_any(o, &regs::DISPLAY_WINDOWS), "{} {} at {:#x} outside display's windows after the split", r.name(), i, o);
            assert!(!in_any(o, &compute), "{} {} at {:#x} in a compute window", r.name(), i, o);
        }
    }
    assert!(seen > 182);
    for m in dcn::SMU_MAILBOX { assert!(in_any(m, &regs::DISPLAY_WINDOWS) && in_any(m, &compute)); }
    // Page by page: the MP page is the only one both hold, and the compute windows say so.
    for w in &regs::WINDOWS {
        let shared = (w.bytes.start..w.bytes.end).step_by(0x1000).any(|p| in_any(p, &regs::DISPLAY_WINDOWS));
        assert_eq!(shared, w.shared_with_display, "{}", w.what);
    }
    assert_ne!(regs::MP1_C2PMSG_66.offset(), dcn::SMU_MAILBOX[0]);
}

// --- pm4 ---

#[test]
fn a_type3_header_is_soc15ds_packet3() {
    assert_eq!(pm4::header(pm4::op::SET_SH_REG, 1), 0xC001_7600);
    assert_eq!(pm4::header(pm4::op::RELEASE_MEM, 6), 0xC006_4900);
    assert_eq!(pm4::header(pm4::op::NOP, 0x3FFF), 0xFFFF_1000);
}

#[test]
fn packets_read_back_as_written() {
    let mut s = pm4::Stream::new();
    s.set_sh_reg(0x2E12, &[0x11, 0x22]).unwrap();
    s.set_uconfig_reg(0xC040, &[7]).unwrap();
    s.dispatch_direct([3, 2, 1], 5).unwrap();
    s.event_write(pm4::CS_PARTIAL_FLUSH, 4).unwrap();
    s.write_data_mem(0xF4_0000_1000, &[9, 8]).unwrap();
    s.hdp_flush(0xE26, 0xE27, 4).unwrap();
    s.acquire_mem_all().unwrap();
    s.release_mem_fence(0xF4_0000_2004, 0xABCD).unwrap();
    s.pad(8);
    assert_eq!(s.len() % 8, 0);
    let p = pm4::read(&s.dw).unwrap();
    let ops: Vec<u8> = p.iter().map(|p| p.opcode).collect();
    assert_eq!(&ops[..8], &[0x76, 0x79, 0x15, 0x46, 0x37, 0x3C, 0x58, 0x49]);
    assert!(ops[8..].iter().all(|&o| o == pm4::op::NOP));
    assert_eq!(p[0].body, &[0x212, 0x11, 0x22]);
    assert_eq!(p[1].body, &[0x40, 7]);
    assert_eq!(p[2].body, &[3, 2, 1, 5]);
    assert_eq!(p[3].body, &[0x407]);
    assert_eq!(p[4].body, &[(5 << 8) | (1 << 20), 0x1000, 0xF4, 9, 8]);
    assert_eq!(p[5].body, &[3 | (1 << 6), 0xE26, 0xE27, 4, 4, 0x20]);
    // RELEASE_MEM: CACHE_FLUSH_AND_INV_TS_EVENT, index 5, the caches' actions; 32-bit data; the address and the value.
    let r = p[7].body;
    assert_eq!(r[0] & 0x3F, 0x14);
    assert_eq!((r[0] >> 8) & 0xF, 5);
    assert_eq!(r[0] & ((1 << 15) | (1 << 16) | (1 << 17) | (1 << 21)), (1 << 15) | (1 << 16) | (1 << 17) | (1 << 21));
    assert_eq!(r[1], 1 << 29);
    assert_eq!(&r[2..], &[0x0000_2004, 0xF4, 0xABCD, 0, 0]);
}

#[test]
fn a_packet_that_cannot_be_written_is_refused() {
    let mut s = pm4::Stream::new();
    assert_eq!(s.set_sh_reg(0x2BFF, &[1]), Err(pm4::Pm4Error::OutOfRange));
    assert_eq!(s.set_sh_reg(0x2FFF, &[1, 2]), Err(pm4::Pm4Error::OutOfRange));
    assert_eq!(s.set_uconfig_reg(0x2E00, &[1]), Err(pm4::Pm4Error::OutOfRange));
    assert_eq!(s.set_sh_reg(0x2E00, &[]), Err(pm4::Pm4Error::Length));
    assert_eq!(s.dispatch_direct([1, 0, 1], 1), Err(pm4::Pm4Error::Empty));
    assert_eq!(s.release_mem_fence(0x1002, 1), Err(pm4::Pm4Error::Unaligned));
    assert!(s.is_empty());
    assert_eq!(pm4::read(&[0x8000_0000]), Err(pm4::ReadError::NotType3(0)));
    assert_eq!(pm4::read(&[pm4::header(pm4::op::DISPATCH_DIRECT, 3), 1, 1]), Err(pm4::ReadError::Truncated(0)));
}

// --- queue ---

fn setup() -> queue::QueueSetup {
    queue::QueueSetup { me: 1, pipe: 0, queue: 0, vmid: 0, mqd: 0xF4_0380_0000, ring: 0xF4_0381_0000, ring_bytes: 64 * 1024,
                        eop: 0xF4_0380_1000, rptr_report: 0xF4_0380_2000, wptr_poll: 0xF4_0380_2008, doorbell: None, wptr: 0x40 }
}

#[test]
fn the_mqd_holds_the_queue_as_amdgpu_sets_it() {
    let m = queue::build_mqd(&setup(), &queue::HqdReads::RESET).unwrap();
    use queue::mqd::*;
    assert_eq!(m[HEADER], 0xC031_0800);
    assert_eq!(m[CP_HQD_PQ_BASE_LO], 0xF403_8100); // bits 39:8
    assert_eq!(m[CP_HQD_PQ_BASE_HI], 0);
    assert_eq!(m[CP_HQD_EOP_BASE_ADDR_LO], (0xF4_0380_1000u64 >> 8) as u32);
    let f = |v: u32, fd: regs::Field| fd.get(v);
    assert_eq!(f(m[CP_HQD_PQ_CONTROL], regs::field::CP_HQD_PQ_CONTROL_QUEUE_SIZE), 13); // 2^(13+1) dwords = 64 KiB
    assert_eq!(f(m[CP_HQD_PQ_CONTROL], regs::field::CP_HQD_PQ_CONTROL_RPTR_BLOCK_SIZE), 9);
    assert_eq!(m[CP_HQD_PQ_CONTROL] >> 28, 0b1100); // KMD_QUEUE, PRIV_STATE; no ROQ flip, ordered dispatch
    assert_eq!(f(m[CP_HQD_EOP_CONTROL], regs::field::CP_HQD_EOP_CONTROL_EOP_SIZE), 9); // 2^10 dwords = 4 KiB
    assert_eq!(m[CP_HQD_PQ_DOORBELL_CONTROL] & (1 << 30), 0);
    assert_eq!(f(m[CP_HQD_PERSISTENT_STATE], regs::field::CP_HQD_PERSISTENT_STATE_PRELOAD_SIZE), 0x53);
    assert_eq!(m[CP_HQD_PERSISTENT_STATE] & !0x3FF00, 0x0BE0_5301 & !0x3FF00); // the rest as read
    assert_eq!(f(m[CP_HQD_IB_CONTROL], regs::field::CP_HQD_IB_CONTROL_MIN_IB_AVAIL_SIZE), 3);
    assert_eq!(m[CP_MQD_CONTROL], 0x100); // VMID 0, PRIV_STATE as read
    assert_eq!((m[DYNAMIC_CU_MASK_ADDR_LO], m[DYNAMIC_CU_MASK_ADDR_HI]), (0x0380_0800, 0xF4));
    assert_eq!((m[CP_HQD_PQ_WPTR_LO], m[CP_HQD_PQ_WPTR_HI]), (0x40, 0));
    assert_eq!((m[CP_HQD_PQ_RPTR_REPORT_ADDR_LO], m[CP_HQD_PQ_RPTR_REPORT_ADDR_HI]), (0x0380_2000, 0xF4));
    assert_eq!(m[CP_HQD_ACTIVE], 1);
    for i in [COMPUTE_STATIC_THREAD_MGMT_SE0, COMPUTE_STATIC_THREAD_MGMT_SE3, COMPUTE_STATIC_THREAD_MGMT_SE7] { assert_eq!(m[i], u32::MAX); }
    let d = queue::build_mqd(&queue::QueueSetup { doorbell: Some(6), wptr: 0, ..setup() }, &queue::HqdReads::RESET).unwrap();
    assert_eq!(d[CP_HQD_PQ_DOORBELL_CONTROL], (6 << 2) | (1 << 30));
}

#[test]
fn the_mqds_image_is_the_queues_registers_in_order() {
    let s = setup();
    let m = queue::build_mqd(&s, &queue::HqdReads::RESET).unwrap();
    let base = regs::CP_MQD_BASE_ADDR.dword();
    let mut n = 0;
    for step in queue::load(&s, &m).unwrap() {
        let queue::Step::Write(reg, value) = step else { continue };
        if reg == regs::GRBM_GFX_CNTL || reg == regs::CP_PQ_WPTR_POLL_CNTL { continue; }
        assert!(reg.dword() >= base && reg.dword() <= regs::CP_HQD_PQ_WPTR_HI.dword(), "{:?}", reg);
        assert_eq!(value, m[queue::MQD_HQD_START + (reg.dword() - base) as usize], "{:?}", reg);
        n += 1;
    }
    assert_eq!(n, 19);
    assert_eq!(regs::CP_HQD_PQ_WPTR_HI.dword() - base, (queue::mqd::CP_HQD_PQ_WPTR_HI - queue::MQD_HQD_START) as u32);
}

// The HQDs as the GRBM selects them: each queue's registers apart, the selection a register of its own.
#[derive(Default)]
struct Hqds { selected: u32, files: HashMap<u32, HashMap<regs::Reg, u32>>, order: Vec<(u32, regs::Reg)> }
impl Hqds {
    fn run(&mut self, steps: &[queue::Step]) -> Result<(), regs::Reg> {
        for s in steps {
            match *s {
                queue::Step::Write(r, v) if r == regs::GRBM_GFX_CNTL => self.selected = v,
                queue::Step::Write(r, v) => { self.files.entry(self.selected).or_default().insert(r, v); self.order.push((self.selected, r)); }
                queue::Step::Expect(r, mask, want) => {
                    let v = self.files.get(&self.selected).and_then(|f| f.get(&r)).copied().unwrap_or(0);
                    if v & mask != want { return Err(r); }
                }
            }
        }
        Ok(())
    }
}

#[test]
fn a_queue_is_loaded_on_its_selection_and_activated_last() {
    let s = queue::QueueSetup { pipe: 2, queue: 5, ..setup() };
    let m = queue::build_mqd(&s, &queue::HqdReads::RESET).unwrap();
    let steps = queue::load(&s, &m).unwrap();
    let mut h = Hqds::default();
    h.run(&steps).unwrap();
    assert_eq!(h.selected, 0, "the selection set back");
    let sel = queue::select(1, 2, 5, 0);
    assert_eq!(sel, (5 << 8) | (1 << 2) | 2);
    let file = &h.files[&sel];
    assert_eq!(file[&regs::CP_HQD_PQ_BASE], m[queue::mqd::CP_HQD_PQ_BASE_LO]);
    assert_eq!(file[&regs::CP_HQD_ACTIVE], 1);
    assert_eq!(h.order.last(), Some(&(sel, regs::CP_HQD_ACTIVE)));
    assert_eq!(h.order[0], (sel, regs::CP_PQ_WPTR_POLL_CNTL));
    assert_eq!(file[&regs::CP_PQ_WPTR_POLL_CNTL] >> 31, 0, "polling off");
    assert!(h.files.keys().all(|&k| k == sel), "no other queue touched");
    // A queue found active is not loaded over: the expectation fails before any of its registers is written.
    let mut busy = Hqds::default();
    busy.files.entry(sel).or_default().insert(regs::CP_HQD_ACTIVE, 1);
    assert_eq!(busy.run(&steps), Err(regs::CP_HQD_ACTIVE));
    assert_eq!(busy.order, [(sel, regs::CP_PQ_WPTR_POLL_CNTL)]);
}

#[test]
fn a_queue_that_cannot_be_is_refused() {
    let r = queue::HqdReads::RESET;
    let bad = |s: queue::QueueSetup| queue::build_mqd(&s, &r).err();
    assert_eq!(bad(queue::QueueSetup { me: 3, ..setup() }), Some(queue::QueueError::Selection));
    assert_eq!(bad(queue::QueueSetup { me: 2, pipe: 2, ..setup() }), Some(queue::QueueError::Selection));
    assert_eq!(bad(queue::QueueSetup { queue: 8, ..setup() }), Some(queue::QueueError::Selection));
    assert_eq!(bad(queue::QueueSetup { ring_bytes: 3 * 4096, ..setup() }), Some(queue::QueueError::RingSize));
    assert_eq!(bad(queue::QueueSetup { ring_bytes: 128, ..setup() }), Some(queue::QueueError::RingSize));
    assert_eq!(bad(queue::QueueSetup { ring: 0xF4_0381_0080, ..setup() }), Some(queue::QueueError::Alignment));
    assert_eq!(bad(queue::QueueSetup { mqd: 0xF4_0380_0100, ..setup() }), Some(queue::QueueError::Alignment));
    assert_eq!(bad(queue::QueueSetup { eop: 1 << 48, ..setup() }), Some(queue::QueueError::Alignment));
    assert_eq!(bad(queue::QueueSetup { wptr: 16384, ..setup() }), Some(queue::QueueError::WritePointer));
    assert_eq!(bad(queue::QueueSetup { doorbell: Some(1 << 26), ..setup() }), Some(queue::QueueError::Doorbell));
    assert_eq!(queue::mec_halt(), queue::Step::Write(regs::CP_MEC_CNTL, 0x5000_0000)); // gc_9_0_default.h's reset value
}

// --- vm ---

const CARVE_OUT: u64 = 0x8_1000_0000; // MC_VM_FB_OFFSET << 24 on the Ryzen (hwdocs/cezanne-display.md)

#[test]
fn four_levels_walk_to_the_pages_mapped() {
    let tables = CARVE_OUT + 0x0400_0000;
    let mut pt = vm::PageTables::new(tables, 16, false).unwrap();
    // Across a PTB's 2 MiB and a PDB0's 1 GiB edge, and far up the space.
    pt.map(0x3FFF_E000, CARVE_OUT + 0x0500_0000, 0x4000, vm::pte::CARVE_OUT_RW).unwrap();
    pt.map(0x7F00_0000_0000, 0x1_2345_6000, 0x1000, vm::pte::SYSTEM_RW).unwrap();
    assert_eq!(pt.walk(0x3FFF_E123), Some((CARVE_OUT + 0x0500_0123, vm::pte::CARVE_OUT_RW)));
    assert_eq!(pt.walk(0x4000_1FFC), Some((CARVE_OUT + 0x0500_3FFC, vm::pte::CARVE_OUT_RW)));
    assert_eq!(pt.walk(0x7F00_0000_0010), Some((0x1_2345_6010, vm::pte::SYSTEM_RW)));
    assert_eq!(pt.walk(0x4000_2000), None);
    assert_eq!(pt.walk(0x3FFF_D000), None);
    assert_eq!(pt.walk(1 << 48), None);
    // root; one PDB1 for both low pages (1 GiB edge inside one 512 GiB), two PDB0 and two PTBs; three for the high page
    assert_eq!(pt.tables().len(), 1 + 1 + 2 + 2 + 3);
    // Entries as the hub reads them: a PDE is the child's address and VALID (carve-out tables: no SYSTEM).
    let root = &pt.tables()[0];
    assert_eq!(root[vm::index(0x3FFF_E000, 0)], (tables + 0x1000) | vm::pte::VALID);
    assert_eq!(pt.base_register(), tables | 1);
    assert_eq!((vm::index(0x7F00_0000_0000, 0), vm::index(0x3FFF_E000, 1), vm::index(0x4000_0000, 1)), (254, 0, 1));
    let sys = vm::PageTables::new(tables, 4, true).unwrap();
    assert_eq!(sys.base_register(), tables | vm::pte::VALID | vm::pte::SYSTEM | vm::pte::SNOOPED);
}

#[test]
fn a_map_that_cannot_be_leaves_the_tables_as_they_were() {
    let mut pt = vm::PageTables::new(0x1000_0000, 5, false).unwrap();
    pt.map(0x10_0000, 0x2000_0000, 0x3000, vm::pte::CARVE_OUT_RW).unwrap();
    let before = pt.tables().to_vec();
    assert_eq!(pt.map(0x10_2000, 0x3000_0000, 0x2000, vm::pte::CARVE_OUT_RW), Err(vm::VmError::Overlap));
    assert_eq!(pt.map(1 << 40, 0x3000_0000, 0x1000, vm::pte::CARVE_OUT_RW), Err(vm::VmError::NoTables));
    assert_eq!(pt.map(0x40_0000, 0x3000_0800, 0x1000, vm::pte::CARVE_OUT_RW), Err(vm::VmError::Unaligned));
    assert_eq!(pt.map(0xFFFF_FFFF_F000, 0x3000_0000, 0x2000, vm::pte::CARVE_OUT_RW), Err(vm::VmError::Range));
    assert_eq!(pt.map(0x40_0000, 0x3000_0000, 0x1000, vm::pte::READABLE), Err(vm::VmError::Flags));
    assert_eq!(pt.map(0x40_0000, 0x3000_0000, 0x1000, vm::pte::CARVE_OUT_RW | 0x1000), Err(vm::VmError::Flags));
    assert_eq!(pt.tables(), &before[..]);
    // The one table left serves a page in the same PDB0 range.
    pt.map(0x40_0000, 0x3000_0000, 0x1000, vm::pte::CARVE_OUT_RW).unwrap();
    assert_eq!(pt.tables().len(), 5);
}

#[test]
fn context_and_gart_registers_are_gfxhubs() {
    // VM_CONTEXT1_CNTL from its reset value 0x007FFE80: on, depth 3, block 0, the fault defaults on, no retry.
    assert_eq!(vm::PageTables::context_cntl(0x007F_FE80), 0x007F_FE07);
    let mut g = vm::Gart::new(0, 256, CARVE_OUT + 0x0300_0000).unwrap();
    g.map(0x5000, 0x9_0000_0000, 0x2000, vm::pte::SYSTEM_RW | vm::pte::EXECUTABLE).unwrap();
    assert_eq!(g.walk(0x6004), Some((0x9_0000_1004, vm::pte::SYSTEM_RW | vm::pte::EXECUTABLE)));
    assert_eq!(g.walk(0x7000), None);
    assert_eq!(g.map(0x6000, 0x9_0000_0000, 0x1000, vm::pte::SYSTEM_RW), Err(vm::VmError::Overlap));
    assert_eq!(g.map(0x100000, 0x9_0000_0000, 0x1000, vm::pte::SYSTEM_RW), Err(vm::VmError::Range));
    let r = g.registers(0x007F_FE80);
    let get = |reg| r.iter().find(|(x, _)| *x == reg).unwrap().1;
    assert_eq!(get(regs::VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_LO32), 0x1300_0001);
    assert_eq!(get(regs::VM_CONTEXT0_PAGE_TABLE_BASE_ADDR_HI32), 0x8);
    assert_eq!((get(regs::VM_CONTEXT0_PAGE_TABLE_START_ADDR_LO32), get(regs::VM_CONTEXT0_PAGE_TABLE_END_ADDR_LO32)), (0, 255));
    assert_eq!(get(regs::VM_CONTEXT0_CNTL), 0x007F_FE01);
    // VMID n's registers, against gc_9_0_offset.h's VM_CONTEXT1_* (CNTL 0x881, base 0x8ED) and the last VMID's.
    let c1 = vm::context_regs(1).unwrap();
    assert_eq!((c1.cntl, c1.base_lo.offset()), (regs::VM_CONTEXT1_CNTL, (0x2000 + 0x8ED) * 4));
    let c15 = vm::context_regs(15).unwrap();
    assert_eq!((c15.cntl.offset(), c15.end_hi.offset()), ((0x2000 + 0x88F) * 4, (0x2000 + 0x92C + 30) * 4));
    assert!(vm::context_regs(16).is_none());
    assert_eq!(vm::invalidate_request(3, 0), Some(0x007C_0008));
}

// --- msgpack ---

// A small MessagePack writer for the cases (the spec's encodings).
#[derive(Default)]
struct Mp(Vec<u8>);
impl Mp {
    fn map(&mut self, n: usize) -> &mut Self { assert!(n < 16); self.0.push(0x80 | n as u8); self }
    fn arr(&mut self, n: usize) -> &mut Self { assert!(n < 16); self.0.push(0x90 | n as u8); self }
    fn s(&mut self, t: &str) -> &mut Self {
        if t.len() < 32 { self.0.push(0xA0 | t.len() as u8) } else { self.0.extend([0xD9, t.len() as u8]) }
        self.0.extend(t.as_bytes()); self
    }
    fn u(&mut self, v: u64) -> &mut Self {
        match v { 0..=0x7F => self.0.push(v as u8), 0x80..=0xFFFF => { self.0.push(0xCD); self.0.extend((v as u16).to_be_bytes()) } _ => { self.0.push(0xCE); self.0.extend((v as u32).to_be_bytes()) } }
        self
    }
}

#[test]
fn messagepack_items_read_as_the_spec_encodes_them() {
    let d = [0x82, 0xA1, b'a', 0xCD, 0x12, 0x34, 0xD9, 3, b'x', b'y', b'z', 0x93, 0xFF, 0xD1, 0xFF, 0x00, 0xC3, 0xC4, 2, 1, 2, 0xC0];
    let mut r = msgpack::Reader::new(&d);
    use msgpack::Item::*;
    assert_eq!(r.next(), Ok(Map(2)));
    assert_eq!(r.next(), Ok(Str("a")));
    assert_eq!(r.next(), Ok(Uint(0x1234)));
    assert_eq!(r.next(), Ok(Str("xyz")));
    assert_eq!(r.next(), Ok(Array(3)));
    assert_eq!(r.next(), Ok(Int(-1)));
    assert_eq!(r.next(), Ok(Int(-256)));
    assert_eq!(r.next(), Ok(Bool(true)));
    assert_eq!(r.next(), Ok(Bin(&[1, 2])));
    assert_eq!(r.next(), Ok(Nil));
    let mut r = msgpack::Reader::new(&d);
    r.skip().unwrap();
    assert_eq!(r.position(), 17, "the map and its two values");
    assert_eq!(r.next(), Ok(Bin(&[1, 2])));
    assert_eq!(msgpack::Reader::new(&[0xCD, 0x12]).next(), Err(msgpack::MsgError::Truncated));
    assert_eq!(msgpack::Reader::new(&[0xA2, 0xFF, 0xFE]).next(), Err(msgpack::MsgError::NotUtf8));
    assert_eq!(msgpack::Reader::new(&[0xC1]).next(), Err(msgpack::MsgError::Reserved));
    assert_eq!(msgpack::Reader::new(&[0x91; 40]).skip(), Err(msgpack::MsgError::TooDeep));
}

// --- code objects ---

struct Co { machine: u16, osabi: u8, abi: u8, processor: u8, kd_at: u64, entry: u64, dynamic: Vec<(u64, u64)>, args: Vec<(u32, u32, &'static str)>, props: u16, rsrc2: u32 }
impl Default for Co {
    fn default() -> Self {
        Co { machine: 224, osabi: 64, abi: 3, processor: 0x32, kd_at: 0x380, entry: 0x1000, dynamic: vec![], props: 0x9, rsrc2: 0x8C,
             args: vec![(0, 8, "global_buffer"), (8, 8, "global_buffer"), (16, 8, "global_buffer"), (24, 4, "by_value")] }
    }
}

// A code object laid out by hand: R segment [0, 0x400) with the program headers, the note at 0x140 and the descriptor; RX segment at 0x1000
// (file 0x400); the dynamic section at 0x2000 (file 0x500); .dynstr, .dynsym and three section headers after them.
fn code_object(c: &Co) -> Vec<u8> {
    let mut d = vec![0u8; 0x700];
    let p16 = |d: &mut Vec<u8>, at: usize, v: u16| d[at..at + 2].copy_from_slice(&v.to_le_bytes());
    let p32 = |d: &mut Vec<u8>, at: usize, v: u32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
    let p64 = |d: &mut Vec<u8>, at: usize, v: u64| d[at..at + 8].copy_from_slice(&v.to_le_bytes());
    d[..8].copy_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, c.osabi]);
    d[8] = c.abi;
    p16(&mut d, 16, 3); p16(&mut d, 18, c.machine); p32(&mut d, 20, 1);
    p64(&mut d, 32, 0x40); p64(&mut d, 40, 0x600); p32(&mut d, 48, c.processor as u32 | 0x100);
    p16(&mut d, 52, 64); p16(&mut d, 54, 56); p16(&mut d, 56, 4); p16(&mut d, 58, 64); p16(&mut d, 60, 3);
    // the metadata
    let mut m = Mp::default();
    m.map(2).s("amdhsa.kernels").arr(1).map(7)
        .s(".name").s("k").s(".symbol").s("k.kd").s(".kernarg_segment_size").u(28).s(".kernarg_segment_align").u(8)
        .s(".max_flat_workgroup_size").u(256).s(".wavefront_size").u(64).s(".args").arr(c.args.len());
    for (o, s, k) in &c.args { m.map(3).s(".offset").u(*o as u64).s(".size").u(*s as u64).s(".value_kind").s(k); }
    m.s("amdhsa.version").arr(2).u(1).u(2);
    let note = m.0;
    // program headers: type, flags, offset, vaddr, paddr, filesz, memsz, align
    let ph = [(1u32, 4u32, 0u64, 0u64, 0x400u64, 0x400u64), (1, 5, 0x400, 0x1000, 0x100, 0x100), (4, 4, 0x140, 0x140, 12 + 8 + note.len() as u64, 0),
              (2, 6, 0x500, 0x2000, 16 * (c.dynamic.len() as u64 + 1), 0)];
    for (i, (t, f, off, va, filesz, memsz)) in ph.iter().enumerate() {
        let at = 0x40 + i * 56;
        p32(&mut d, at, *t); p32(&mut d, at + 4, *f); p64(&mut d, at + 8, *off); p64(&mut d, at + 16, *va); p64(&mut d, at + 24, *va);
        p64(&mut d, at + 32, *filesz); p64(&mut d, at + 40, if *memsz == 0 { *filesz } else { *memsz }); p64(&mut d, at + 48, 0x1000);
    }
    p32(&mut d, 0x140, 7); p32(&mut d, 0x144, note.len() as u32); p32(&mut d, 0x148, 32);
    d[0x14C..0x153].copy_from_slice(b"AMDGPU\0");
    assert!(0x154 + note.len() <= c.kd_at as usize);
    d[0x154..0x154 + note.len()].copy_from_slice(&note);
    // the kernel descriptor
    let kd = c.kd_at as usize;
    p32(&mut d, kd + 8, 28); p64(&mut d, kd + 16, (c.entry as i64 - c.kd_at as i64) as u64);
    p32(&mut d, kd + 48, 0x00AF_0041); p32(&mut d, kd + 52, c.rsrc2); p16(&mut d, kd + 56, c.props);
    // code: s_endpgm
    p32(&mut d, 0x400, 0xBF81_0000);
    for (i, (tag, val)) in c.dynamic.iter().enumerate() { p64(&mut d, 0x500 + 16 * i, *tag); p64(&mut d, 0x508 + 16 * i, *val); }
    // .dynstr at 0x580, .dynsym at 0x5A0
    d[0x580..0x588].copy_from_slice(b"\0k.kd\0k\0");
    let sym = |d: &mut Vec<u8>, i: usize, name: u32, info: u8, value: u64, size: u64| {
        let at = 0x5A0 + 24 * i; d[at..at + 4].copy_from_slice(&name.to_le_bytes()); d[at + 4] = info;
        d[at + 8..at + 16].copy_from_slice(&value.to_le_bytes()); d[at + 16..at + 24].copy_from_slice(&size.to_le_bytes());
    };
    sym(&mut d, 1, 1, 0x11, c.kd_at, 64); sym(&mut d, 2, 6, 0x12, c.entry, 4);
    // section headers: null, .dynsym (link 2), .dynstr
    let sh = |d: &mut Vec<u8>, i: usize, ty: u32, off: u64, size: u64, link: u32, ent: u64| {
        let at = 0x600 + 64 * i; d[at + 4..at + 8].copy_from_slice(&ty.to_le_bytes()); d[at + 24..at + 32].copy_from_slice(&off.to_le_bytes());
        d[at + 32..at + 40].copy_from_slice(&size.to_le_bytes()); d[at + 40..at + 44].copy_from_slice(&link.to_le_bytes()); d[at + 56..at + 64].copy_from_slice(&ent.to_le_bytes());
    };
    d.resize(0x600 + 3 * 64, 0);
    sh(&mut d, 1, 11, 0x5A0, 72, 2, 24); sh(&mut d, 2, 3, 0x580, 8, 0, 0);
    d
}

#[test]
fn a_code_object_reads_with_its_descriptor_and_metadata() {
    let bytes = code_object(&Co::default());
    let co = code_object::parse(&bytes).unwrap();
    assert_eq!((co.abi_version, co.processor, co.xnack, co.sramecc), (3, 0x32, code_object::Feature::Any, code_object::Feature::Unsupported));
    assert_eq!(co.image_bytes, 0x2000); // to the RX segment's end, rounded up
    assert_eq!(co.metadata_version, Some((1, 2)));
    let k = co.kernel("k").unwrap();
    assert_eq!((k.kd_vaddr, k.entry_vaddr), (0x380, 0x1000));
    assert_eq!(k.descriptor.kernarg_size, 28);
    assert_eq!((k.descriptor.rsrc1, k.descriptor.rsrc2, k.descriptor.properties), (0x00AF_0041, 0x8C, 0x9));
    let m = k.meta.as_ref().unwrap();
    assert_eq!((m.name, m.symbol, m.kernarg_segment_size, m.kernarg_segment_align, m.max_flat_workgroup_size), ("k", "k.kd", 28, 8, 256));
    assert_eq!(m.args[3], code_object::Arg { offset: 24, size: 4, value_kind: "by_value" });
    let mut image = vec![0xEEu8; 0x3000];
    co.load_into(&mut image).unwrap();
    assert_eq!(&image[0x380 + 48..0x380 + 52], &0x00AF_0041u32.to_le_bytes());
    assert_eq!(&image[0x1000..0x1004], &0xBF81_0000u32.to_le_bytes());
    assert!(image[0x1100..0x2000].iter().all(|&b| b == 0), "past a segment's file bytes: zeros");
    assert_eq!(co.load_into(&mut vec![0; 0x1000]), Err(code_object::CoError::TooLarge));
}

#[test]
fn a_code_object_this_loader_cannot_run_is_refused() {
    use code_object::CoError::*;
    let bad = |c: Co| code_object::parse(&code_object(&c)).err();
    assert_eq!(bad(Co { machine: 62, ..Co::default() }), Some(NotAmdgpu));
    assert_eq!(bad(Co { osabi: 0, ..Co::default() }), Some(NotHsa));
    assert_eq!(bad(Co { abi: 1, ..Co::default() }), Some(Version(1))); // code object V3
    assert_eq!(bad(Co { processor: 0x3F, ..Co::default() }), Some(Processor(0x3F))); // gfx90a
    assert_eq!(bad(Co { dynamic: vec![(7, 0x600)], ..Co::default() }), Some(Relocations)); // DT_RELA
    assert_eq!(bad(Co { kd_at: 0x3A0, ..Co::default() }), Some(Descriptor)); // not 64-byte aligned
    assert_eq!(bad(Co { entry: 0x1080, ..Co::default() }), Some(Descriptor)); // entry not 256-byte aligned
    let mut short = code_object(&Co::default());
    short.truncate(0x500);
    assert_eq!(code_object::parse(&short).err(), Some(Malformed));
    assert_eq!(code_object::parse(b"\x7FELF").err(), Some(NotElf));
}

// --- dispatch ---

// The CP as far as a dispatch goes: SH registers set by SET_SH_REG, what each DISPATCH_DIRECT starts with, fences.
#[derive(Default)]
struct Cp { sh: HashMap<u32, u32>, dispatches: Vec<(HashMap<u32, u32>, [u32; 3], u32)>, fences: Vec<(u64, u32)>, flushed_hdp: bool, synced: bool }
impl Cp {
    fn run(&mut self, dw: &[u32]) {
        for p in pm4::read(dw).unwrap() {
            let b = p.body;
            match p.opcode {
                pm4::op::SET_SH_REG => for (i, v) in b[1..].iter().enumerate() { self.sh.insert(0x2C00 + b[0] + i as u32, *v); },
                pm4::op::WAIT_REG_MEM => self.flushed_hdp = true,
                pm4::op::ACQUIRE_MEM => self.synced = true,
                pm4::op::DISPATCH_DIRECT => { assert!(self.synced); self.dispatches.push((self.sh.clone(), [b[0], b[1], b[2]], b[3])) }
                pm4::op::RELEASE_MEM => { assert_eq!(b[1] >> 29, 1); self.fences.push((b[2] as u64 | (b[3] as u64) << 32, b[4])) }
                _ => {}
            }
        }
    }
}

fn kernel(props: u16, rsrc2: u32, group: u32) -> code_object::Kernel<'static> {
    let mut meta = code_object::KernelMeta::default();
    meta.kernarg_segment_size = 28; meta.kernarg_segment_align = 8; meta.max_flat_workgroup_size = 256;
    meta.args = vec![code_object::Arg { offset: 0, size: 8, value_kind: "global_buffer" }, code_object::Arg { offset: 8, size: 8, value_kind: "global_buffer" },
                     code_object::Arg { offset: 16, size: 8, value_kind: "global_buffer" }, code_object::Arg { offset: 24, size: 4, value_kind: "by_value" }];
    code_object::Kernel { name: "vadd", kd_vaddr: 0x800, entry_vaddr: 0x1D00, meta: Some(meta), descriptor: code_object::Descriptor {
        group_segment_fixed_size: group, private_segment_fixed_size: 0, kernarg_size: 28, entry_offset: 0x1500, rsrc3: 0, rsrc1: 0x00AF_0041, rsrc2, properties: props, kernarg_preload: 0 } }
}

fn launch() -> dispatch::Launch {
    dispatch::Launch { image: 0xF4_0390_0000, kernargs: 0xF4_0391_0000, groups: [16, 1, 1], threads: [64, 1, 1], dynamic_lds: 0,
                       fence: 0xF4_0380_2010, fence_value: 7, hdp_flush: Some((regs::GPU_HDP_FLUSH_REQ.dword(), regs::GPU_HDP_FLUSH_DONE.dword(), 4)) }
}

#[test]
fn a_dispatch_sets_what_the_descriptor_asks_and_writes_its_fence() {
    let k = kernel(0x9, 0x8C, 0);
    let s = dispatch::program(&k, &launch()).unwrap();
    let mut cp = Cp::default();
    cp.run(&s.dw);
    assert!(cp.flushed_hdp);
    assert_eq!(cp.dispatches.len(), 1);
    let (sh, groups, initiator) = &cp.dispatches[0];
    let code = 0xF4_0390_0000u64 + 0x1D00;
    assert_eq!((sh[&0x2E0C], sh[&0x2E0D]), ((code >> 8) as u32, (code >> 40) as u32));
    assert_eq!((sh[&0x2E12], sh[&0x2E13]), (0x00AF_0041, 0x8C));
    assert_eq!((sh[&0x2E07], sh[&0x2E08], sh[&0x2E09]), (64, 1, 1));
    // private segment buffer (4, no scratch), then the kernel arguments' address
    let user: Vec<u32> = (0..6).map(|i| sh[&(0x2E40 + i)]).collect();
    assert_eq!(user, [0, 0, 0, 0, 0x0391_0000, 0xF4]);
    assert!(!sh.contains_key(&0x2E46));
    assert_eq!((sh[&0x2E16], sh[&0x2E17], sh[&0x2E19], sh[&0x2E1A]), (u32::MAX, u32::MAX, u32::MAX, u32::MAX));
    assert_eq!((sh[&0x2E15], sh[&0x2E18]), (0, 0));
    assert_eq!(*groups, [16, 1, 1]);
    assert_eq!(*initiator, 0b101); // COMPUTE_SHADER_EN, FORCE_START_AT_000
    assert_eq!(cp.fences, [(0xF4_0380_2010, 7)]);
    // LDS: the kernel's and the caller's, in 512-byte blocks.
    let lds = dispatch::program(&kernel(0x9, 0x8C, 1000), &dispatch::Launch { dynamic_lds: 100, ..launch() }).unwrap();
    let mut cp = Cp::default();
    cp.run(&lds.dw);
    assert_eq!(regs::field::COMPUTE_PGM_RSRC2_LDS_SIZE.get(cp.dispatches[0].0[&0x2E13]), 3);
}

#[test]
fn a_dispatch_this_driver_cannot_give_is_refused() {
    use dispatch::DispatchError::*;
    let run = |k: code_object::Kernel, l: dispatch::Launch| dispatch::program(&k, &l).err();
    assert_eq!(run(kernel(0x9 | 0x2, 0x8C | (2 << 1), 0), launch()), Some(Unsupported("the dispatch packet's pointer")));
    assert_eq!(run(kernel(0x9 | 0x4, 0x8C, 0), launch()), Some(Unsupported("the queue's pointer")));
    assert_eq!(run(kernel(0x9 | 0x20, 0x8C, 0), launch()), Some(Unsupported("flat scratch")));
    assert_eq!(run(kernel(0x9, 0x8C | 1, 0), launch()), Some(Unsupported("scratch memory")));
    assert_eq!(run(kernel(0x9, 0x8A, 0), launch()), Some(UserSgprs { enabled: 6, rsrc2: 5 }));
    assert_eq!(run(kernel(0x9, 0x8C, 0), dispatch::Launch { threads: [512, 1, 1], ..launch() }), Some(Workgroup)); // over its 256
    assert_eq!(run(kernel(0x9, 0x8C, 0), dispatch::Launch { threads: [8, 8, 1], ..launch() }), Some(Workgroup)); // reads only x
    assert_eq!(run(kernel(0x9, 0x8C, 0), dispatch::Launch { groups: [0, 1, 1], ..launch() }), Some(Workgroup));
    assert_eq!(run(kernel(0x9, 0x8C, 60_000), dispatch::Launch { dynamic_lds: 8000, ..launch() }), Some(Lds));
    assert_eq!(run(kernel(0x9, 0x8C, 0), dispatch::Launch { kernargs: 0xF4_0391_0004, ..launch() }), Some(Alignment));
    assert_eq!(run(kernel(0x9, 0x8C, 0), dispatch::Launch { image: 0xF4_0390_0080, ..launch() }), Some(Alignment));
}

#[test]
fn kernel_arguments_go_where_the_metadata_says() {
    let k = kernel(0x9, 0x8C, 0);
    let m = k.meta.as_ref().unwrap();
    use dispatch::Value::*;
    let b = dispatch::kernargs(m, &[Pointer(0xF4_0000_1000), Pointer(0xF4_0000_2000), Pointer(0xF4_0000_3000), U32(1000)]).unwrap();
    assert_eq!(b.len(), 28);
    assert_eq!(u64::from_le_bytes(b[8..16].try_into().unwrap()), 0xF4_0000_2000);
    assert_eq!(u32::from_le_bytes(b[24..28].try_into().unwrap()), 1000);
    assert_eq!(dispatch::kernargs(m, &[Pointer(1), Pointer(2), Pointer(3)]), Err(dispatch::DispatchError::Arguments));
    assert_eq!(dispatch::kernargs(m, &[Pointer(1), Pointer(2), U32(3), U32(4)]), Err(dispatch::DispatchError::Arguments));
    assert_eq!(dispatch::kernargs(m, &[Pointer(1), Pointer(2), Pointer(3), U64(4)]), Err(dispatch::DispatchError::Arguments));
    let mut hidden = m.clone();
    hidden.args[3].value_kind = "hidden_block_count_x";
    assert_eq!(dispatch::kernargs(&hidden, &[Pointer(1), Pointer(2), Pointer(3), U32(4)]), Err(dispatch::DispatchError::Unsupported("hidden kernel arguments")));
}

// --- firmware ---

// A header with green_sardine's own numbers (the files of linux-firmware 599764611a8a, read by their headers only).
fn cp_file(size: u32, ucode: u32, jt_offset: u32, jt_size: u32, ip: (u16, u16)) -> Vec<u8> {
    let mut d = vec![0u8; size as usize];
    for (at, v) in [(0, size), (4, 44), (16, 0x1E1), (20, ucode), (24, 256), (32, 54), (36, jt_offset), (40, jt_size)] { d[at..at + 4].copy_from_slice(&v.to_le_bytes()); }
    for (at, v) in [(8, 1u16), (10, 0), (12, ip.0), (14, ip.1)] { d[at..at + 2].copy_from_slice(&v.to_le_bytes()); }
    for i in 0..ucode as usize { d[256 + i] = (i / 4) as u8; }
    d
}

#[test]
fn the_mec_is_split_into_its_code_and_jump_table() {
    let d = cp_file(268_224, 267_968, 66_768, 224, (9, 3));
    let mec = firmware::Cp::parse(&d).unwrap();
    assert_eq!((mec.common.ucode_version, mec.feature), (0x1E1, 54));
    let (code, jt) = mec.mec_parts().unwrap();
    assert_eq!((code.len(), jt.len()), (267_072, 896));
    assert_eq!(&jt[..4], &d[256 + 267_072..256 + 267_076]);
    assert_eq!(firmware::Cp::parse(&cp_file(268_224, 267_968, 66_768, 224, (9, 1))).err(), Some(firmware::FwError::Ip(9, 1)));
    assert_eq!(firmware::Cp::parse(&cp_file(268_224, 267_968, 66_000, 224, (9, 3))).unwrap().mec_parts().err(), Some(firmware::FwError::JumpTable));
    let mut short = cp_file(268_224, 267_968, 66_768, 224, (9, 3));
    short.truncate(200_000);
    assert_eq!(firmware::Cp::parse(&short).err(), Some(firmware::FwError::Truncated));
}

#[test]
fn the_rlcs_save_restore_lists_are_where_its_header_says() {
    // green_sardine_rlc.bin: 39928 bytes, header v2.1 of 156, 16896 bytes of code at 256, the lists 592 at 26832, 2560 at 27424, 9944 at 29984.
    let mut d = vec![0u8; 39_928];
    for (at, v) in [(0, 39_928u32), (4, 156), (20, 16_896), (24, 256), (116, 592), (120, 26_832), (132, 2_560), (136, 27_424), (148, 9_944), (152, 29_984)] {
        d[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    for (at, v) in [(8, 2u16), (10, 1), (12, 9), (14, 3)] { d[at..at + 2].copy_from_slice(&v.to_le_bytes()); }
    d[26_832] = 0xC1; d[27_424] = 0xC2; d[29_984] = 0xC3;
    let rlc = firmware::Rlc::parse(&d).unwrap();
    assert_eq!((rlc.ucode.len(), rlc.list_cntl.len(), rlc.list_gpm.len(), rlc.list_srm.len()), (16_896, 592, 2_560, 9_944));
    assert_eq!((rlc.list_cntl[0], rlc.list_gpm[0], rlc.list_srm[0]), (0xC1, 0xC2, 0xC3));
    d[10] = 0; // v2.0 has no lists
    assert_eq!(firmware::Rlc::parse(&d).err(), Some(firmware::FwError::HeaderVersion(2, 0)));
    // The order the PSP takes them in: CE, PFP, ME, MEC, its jump table, the RLC's lists, the RLC.
    d[10] = 1;
    let rlc = firmware::Rlc::parse(&d).unwrap();
    let (ce, pfp, me) = (cp_file(36_608, 36_352, 2_048, 96, (9, 3)), cp_file(85_760, 85_504, 5_120, 96, (9, 3)), cp_file(69_376, 69_120, 4_096, 96, (9, 3)));
    let mec = cp_file(268_224, 267_968, 66_768, 224, (9, 3));
    let parse = |d| firmware::Cp::parse(d).unwrap();
    let parts = firmware::load_order(&parse(&ce), &parse(&pfp), &parse(&me), &parse(&mec), &rlc).unwrap();
    let order: Vec<(u32, usize)> = parts.iter().map(|(t, b)| (*t as u32, b.len())).collect();
    assert_eq!(order, [(3, 36_352), (2, 85_504), (1, 69_120), (4, 267_072), (5, 896), (22, 592), (20, 2_560), (21, 9_944), (8, 16_896)]);
}

#[test]
fn the_psps_ring_frames_and_commands_are_laid_out_as_psp_gfx_if_says() {
    let w = firmware::ring_create(0xF4_0380_4000, firmware::RING_BYTES);
    assert_eq!(w, [(regs::MP0_C2PMSG_69, 0x0380_4000), (regs::MP0_C2PMSG_70, 0xF4), (regs::MP0_C2PMSG_71, 0x1000), (regs::MP0_C2PMSG_64, 0x0002_0000)]);
    let f = firmware::frame(0xF4_0380_5000, 0xF4_0380_6000, 3);
    let at = |b: &[u8], o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    assert_eq!((at(&f, 0), at(&f, 4), at(&f, 8), at(&f, 12), at(&f, 16), at(&f, 20)), (0x0380_5000, 0xF4, 0, 0x0380_6000, 0xF4, 3));
    assert!(f[24..].iter().all(|&b| b == 0));
    let c = firmware::load_ip_fw(0xF4_0390_0000, 267_072, firmware::FwType::CpMec);
    assert_eq!((at(&c, 0), at(&c, 4), at(&c, 8)), (1024, 1, 6));
    assert_eq!((at(&c, 28), at(&c, 32), at(&c, 36), at(&c, 40)), (0x0390_0000, 0xF4, 267_072, 4));
    let t = firmware::setup_tmr(0xF4_1000_0000, firmware::TMR_BYTES);
    assert_eq!((at(&t, 8), at(&t, 28), at(&t, 32), at(&t, 36), at(&t, 40)), (5, 0x1000_0000, 0xF4, 0x40_0000, 0));
    let mut answered = c;
    answered[864..868].copy_from_slice(&0xFFFF_000Au32.to_le_bytes());
    assert_eq!(firmware::response_status(&answered), 0xFFFF_000A);
    assert_eq!(firmware::next_wptr(0, 0x1000), 16);
    assert_eq!(firmware::next_wptr(1008, 0x1000), 0);
}
