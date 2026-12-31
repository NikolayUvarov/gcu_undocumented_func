//! Descriptor and controller fault models for GMAC210; not native hardware evidence.
#![allow(dead_code)]
#[path = "../a733_gmac/src/rings.rs"] mod rings;
#[path = "../a733_gmac/src/controller.rs"] mod controller;
#[path = "../a733_gmac/src/line.rs"] mod line;
#[path = "../a733_gmac/src/pump.rs"] mod pump;
#[path = "../libmind/src/netring.rs"] mod netring;
#[path = "../a733_gmac/src/shared.rs"] mod shared;
use rings::*;
use controller::{Bus, Controller};
use std::collections::BTreeMap;

#[repr(C, align(64))]
struct Memory([u8; DMA_BYTES]);
fn memory() -> Box<Memory> { Box::new(Memory([0; DMA_BYTES])) }
fn write(m: &mut Memory, at: usize, word: u32) { m.0[at..at+4].copy_from_slice(&word.to_le_bytes()); }
fn read(m: &Memory, at: usize) -> u32 { u32::from_le_bytes(m.0[at..at+4].try_into().unwrap()) }

#[test]
fn dma_region_rejects_overflow_alignment_and_short_maps() {
    let mut m=memory(); let p=m.0.as_mut_ptr();
    for (base,len,phys) in [(std::ptr::null_mut(),DMA_BYTES,0x40000000),
        (unsafe {p.add(1)},DMA_BYTES,0x40000000),(p,DMA_BYTES-1,0x40000000),
        (p,DMA_BYTES,0xffff0000),(p,DMA_BYTES,u64::MAX-63),(p,DMA_BYTES,0x40000001)] {
        assert!(matches!(unsafe {Rings::new(base,len,phys)},Err(Error::Region)));
    }
}
#[test]
fn tx_is_not_reused_until_device_completes_and_wraps_many_times() {
    let mut m=memory(); let mut r=unsafe {Rings::new(m.0.as_mut_ptr(),DMA_BYTES,0x40000000)}.unwrap();
    for round in 0..4 {
        for i in 0..TX_SLOTS-1 {
            let slot=(round*(TX_SLOTS-1)+i)%TX_SLOTS;
            r.send(&[0x5a;14]).unwrap();
            assert_eq!(read(&m,slot*16),0x40000000+(TX_DATA+slot*BUFFER) as u32);
            assert_eq!(read(&m,slot*16+12),OWN|FIRST|LAST|60);
            assert_eq!(&m.0[TX_DATA+slot*BUFFER..TX_DATA+slot*BUFFER+14],&[0x5a;14]);
            assert_eq!(&m.0[TX_DATA+slot*BUFFER+14..TX_DATA+slot*BUFFER+60],&[0;46]);
        }
        assert_eq!(r.send(&[0;64]),Err(Error::Full)); assert_eq!(r.reclaim(),None);
        for i in 0..TX_SLOTS-1 {
            let slot=(round*(TX_SLOTS-1)+i)%TX_SLOTS;
            write(&mut m,slot*16+12,if i==0 {ERROR} else {0});
            assert_eq!(r.reclaim(),Some(i!=0));
        }
        assert_eq!(r.pending(),0);
    }
}
#[test]
fn rx_strips_fcs_rejects_fragments_context_errors_and_bad_lengths() {
    let mut m=memory(); let mut r=unsafe {Rings::new(m.0.as_mut_ptr(),DMA_BYTES,0x40000000)}.unwrap();
    let mut out=[0xee;MAX_FRAME]; assert_eq!(r.receive(&mut out),Receive::Empty);
    m.0[RX_DATA..RX_DATA+60].fill(0xab);m.0[RX_DATA+60..RX_DATA+64].fill(0xcc);
    write(&mut m,RX_DESC+12,FIRST|LAST|64);
    assert_eq!(r.receive(&mut out),Receive::Frame(60));assert_eq!(&out[..60],&[0xab;60]);assert_eq!(out[60],0xee);
    assert_eq!(read(&m,RX_DESC+12),OWN|TELL|(1<<24));
    for (i,status) in [FIRST|64,LAST|64,FIRST|LAST|17,FIRST|LAST|2047,FIRST|LAST|64|ERROR,FIRST|LAST|64|(1<<30)].into_iter().enumerate() {
        let at=RX_DESC+(i+1)*STRIDE;write(&mut m,at+12,status);assert_eq!(r.receive(&mut out),Receive::Dropped);
        assert_eq!(read(&m,at),0x40000000+(RX_DATA+(i+1)*BUFFER) as u32);assert_eq!(read(&m,at+12),OWN|TELL|(1<<24));
    }
}
#[test]
fn invalid_transmit_does_not_mutate_descriptors() {
    let mut m=memory();let mut r=unsafe {Rings::new(m.0.as_mut_ptr(),DMA_BYTES,0x40000000)}.unwrap();
    for n in [0,13,MAX_FRAME+1,BUFFER+1] {assert_eq!(r.send(&vec![0;n]),Err(Error::Length));}
    assert_eq!(r.pending(),0);assert_eq!(read(&m,12),0);
}

