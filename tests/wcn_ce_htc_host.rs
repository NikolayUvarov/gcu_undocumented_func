//! Host tests for wcn_wifi's WCN3990 Copy Engines (CE) and HTC layer (W7 of 100005-MOB-0045).
//! Models the WCN3990 CE register bank (`CE0_BASE = 0x240000`, stride `0x1000`) and HTC target control endpoint.
//! Host models only; nothing here has run on the phone (MC-12.1, MC-12.2).
#![allow(dead_code)]

#[path = "../qcom_ipc/src/shm.rs"]
pub mod shm;
#[path = "../qcom_ipc/src/qrtr.rs"]
pub mod qrtr;
#[path = "../qcom_ipc/src/qmi.rs"]
pub mod qmi;
mod qcom_ipc { pub use crate::{qmi, qrtr}; }
#[path = "../wcn_wifi/src/wlfw.rs"]
mod wlfw;
#[path = "../wcn_wifi/src/ce.rs"]
mod ce;
#[path = "../wcn_wifi/src/htc.rs"]
mod htc;

use ce::{
    ce_base, CeBus, CeRing, HOST_IS_COPY_COMPLETE, REG_CURRENT_DRRI, REG_CURRENT_SRRI,
    REG_DR_BA_HI, REG_DR_BA_LO, REG_DR_SIZE, REG_DR_WR_INDEX, REG_HOST_IE, REG_HOST_IS,
    REG_SR_BA_HI, REG_SR_BA_LO, REG_SR_SIZE, REG_SR_WR_INDEX,
};
use htc::{
    Event, FrameHeader, Htc, ReadyInfo, CONN_STATUS_SUCCESS, EP_CTRL, FLAG_HAS_TRAILER,
    MSG_CONNECT_SERVICE_RESP_ID, MSG_READY_ID, SVC_HTT_DATA, SVC_WMI_CONTROL,
    TRAILER_CREDIT_REPORT,
};
use std::collections::HashMap;

struct ModelCeRegs {
    regs: HashMap<usize, u32>,
}

impl ModelCeRegs {
    fn new() -> Self { Self { regs: HashMap::new() } }
    fn complete_src(&mut self, pipe: usize, new_srri: u32) {
        let base = ce_base(pipe);
        self.regs.insert(base + REG_CURRENT_SRRI, new_srri);
        self.regs.insert(base + REG_HOST_IS, HOST_IS_COPY_COMPLETE);
    }
    fn complete_dst(&mut self, pipe: usize, new_drri: u32) {
        let base = ce_base(pipe);
        self.regs.insert(base + REG_CURRENT_DRRI, new_drri);
        self.regs.insert(base + REG_HOST_IS, HOST_IS_COPY_COMPLETE);
    }
}

impl CeBus for ModelCeRegs {
    fn read32(&self, offset: usize) -> u32 { *self.regs.get(&offset).unwrap_or(&0) }
    fn write32(&mut self, offset: usize, value: u32) {
        // W1C for HOST_IS
        if (offset - ce::CE0_BASE) % ce::CE_STRIDE == REG_HOST_IS {
            let cur = self.read32(offset);
            self.regs.insert(offset, cur & !value);
            return;
        }
        self.regs.insert(offset, value);
    }
}

#[test]
fn wcn3990_target_pipes_and_service_routes() {
    let pipes = ce::WCN3990_PIPES;
    assert_eq!(pipes.len(), 12);
    for (index, p) in pipes.iter().enumerate() {
        assert_eq!(p.pipe_num as usize, index);
        let expected = match index {
            0 | 3 => (2, 32, 2048, 0),
            1 | 8..=11 => (1, 32, 2048, 0),
            2 => (1, 64, 2048, 0),
            4 => (2, 256, 256, 8),
            5 => (2, 1024, 64, 8),
            6 => (3, 32, 16384, 0),
            7 => (4, 0, 0, 8),
            _ => unreachable!(),
        };
        assert_eq!((p.pipe_dir, p.nentries, p.nbytes_max, p.flags), expected);
    }

    let routes = ce::WCN3990_SVC_MAP;
    assert_eq!(routes.len(), 21);
    let (end, services) = routes.split_last().unwrap();
    assert_eq!((end.service_id, end.pipe_dir, end.pipe_num), (0, 0, 0));
    for route in services {
        assert_eq!(route.pipe_dir, pipes[route.pipe_num as usize].pipe_dir);
    }
    let paths = |id: u32| services.iter().filter(|s| s.service_id == id)
        .map(|s| (s.pipe_dir, s.pipe_num)).collect::<Vec<_>>();
    assert_eq!(paths(htc::SVC_HTC_CTRL as u32), [(2, 0), (1, 2)]);
    for id in SVC_WMI_CONTROL..=SVC_WMI_CONTROL + 4 {
        assert_eq!(paths(id as u32), [(2, 3), (1, 2)]);
    }
    assert_eq!(paths(SVC_HTT_DATA as u32), [(2, 4), (1, 1)]);
    assert_eq!(paths(0xfe00), [(2, 0), (1, 2), (2, 5)]);
    assert_eq!(paths(0x0301), [(1, 9)]);
    assert_eq!(paths(0x0302), [(1, 10)]);
    assert_eq!(paths(0x0600), [(1, 11)]);
}