#[test]
fn unaligned_frames_preserve_every_length_padding_and_fcs_boundary() {
    let mut m = memory();
    let mut r = unsafe { Rings::new(m.0.as_mut_ptr(), DMA_BYTES, 0x40000000) }.unwrap();
    let bytes: Vec<_> = (0..MAX_FRAME+8).map(|i| (i * 53 + 7) as u8).collect();
    for n in 14..=MAX_FRAME {
        let slot = (n - 14) % TX_SLOTS;
        let src = &bytes[n % 8..][..n];
        let tx = TX_DATA + slot * BUFFER;
        m.0[tx..tx+BUFFER].fill(0xcc);
        r.send(src).unwrap();
        assert_eq!(&m.0[tx..tx+n], src);
        assert!(m.0[tx+n..tx+n.max(60)].iter().all(|&v| v == 0));
        assert_eq!(m.0[tx+n.max(60)], 0xcc);
        write(&mut m, slot * STRIDE + 12, 0);
        assert_eq!(r.reclaim(), Some(true));
        let slot = (n - 14) % RX_SLOTS;
        let rx = RX_DATA + slot * BUFFER;
        m.0[rx..rx+n].copy_from_slice(src);
        m.0[rx+n..rx+n+4].fill(0xab);
        write(&mut m, RX_DESC + slot * STRIDE + 12, FIRST | LAST | (n + 4) as u32);
        let mut out = [0xee; MAX_FRAME];
        assert_eq!(r.receive(&mut out), Receive::Frame(n));
        assert_eq!(&out[..n], src);
        assert!(out[n..].iter().all(|&v| v == 0xee));
    }
}

#[test]
fn burst_polling_expires_without_traffic() {
    assert_eq!(pump::poll_ms(0, None), 5);
    assert_eq!(pump::poll_ms(100, Some(100)), 1);
    assert_eq!(pump::poll_ms(111, Some(100)), 1);
    assert_eq!(pump::poll_ms(112, Some(100)), 5);
    assert_eq!(pump::poll_ms(u64::MAX, Some(100)), 5);
}

#[test]
fn one_full_dma_burst_survives_a_stalled_shared_ring_in_order() {
    struct Idle;
    impl pump::Card for Idle {
        fn ready(&mut self) -> bool { false }
        fn queue(&mut self, _: &[u8]) -> bool { unreachable!() }
    }
    let mut m = memory();
    let ring = unsafe { netring::Ring::new(m.0.as_mut_ptr()) };
    ring.reset();
    let mut held = pump::Held::new();
    let mut bytes = vec![0; pump::HELD * MAX_FRAME];
    for i in 0..RX_SLOTS { assert!(held.push(&mut bytes, &[i as u8; MAX_FRAME])); }
    assert!(!held.push(&mut bytes, &[0xff; MAX_FRAME]));
    let mut out = [0; MAX_FRAME];
    for start in (0..RX_SLOTS).step_by(netring::SLOTS) {
        let moved = pump::pump(&mut held, &bytes, &ring, &mut Idle);
        assert_eq!((moved.delivered, moved.dropped), (netring::SLOTS, 0));
        assert_eq!(pump::pump(&mut held, &bytes, &ring, &mut Idle).delivered, 0);
        for i in start..start+netring::SLOTS {
            assert_eq!(ring.receive(&mut out).unwrap().len, MAX_FRAME);
            assert_eq!(out, [i as u8; MAX_FRAME]);
        }
    }
    assert_eq!(held.count(), 0);
}