#[test]
fn ce_ring_configure_submit_wrap_reap_and_irq_ack() {
    let mut hw = ModelCeRegs::new();
    let mut tx_ce3: CeRing<4> = CeRing::new(3, false, 0x0000_0001_8871_0000).unwrap();
    tx_ce3.configure(&mut hw, true);
    let b3 = ce_base(3);
    assert_eq!(b3, 0x243000);
    assert_eq!(ce_base(11), 0x24b000);
    assert_eq!(hw.read32(b3 + REG_SR_BA_LO), 0x8871_0000);
    assert_eq!(hw.read32(b3 + REG_SR_BA_HI), 0x0000_0001);
    assert_eq!(hw.read32(b3 + REG_SR_SIZE), 4);
    assert_eq!(hw.read32(b3 + REG_HOST_IE), HOST_IS_COPY_COMPLETE);

    // 4-slot ring holds at most 3 in-flight descriptors.
    assert_eq!(tx_ce3.free_slots(), 3);
    assert_eq!(tx_ce3.submit(&mut hw, 0x8872_0000, 64, 1), Ok(0));
    assert_eq!(tx_ce3.submit(&mut hw, 0x8872_1000, 128, 2), Ok(1));
    assert_eq!(tx_ce3.submit(&mut hw, 0x8872_2000, 256, 3), Ok(2));
    assert_eq!(hw.read32(b3 + REG_SR_WR_INDEX), 3);
    assert_eq!(tx_ce3.submit(&mut hw, 0x8872_3000, 32, 4), Err(ce::Error::RingFull));

    // Hardware completes 2 descriptors and raises COPY_COMPLETE.
    hw.complete_src(3, 2);
    assert_eq!(tx_ce3.ack_irq(&mut hw), HOST_IS_COPY_COMPLETE);
    assert_eq!(hw.read32(b3 + REG_HOST_IS), 0);
    let (i0, d0) = tx_ce3.reap(&hw).unwrap();
    let (i1, d1) = tx_ce3.reap(&hw).unwrap();
    assert_eq!((i0, d0.nbytes, d0.meta_data), (0, 64, 1));
    assert_eq!((i1, d1.nbytes, d1.meta_data), (1, 128, 2));
    assert!(tx_ce3.reap(&hw).is_none());

    // Submit wraps cleanly around index 3 -> 0.
    assert_eq!(tx_ce3.submit(&mut hw, 0x8872_3000, 48, 4), Ok(3));
    assert_eq!(tx_ce3.submit(&mut hw, 0x8872_4000, 96, 5), Ok(0));
    assert_eq!(hw.read32(b3 + REG_SR_WR_INDEX), 1);

    // RX destination ring uses DR_* registers.
    let mut rx_ce2: CeRing<4> = CeRing::new(2, true, 0x8873_0000).unwrap();
    rx_ce2.configure(&mut hw, true);
    let b2 = ce_base(2);
    assert_eq!(hw.read32(b2 + REG_DR_BA_LO), 0x8873_0000);
    assert_eq!(hw.read32(b2 + REG_DR_BA_HI), 0);
    assert_eq!(hw.read32(b2 + REG_DR_SIZE), 4);
    assert_eq!(rx_ce2.submit(&mut hw, 0x8874_0000, 2048, 0), Ok(0));
    assert_eq!(hw.read32(b2 + REG_DR_WR_INDEX), 1);
    hw.complete_dst(2, 1);
    assert_eq!(rx_ce2.reap(&hw).unwrap().0, 0);
}

#[test]
fn htc_connect_services_and_credit_accounting() {
    let mut htc = Htc::new();
    let mut buf = [0u8; 128];

    // ID 6 acknowledges suspend. Extended READY also uses ID 1.
    let mut ext = [0u8; 20];
    ext[2] = 12;
    ext[8] = 6;
    assert_eq!(htc.on_rx(&ext), Ok(Event::ControlIgnored(6)));
    assert_eq!(htc.ready, None);
    assert_eq!(htc.build_connect_service(SVC_WMI_CONTROL, &mut buf), Err(htc::Error::BadControl));

    // 1. Target sends READY (2 credits, 2048 bytes, 6 endpoints).
    let mut ready_pkt = [0u8; 16];
    FrameHeader { endpoint_id: EP_CTRL, flags: 0, payload_len: 8, control: [0; 4] }.encode(&mut ready_pkt[..8]);
    ready_pkt[8..10].copy_from_slice(&MSG_READY_ID.to_le_bytes());
    ready_pkt[10..12].copy_from_slice(&2u16.to_le_bytes());
    ready_pkt[12..14].copy_from_slice(&2048u16.to_le_bytes());
    ready_pkt[14] = 6;
    assert_eq!(
        htc.on_rx(&ready_pkt).unwrap(),
        Event::Ready(ReadyInfo { credit_count: 2, credit_size: 2048, max_endpoints: 6 })
    );

    ext[8..16].copy_from_slice(&ready_pkt[8..]);
    ext[16] = 1;
    assert_eq!(Htc::new().on_rx(&ext), Ok(Event::Ready(htc.ready.unwrap())));

    // 2. Host connects WMI_CONTROL and HTT_DATA; target assigns ep 1 and ep 2.
    let n = htc.build_connect_service(SVC_WMI_CONTROL, &mut buf).unwrap();
    assert_eq!(n, 16);
    assert_eq!(&buf[8..n], &[2, 0, 0, 1, 0, 1, 0, 0]);
    let mut resp = [0u8; 16];
    FrameHeader { endpoint_id: EP_CTRL, flags: 0, payload_len: 8, control: [0; 4] }.encode(&mut resp[..8]);
    resp[8..10].copy_from_slice(&MSG_CONNECT_SERVICE_RESP_ID.to_le_bytes());
    resp[10..12].copy_from_slice(&SVC_WMI_CONTROL.to_le_bytes());
    resp[12] = CONN_STATUS_SUCCESS;
    resp[13] = 1;
    resp[14..16].copy_from_slice(&2048u16.to_le_bytes());
    assert_eq!(
        htc.on_rx(&resp).unwrap(),
        Event::ServiceConnected { service_id: SVC_WMI_CONTROL, endpoint_id: 1, max_msg_size: 2048 }
    );
    assert_eq!(htc.endpoint_for(SVC_WMI_CONTROL), Some(1));
    assert_eq!(htc.credits(1), 1);

    let n = htc.build_connect_service(SVC_HTT_DATA, &mut buf).unwrap();
    assert_eq!(&buf[8..n], &[2, 0, 0, 3, 8, 0, 0, 0]);
    assert_eq!(htc.on_rx(&resp), Err(htc::Error::BadControl));
    resp[10..12].copy_from_slice(&SVC_HTT_DATA.to_le_bytes());
    assert_eq!(htc.on_rx(&resp), Err(htc::Error::BadControl));
    resp[13] = 0xff;
    assert_eq!(htc.on_rx(&resp), Err(htc::Error::UnknownEndpoint));
    resp[13] = 2;
    assert_eq!(
        htc.on_rx(&resp).unwrap(),
        Event::ServiceConnected { service_id: SVC_HTT_DATA, endpoint_id: 2, max_msg_size: 2048 }
    );

    let sc_len = htc.build_setup_complete(&mut buf).unwrap();
    assert_eq!(sc_len, 20);
    assert!(htc.setup_complete);

    // 3. A WMI command uses a credit even if the payload itself fits exactly.
    assert_eq!(htc.credits(2), 0);
    assert_eq!(htc.wrap_tx(2, b"data", &mut buf), Ok(12));
    assert_eq!(buf[1], 0);
    let mut big = [0u8; 2060];
    assert_eq!(htc.wrap_tx(1, &[0; 2049], &mut big), Err(htc::Error::TooLarge));
    assert_eq!(htc.wrap_tx(1, &[0; 2048], &mut big), Err(htc::Error::NoCredits));
    assert_eq!(htc.wrap_tx(1, b"cmd1", &mut buf), Ok(12));
    assert_eq!(buf[1], 1);
    assert_eq!(htc.wrap_tx(1, b"cmd2", &mut buf), Err(htc::Error::NoCredits));

    // 4. A trailer record and each credit report have a four-byte stride.
    let mut rx = [0u8; 20];
    FrameHeader { endpoint_id: 1, flags: FLAG_HAS_TRAILER, payload_len: 12, control: [8, 0, 0, 0] }.encode(&mut rx[..8]);
    rx[8..12].copy_from_slice(b"ev1!");
    rx[12..20].copy_from_slice(&[TRAILER_CREDIT_REPORT, 4, 0, 0, 1, 1, 0, 0]);
    assert_eq!(htc.on_rx(&rx).unwrap(), Event::Data { endpoint_id: 1, payload: b"ev1!" });
    assert_eq!(htc.credits(1), 1);
    assert_eq!(htc.wrap_tx(1, b"cmd2", &mut buf), Ok(12));
    assert_eq!(htc.credits(1), 0);

    // A truncated second record invalidates the first credit too.
    let mut reports = [1, 2, 12, 0, 12, 0, 0, 0, 1, 4, 0, 0, 1, 1, 0, 0, 1, 4, 0, 0];
    assert_eq!(htc.on_rx(&reports), Err(htc::Error::BadTrailer));
    assert_eq!(htc.credits(1), 0);
    reports[2] = 8;
    reports[4] = 8;
    assert_eq!(htc.on_rx(&reports[..16]), Ok(Event::TrailerOnly));
    assert_eq!(htc.credits(1), 1);
    assert_eq!(htc.wrap_tx(1, b"cmd3", &mut buf), Ok(12));
}