struct Model { words:BTreeMap<usize,u32>, writes:Vec<(usize,u32)>, time:u64, reset_stuck:bool, mdio_stuck:bool, phy:[u16;32], extended:BTreeMap<u16,u16>, clock_stuck:bool }
impl Model {
    fn new() -> Self {
        let mut phy=[0;32];phy[2]=0x4f51;phy[3]=0xe91b;phy[1]=0x796d;phy[0]=0x1140;phy[10]=0x800;
        Self {words:[(0x110,0x2053),(0x120,0x01024146),(0x304,0x04030202),(0x300,0x0605)].into(),writes:vec![],time:0,reset_stuck:false,mdio_stuck:false,phy,extended:[(0xa012,0x50),(0x27,0x8123),(0x0c,0x5202)].into(),clock_stuck:false}
    }
}
impl Bus for Model {
    fn now(&self)->u64 {self.time}
    fn sleep(&mut self) {self.time+=1;}
    fn read(&mut self,at:usize)->u32 {*self.words.get(&at).unwrap_or(&0)}
    fn write(&mut self,at:usize,value:u32) {
        self.writes.push((at,value));self.words.insert(at,value);
        if at==0x1000 && !self.reset_stuck {self.words.insert(at,0);}
        if at==0x200 && !self.mdio_stuck {
            assert_eq!((value>>21)&31,1);assert_eq!((value>>8)&15,2);assert_eq!(value&2,0);
            let reg=((value>>16)&31) as usize;
            match (value>>2)&3 {
                3=>{let v=if reg==0x1f {*self.extended.get(&self.phy[0x1e]).unwrap_or(&0)} else {self.phy[reg]};self.words.insert(0x204,v as u32);},
                1=>{let v=self.read(0x204) as u16;if reg==0x1f {if !(self.clock_stuck && self.phy[0x1e]==0xa012) {self.extended.insert(self.phy[0x1e],v);}} else {self.phy[reg]=v;}},
                _=>panic!("MDIO operation")
            }
            self.words.insert(at,value&!1);
        }
    }
}
#[test]
fn unknown_core_is_refused_before_any_write() {
    let mut m=Model::new();m.words.insert(0x110,0xffffffff);
    assert!(matches!(Controller::new(m, None),Err(controller::Error::Version(0xffffffff))));
}
#[test]
fn stuck_reset_is_bounded_and_never_starts_dma() {
    let mut m=Model::new();m.reset_stuck=true;let mut c=Controller::new(m, None).unwrap();
    assert_eq!(c.reset(),Err(controller::Error::Timeout(0x1000)));assert_eq!(c.bus.time,100);
    assert!(!c.running);assert!(!c.bus.writes.iter().any(|&(at,v)|matches!(at,0x1104|0x1108)&&v&1!=0));
}
#[test]
fn start_programs_only_our_ring_and_full_duplex_modes() {
    let mut m=memory();let r=unsafe {Rings::new(m.0.as_mut_ptr(),DMA_BYTES,0x40000000)}.unwrap();
    let mut c=Controller::new(Model::new(), None).unwrap();c.reset().unwrap();c.start(&r).unwrap();
    assert_eq!(c.bus.phy[4],0x141);assert_eq!(c.bus.read(0x1114),0x40000000);
    assert_eq!(c.bus.read(0x111c),0x40000000+RX_DESC as u32);assert_eq!(c.bus.read(0x1128),r.initial_rx_tail());
    assert_eq!(c.bus.read(0x1004), 0x0303003f);
    assert_eq!(c.bus.read(0x1100), 1 << 16);
    assert_eq!(c.bus.read(0x1104) >> 16, 8);
    assert_eq!(c.bus.read(0x1108) >> 16, 8);
    assert_eq!(c.bus.read(0x112c), (TX_SLOTS - 1) as u32);
    assert_eq!(c.bus.read(0x1130), (RX_SLOTS - 1) as u32);
    assert_eq!((c.bus.read(0x1108) >> 1) & 0x3fff, BUFFER as u32);
    assert_eq!(c.bus.read(0x1134),0);assert_eq!(c.link(),Ok(1000));assert_eq!(c.bus.read(0)&0xc000,0);
    c.bus.phy[1]&=!4;assert_eq!(c.link(),Ok(0));assert_eq!(c.bus.read(0),0);
    c.bus.phy[1]|=4;c.bus.phy[10]=0;c.bus.phy[5]=0x100;assert_eq!(c.link(),Ok(100));assert_eq!(c.bus.read(0)&0xc000,0xc000);
}
#[test]
fn the_line_tells_of_frames_and_a_bus_error_alone_and_a_reset_silences_it() {
    let mut m=memory();let r=unsafe {Rings::new(m.0.as_mut_ptr(),DMA_BYTES,0x40000000)}.unwrap();
    let mut c=Controller::new(Model::new(), None).unwrap();c.reset().unwrap();c.start(&r).unwrap();
    assert_eq!(c.bus.read(0x1134),0,"started without interrupts");
    c.listen(true);
    // The frame counters' own interrupts are masked before the channel's are let through; the MAC's stay off.
    let at=|c:&Controller<Model>,offset|c.bus.writes.iter().rposition(|&(a,v)|a==offset&&v!=0).unwrap();
    for mask in [0x70c,0x710,0x800] {assert_eq!(c.bus.read(mask),!0);assert!(at(&c,mask)<at(&c,0x1134));}
    assert_eq!(c.bus.read(0x1134),0xd040);assert_eq!(c.bus.read(0xb4),0);
    c.listen(false);assert_eq!(c.bus.read(0x1134),0);
    c.listen(true);c.reset().unwrap();assert_eq!(c.bus.read(0x1134),0);
}
#[test]
fn a_line_is_left_only_when_nothing_explains_it_many_times_in_a_row() {
    const FRAME:u32=1<<6|1<<15;
    let mut l=line::Line::new();
    for n in 1..=line::EMPTY_RUN {assert_eq!(l.rang(),n<line::EMPTY_RUN);}
    // One explained by a pass before it, which a request began and which cleared the status, starts the count anew.
    let mut l=line::Line::new();
    for _ in 0..100 {for _ in 1..line::EMPTY_RUN {assert!(l.rang());} l.pass(FRAME);l.pass(0);assert!(l.rang());}
    // What the driver does not listen to explains nothing: a sent frame, no receive buffer.
    let mut l=line::Line::new();
    for n in 1..=line::EMPTY_RUN {l.pass(1<<0|1<<2|1<<7);assert_eq!(l.rang(),n<line::EMPTY_RUN);}
}
#[test]
fn the_driver_looks_by_itself_only_at_work_no_interrupt_tells_of() {
    assert_eq!(line::wait_ms(0,0,false),line::QUIET_MS);
    assert_eq!(line::wait_ms(0,TX_SLOTS/2-1,false),line::QUIET_MS);
    assert_eq!(line::wait_ms(0,TX_SLOTS/2,false),line::WORK_MS);
    assert_eq!(line::wait_ms(1,0,false),line::WORK_MS);
    assert_eq!(line::wait_ms(0,0,true),line::WORK_MS);
}
#[test]
fn the_line_stays_quiet_for_a_stream_and_for_nothing_else() {
    // `every` us between frames, one a pass, for 100 ms: the share of the passes that found a stream.
    let runs=|every:u64| {let mut s=line::Stream::new();let (mut t,mut on,mut all)=(1_000_000u64,0u64,0u64);
        while t<1_100_000 {t+=every;all+=1;on+=s.pass(t/1000,1) as u64;} on*100/all};
    // Full frames at 100 Mbit/s come every 123 us; answers to small pings every 600; frames at 1 Gbit/s every 12.
    assert!(runs(123)>=95);assert_eq!(runs(600),0);assert!(runs(12)<=1);
    // The stream's own passes, a millisecond apart and of eight frames each, keep it.
    let mut s=line::Stream::new();
    for t in 100..104 {s.pass(t,8);}
    for t in 104..200 {assert!(s.pass(t,8));}
    // It ends in the first whole window without it, and one long wait's frames are no rate.
    s.pass(200,0);s.pass(201,0);assert!(!s.pass(202,0)||!s.pass(204,0));
    assert!(!s.pass(304,40));assert!(!s.pass(306,1));
}
#[test]
fn wrong_phy_and_mdio_timeout_never_start_dma() {
    let mut m=memory();let r=unsafe {Rings::new(m.0.as_mut_ptr(),DMA_BYTES,0x40000000)}.unwrap();
    let mut c=Controller::new(Model::new(), None).unwrap();c.bus.phy[2]=0xffff;c.bus.phy[3]=0xffff;c.reset().unwrap();
    assert_eq!(c.start(&r),Err(controller::Error::Phy(u32::MAX)));assert!(!c.running);
    let mut c=Controller::new(Model::new(), None).unwrap();c.bus.mdio_stuck=true;c.reset().unwrap();
    assert_eq!(c.start(&r),Err(controller::Error::Timeout(0x200)));assert_eq!(c.bus.time,20);assert!(!c.running);
}

#[test]
fn explicit_profile_and_board_address_do_not_use_another_boards_mac(){
    let profile="a733-gmac210 phy=1 mode=rgmii tx=12 rx=10";
    assert_eq!(controller::profile(profile),Ok(None));
    assert_eq!(controller::profile(&format!("{profile} mac=02:07:06:05:04:03")),Ok(Some(0x030405060702)));
    for args in ["a733-gmac210","a733-gmac210 phy=0 mode=rgmii tx=12 rx=10","a733-gmac210 phy=1 mode=rmii tx=12 rx=10"]{assert!(controller::profile(args).is_err());}
    for mac in ["00:00:00:00:00:00","ff:ff:ff:ff:ff:ff","01:02:03:04:05:06","02:03:04:05:06:gg","2:03:04:05:06:07","02:03:04:05:06:07 extra"]{
        assert!(controller::profile(&format!("{profile} mac={mac}")).is_err());
    }
    let mut c=Controller::new(Model::new(),Some(0x030405060702)).unwrap();assert_eq!(c.mac,0x030405060702);
    assert_eq!(&c.network_mac().to_be_bytes()[2..],&[2,7,6,5,4,3]);
    let mut m=memory();let r=unsafe{Rings::new(m.0.as_mut_ptr(),DMA_BYTES,0x40000000)}.unwrap();
    c.reset().unwrap();c.start(&r).unwrap();
    assert_eq!(c.bus.read(0x304),0x05060702);assert_eq!(c.bus.read(0x300),0x80000304);
}

#[test]
fn phy_clock_is_qualified_checked_and_selector_restored_before_dma() {
    let mut m=memory();let r=unsafe {Rings::new(m.0.as_mut_ptr(),DMA_BYTES,0x40000000)}.unwrap();
    let mut bus=Model::new();bus.phy[0x1e]=0x321;let mut c=Controller::new(bus,None).unwrap();c.reset().unwrap();c.start(&r).unwrap();
    assert_eq!(c.phy_before,[0x50,0x8123,0x5202]);assert_eq!(c.bus.extended[&0xa012],0xd0);
    assert_eq!(c.bus.extended[&0x27],0x123);assert_eq!(c.bus.extended[&0x0c],0x5206);assert_eq!(c.bus.phy[0x1e],0x321);assert_eq!(c.bus.time,100);
    let mut bus=Model::new();bus.clock_stuck=true;bus.phy[0x1e]=0x432;let mut c=Controller::new(bus,None).unwrap();c.reset().unwrap();
    assert_eq!(c.start(&r),Err(controller::Error::PhyClock(0xa012)));assert!(!c.running);assert_eq!(c.bus.phy[0x1e],0x432);
    assert!(!c.bus.writes.iter().any(|&(at,v)|matches!(at,0x1104|0x1108)&&v&1!=0));
}

fn settled_phy() -> Model {
    let mut bus = Model::new();
    bus.extended = [(0xa012, 0x00d0), (0x27, 0x6810), (0x0c, 0x8006)].into();
    bus.phy[4] = 0x0141;
    bus.phy[9] = 0x0200;
    bus
}

#[test]
fn warm_mac_reset_leaves_a_matching_live_phy_alone() {
    for (partner, fast, speed) in [(0x800, 0, 1000), (0, 0x100, 100), (0, 0x40, 10)] {
        let mut m = memory();
        let rings = unsafe { Rings::new(m.0.as_mut_ptr(), DMA_BYTES, 0x40000000) }.unwrap();
        let mut bus = settled_phy();
        bus.phy[10] = partner;
        bus.phy[5] = fast;
        let mut c = Controller::new(bus, None).unwrap();
        c.reset().unwrap();
        c.start(&rings).unwrap();
        assert_eq!((c.speed, c.bus.time), (speed, 0));
        assert_eq!(c.bus.read(0) & 3, 3);
        assert_eq!(c.bus.read(0x1104) & c.bus.read(0x1108) & 1, 1);
        for &(at, word) in &c.bus.writes {
            if at == 0x200 && word & 12 == 4 {
                assert_eq!(word >> 16 & 31, 0x1e, "only the extended address selector may change");
            }
        }
    }
}

#[test]
fn changed_profile_fault_or_missing_partner_forces_negotiation() {
    for (register, value) in [(1, 0x7969), (1, 0x794d), (1, 0x797d), (4, 0x1e1), (9, 0x300),
                              (0, 0x1540), (0, 0x1340), (0, 0x0140), (10, 0)] {
        let mut m = memory();
        let rings = unsafe { Rings::new(m.0.as_mut_ptr(), DMA_BYTES, 0x40000000) }.unwrap();
        let mut bus = settled_phy();
        bus.phy[register] = value;
        let mut c = Controller::new(bus, None).unwrap();
        c.reset().unwrap();
        c.start(&rings).unwrap();
        assert_eq!(c.speed, 0, "register {register} value {value:x}");
        assert_eq!(c.bus.phy[0] & 0x1200, 0x1200);
        assert_eq!(c.bus.read(0x1104) & 1, 0);
        assert_eq!(c.bus.read(0x1108) & 1, 0);
    }
}

#[test]
fn a_full_tcp_window_and_interleaved_echoes_fit_before_the_first_poll() {
    let mut m = memory();
    let mut r = unsafe { Rings::new(m.0.as_mut_ptr(), DMA_BYTES, 0x40000000) }.unwrap();
    assert_eq!(DMA_BYTES, 266240);
    assert!(RX_SLOTS >= (128usize * 1024).div_ceil(1448) + 4);
    let mut out = [0u8; MAX_FRAME];
    for round in 0..3 {
        for i in 0..RX_SLOTS {
            let d = RX_DESC + i * STRIDE;
            assert_eq!(read(&m, d + 12), OWN | TELL | (1 << 24));
            let start = RX_DATA + i * BUFFER;
            assert_eq!(read(&m, d), 0x40000000 + start as u32);
            m.0[start..start + MAX_FRAME].fill((round + i) as u8);
            write(&mut m, d + 12, FIRST | LAST | (MAX_FRAME + 4) as u32);
        }
        for i in 0..RX_SLOTS {
            assert_eq!(r.receive(&mut out), Receive::Frame(MAX_FRAME));
            assert_eq!(out, [(round + i) as u8; MAX_FRAME]);
        }
        assert_eq!(r.receive(&mut out), Receive::Empty);
        assert_eq!(r.rx_tail(), r.rx_base());
    }
}
