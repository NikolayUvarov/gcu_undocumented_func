//! Host tests for the QMI `rmtfs` (service 14) RAM EFS server and write-back policy (100005-MOB-0047).
//! Uses synthetic RAM partition images only; never uses real phone EFS or IMEI data.
extern crate alloc;

#[path = "../qcom_ipc/src/shm.rs"]
pub mod shm;
#[path = "../qcom_ipc/src/qmi.rs"]
pub mod qmi;
#[path = "../qcom_ipc/src/qrtr.rs"]
pub mod qrtr;

mod qcom_ipc {
    pub use crate::{qmi, qrtr};
}

#[path = "../telephony/src/rmtfs.rs"]
mod rmtfs;

use qmi::{MsgType, QmiResult, SubReader, TlvReader, TlvWriter};
use qrtr::{CtrlMsg, Router, RxEvent, LOCAL_NODE_AP};
use rmtfs::{
    sha256_hex, PartitionImage, RmtfsServer, SyncError, SyncSink, WriteBackPolicy, DEFAULT_PORT,
    INSTANCE_WORD, JR510_FSC_SECTORS, JR510_FSG_SECTORS, JR510_MODEMST_SECTORS, JR510_SHM_SIZE,
    MSG_ALLOC_BUFF, MSG_CLOSE, MSG_FORCE_SYNC_IND, MSG_GET_DEV_ERROR, MSG_OPEN, MSG_RW_IOVEC,
    SECTOR_SIZE, SERVICE_ID,
};

struct RecordingSink {
    writes: Vec<(String, usize, String)>,
}

impl SyncSink for RecordingSink {
    fn write_partition(&mut self, name: &str, data: &[u8], sha256_hex: &str) -> Result<(), &'static str> {
        self.writes.push((String::from(name), data.len(), String::from(sha256_hex)));
        Ok(())
    }
}

fn make_small_server(policy: WriteBackPolicy) -> RmtfsServer {
    let mut fs1 = vec![0x11u8; 8 * SECTOR_SIZE];
    fs1[0..4].copy_from_slice(b"EFS1");
    let mut fs2 = vec![0x22u8; 8 * SECTOR_SIZE];
    fs2[0..4].copy_from_slice(b"EFS2");
    let mut fsg = vec![0x33u8; 8 * SECTOR_SIZE];
    fsg[0..4].copy_from_slice(b"FSG0");
    let fsc = vec![0x44u8; 4 * SECTOR_SIZE];
    RmtfsServer::new(
        policy,
        0x8A00_0000,
        16 * SECTOR_SIZE,
        vec![
            PartitionImage::new("/boot/modem_fs1", "modemst1", false, fs1),
            PartitionImage::new("/boot/modem_fs2", "modemst2", false, fs2),
            PartitionImage::new("/boot/modem_fsg", "fsg", true, fsg),
            PartitionImage::new("/boot/modem_fsc", "fsc", false, fsc),
        ],
    )
}

fn call_rmtfs(srv: &mut RmtfsServer, req: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; 512];
    let n = srv.handle(0, req, &mut out).unwrap();
    out.truncate(n);
    out
}

#[test]
fn jr510_blank_matches_poco_c40_gpt_geometry() {
    let srv = RmtfsServer::jr510_blank(WriteBackPolicy::RamOnly, 0x8A00_0000);
    assert_eq!(srv.shm().len(), JR510_SHM_SIZE);
    let stats = srv.partition_stats();
    assert_eq!(stats.len(), 4);
    assert_eq!((stats[0].name, stats[0].sectors, stats[0].read_only), ("modemst1", JR510_MODEMST_SECTORS, false));
    assert_eq!((stats[1].name, stats[1].sectors, stats[1].read_only), ("modemst2", JR510_MODEMST_SECTORS, false));
    assert_eq!((stats[2].name, stats[2].sectors, stats[2].read_only), ("fsg", JR510_FSG_SECTORS, true));
    assert_eq!((stats[3].name, stats[3].sectors, stats[3].read_only), ("fsc", JR510_FSC_SECTORS, false));
}

#[test]
fn modem_lifecycle_open_alloc_read_write_close_over_qrtr() {
    let mut router = Router::new(LOCAL_NODE_AP);
    router.register_server(SERVICE_ID, INSTANCE_WORD, DEFAULT_PORT).unwrap();

    // Modem sends HELLO from node 0; router must queue HELLO + NEW_SERVER for rmtfs (service 14).
    let mut wire = [0u8; 256];
    let n = qrtr::encode_ctrl(&CtrlMsg::Hello, 0, LOCAL_NODE_AP, &mut wire).unwrap();
    assert!(matches!(router.on_rx(&wire[..n]).unwrap(), RxEvent::Control(CtrlMsg::Hello)));
    let mut announced_rmtfs = false;
    while let Some(pkt) = router.next_ctrl(&mut wire) {
        let len = pkt.unwrap();
        let (h, p) = qrtr::decode_packet(&wire[..len]).unwrap();
        if let Ok(CtrlMsg::NewServer(se)) = qrtr::decode_ctrl(h.pkt_type, p) {
            if se.service == SERVICE_ID && se.port == DEFAULT_PORT {
                announced_rmtfs = true;
            }
        }
    }
    assert!(announced_rmtfs);

    let mut srv = make_small_server(WriteBackPolicy::RamOnly);
    let mut qbuf = [0u8; 256];

    // 1. OPEN /boot/modem_fs1
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 1, MSG_OPEN).unwrap();
    w.str(0x01, "/boot/modem_fs1").unwrap();
    let req_len = w.finish().unwrap();
    let resp = call_rmtfs(&mut srv, &qbuf[..req_len]);
    let (rh, rr) = TlvReader::parse(&resp).unwrap();
    assert_eq!(rh.msg_id, MSG_OPEN);
    assert_eq!(rr.find_result(), Some(QmiResult::SUCCESS));
    let cid = rr.find_u32(0x10).unwrap();

    // 2. ALLOC_BUFF 4096 bytes -> returns shm physical base
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 2, MSG_ALLOC_BUFF).unwrap();
    w.u32(0x01, cid).unwrap();
    w.u32(0x02, 4096).unwrap();
    let req_len = w.finish().unwrap();
    let resp = call_rmtfs(&mut srv, &qbuf[..req_len]);
    let (_, rr) = TlvReader::parse(&resp).unwrap();
    assert_eq!(rr.find_result(), Some(QmiResult::SUCCESS));
    assert_eq!(rr.find_u64(0x10), Some(0x8A00_0000));

    // 3. RW_IOVEC read sector 0 (2 sectors) into shm offset 512
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 3, MSG_RW_IOVEC).unwrap();
    w.u32(0x01, cid).unwrap();
    w.u8(0x02, 0).unwrap(); // read
    w.write_tlv(0x03, |sub| {
        sub.u8(1)?;
        sub.u32(0)?; // sector_addr
        sub.u32(SECTOR_SIZE as u32)?; // phys_offset
        sub.u32(2)?; // num_sector
        Ok(())
    })
    .unwrap();
    w.u8(0x04, 0).unwrap();
    let req_len = w.finish().unwrap();
    let resp = call_rmtfs(&mut srv, &qbuf[..req_len]);
    let (_, rr) = TlvReader::parse(&resp).unwrap();
    assert_eq!(rr.find_result(), Some(QmiResult::SUCCESS));
    assert_eq!(&srv.shm()[SECTOR_SIZE..SECTOR_SIZE + 4], b"EFS1");

    // 4. RW_IOVEC write sector 1 from shm offset 0 with force_sync=1
    srv.shm_mut()[0..8].copy_from_slice(b"MODEMWR!");
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 4, MSG_RW_IOVEC).unwrap();
    w.u32(0x01, cid).unwrap();
    w.u8(0x02, 1).unwrap(); // write
    w.write_tlv(0x03, |sub| {
        sub.u8(1)?;
        sub.u32(1)?; // sector 1
        sub.u32(0)?; // shm offset 0
        sub.u32(1)?; // 1 sector
        Ok(())
    })
    .unwrap();
    w.u8(0x04, 1).unwrap(); // force_sync
    let req_len = w.finish().unwrap();
    let resp = call_rmtfs(&mut srv, &qbuf[..req_len]);
    let (_, rr) = TlvReader::parse(&resp).unwrap();
    assert_eq!(rr.find_result(), Some(QmiResult::SUCCESS));
    assert_eq!(&srv.partition_data("modemst1").unwrap()[SECTOR_SIZE..SECTOR_SIZE + 8], b"MODEMWR!");
    assert_eq!(srv.force_sync_requests(), &[cid]);

    // RamOnly policy must refuse sync_partition without touching sink.
    let mut sink = RecordingSink { writes: Vec::new() };
    assert_eq!(srv.sync_partition("modemst1", &mut sink), Err(SyncError::PolicyRamOnly));
    assert!(sink.writes.is_empty());

    // 5. GET_DEV_ERROR -> status 0
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 5, MSG_GET_DEV_ERROR).unwrap();
    w.u32(0x01, cid).unwrap();
    let req_len = w.finish().unwrap();
    let resp = call_rmtfs(&mut srv, &qbuf[..req_len]);
    let (_, rr) = TlvReader::parse(&resp).unwrap();
    assert_eq!(rr.find_result(), Some(QmiResult::SUCCESS));
    assert_eq!(rr.find_u8(0x10), Some(0));

    // 6. CLOSE
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 6, MSG_CLOSE).unwrap();
    w.u32(0x01, cid).unwrap();
    let req_len = w.finish().unwrap();
    let resp = call_rmtfs(&mut srv, &qbuf[..req_len]);
    let (_, rr) = TlvReader::parse(&resp).unwrap();
    assert_eq!(rr.find_result(), Some(QmiResult::SUCCESS));

    // 7. FORCE_SYNC_IND encoding check
    let ind_len = RmtfsServer::encode_force_sync_ind(7, &[cid], &mut qbuf).unwrap();
    let (ih, ir) = TlvReader::parse(&qbuf[..ind_len]).unwrap();
    assert_eq!(ih.msg_type, MsgType::Indication);
    assert_eq!(ih.msg_id, MSG_FORCE_SYNC_IND);
    let mut sr = SubReader::new(ir.find(0x01).unwrap());
    assert_eq!(sr.u8().unwrap(), 1);
    assert_eq!(sr.u32().unwrap(), cid);
}

#[test]
fn fsg_is_unconditionally_read_only_even_under_explicit_sync() {
    let mut srv = make_small_server(WriteBackPolicy::ExplicitLoggedSync);
    let mut qbuf = [0u8; 256];

    // Open /boot/modem_fsg
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 1, MSG_OPEN).unwrap();
    w.str(0x01, "/boot/modem_fsg").unwrap();
    let len = w.finish().unwrap();
    let resp = call_rmtfs(&mut srv, &qbuf[..len]);
    let cid = TlvReader::parse(&resp).unwrap().1.find_u32(0x10).unwrap();

    // Attempt to write fsg -> must fail, leave fsg unchanged, set dev_error != 0, and log refusal.
    srv.shm_mut()[0..4].copy_from_slice(b"EVIL");
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 2, MSG_RW_IOVEC).unwrap();
    w.u32(0x01, cid).unwrap();
    w.u8(0x02, 1).unwrap();
    w.write_tlv(0x03, |sub| {
        sub.u8(1)?;
        sub.u32(0)?;
        sub.u32(0)?;
        sub.u32(1)?;
        Ok(())
    })
    .unwrap();
    w.u8(0x04, 0).unwrap();
    let len = w.finish().unwrap();
    let resp = call_rmtfs(&mut srv, &qbuf[..len]);
    assert!(!TlvReader::parse(&resp).unwrap().1.find_result().unwrap().is_ok());
    assert_eq!(&srv.partition_data("fsg").unwrap()[0..4], b"FSG0");
    assert!(srv.audit_log().iter().any(|l| l.contains("fsg IS ALWAYS READ-ONLY")));

    // Syncing fsg must also be refused.
    let mut sink = RecordingSink { writes: Vec::new() };
    assert_eq!(srv.sync_partition("fsg", &mut sink), Err(SyncError::ReadOnlyPartition));
    assert!(sink.writes.is_empty());
}

#[test]
fn explicit_logged_sync_writes_with_sha256_and_clears_dirty() {
    let mut srv = make_small_server(WriteBackPolicy::ExplicitLoggedSync);
    let mut qbuf = [0u8; 256];

    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 1, MSG_OPEN).unwrap();
    w.str(0x01, "/boot/modem_fs2").unwrap();
    let len = w.finish().unwrap();
    let cid = TlvReader::parse(&call_rmtfs(&mut srv, &qbuf[..len])).unwrap().1.find_u32(0x10).unwrap();

    srv.shm_mut()[0..6].copy_from_slice(b"NVITEM");
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 2, MSG_RW_IOVEC).unwrap();
    w.u32(0x01, cid).unwrap();
    w.u8(0x02, 1).unwrap();
    w.write_tlv(0x03, |sub| {
        sub.u8(1)?;
        sub.u32(0)?;
        sub.u32(0)?;
        sub.u32(1)?;
        Ok(())
    })
    .unwrap();
    w.u8(0x04, 0).unwrap();
    let len = w.finish().unwrap();
    assert!(TlvReader::parse(&call_rmtfs(&mut srv, &qbuf[..len])).unwrap().1.find_result().unwrap().is_ok());

    let mut sink = RecordingSink { writes: Vec::new() };
    let digest = srv.sync_partition("modemst2", &mut sink).unwrap();
    assert_eq!(digest.len(), 64);
    assert_eq!(digest, sha256_hex(srv.partition_data("modemst2").unwrap()));
    assert_eq!(sink.writes.len(), 1);
    assert_eq!(sink.writes[0].0, "modemst2");
    assert_eq!(sink.writes[0].2, digest);
    assert!(srv.audit_log().iter().any(|l| l.contains("RMTFS SYNC DONE") && l.contains(&digest)));
    // Second sync when clean returns NotDirty.
    assert_eq!(srv.sync_partition("modemst2", &mut sink), Err(SyncError::NotDirty));
    // Verify FIPS 180-4 SHA-256 known vector ("abc").
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn absolute_physical_addresses_match_jr510_modem_sequence() {
    // Reproduces the exact address convention observed on the POCO C40 modem (`mob41-w5c-rmtfs`):
    // ALLOC_BUFF returns 0xb400_0000 (3 MiB), and RW_IOVEC passes absolute physical addresses
    // like 0xb400_0200, 0xb400_0400, 0xb400_0000 (not 0-based offsets).
    const SHM_BASE: u64 = 0xB400_0000;
    let mut srv = RmtfsServer::jr510_blank(WriteBackPolicy::RamOnly, SHM_BASE);
    let mut qbuf = [0u8; 256];

    // Seed synthetic marker at sector 1 and sector 2 of modemst2 via initial write after open.
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 1, MSG_OPEN).unwrap();
    w.str(0x01, "/boot/modem_fs1").unwrap();
    let len = w.finish().unwrap();
    let cid1 = TlvReader::parse(&call_rmtfs(&mut srv, &qbuf[..len])).unwrap().1.find_u32(0x10).unwrap();

    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 2, MSG_OPEN).unwrap();
    w.str(0x01, "/boot/modem_fs2").unwrap();
    let len = w.finish().unwrap();
    let cid2 = TlvReader::parse(&call_rmtfs(&mut srv, &qbuf[..len])).unwrap().1.find_u32(0x10).unwrap();

    // ALLOC_BUFF 0x300000 -> 0xb400_0000
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 3, MSG_ALLOC_BUFF).unwrap();
    w.u32(0x01, cid1).unwrap();
    w.u32(0x02, JR510_SHM_SIZE as u32).unwrap();
    let len = w.finish().unwrap();
    let resp = call_rmtfs(&mut srv, &qbuf[..len]);
    assert_eq!(TlvReader::parse(&resp).unwrap().1.find_u64(0x10), Some(SHM_BASE));

    // Full 6144-sector write to modemst1 from absolute address 0xb400_0000.
    srv.shm_mut()[SECTOR_SIZE..SECTOR_SIZE + 8].copy_from_slice(b"JR510SEC");
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 4, MSG_RW_IOVEC).unwrap();
    w.u32(0x01, cid1).unwrap();
    w.u8(0x02, 1).unwrap(); // write
    w.write_tlv(0x03, |sub| {
        sub.u8(1)?;
        sub.u32(0)?;
        sub.u32(SHM_BASE as u32)?;
        sub.u32(JR510_MODEMST_SECTORS)
    }).unwrap();
    w.u8(0x04, 0).unwrap();
    let len = w.finish().unwrap();
    let resp = call_rmtfs(&mut srv, &qbuf[..len]);
    assert!(TlvReader::parse(&resp).unwrap().1.find_result().unwrap().is_ok());

    // Clear shm, then read sector 1 (1 sector) into absolute address 0xb400_0200.
    srv.shm_mut()[SECTOR_SIZE..SECTOR_SIZE + 8].fill(0);
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 5, MSG_RW_IOVEC).unwrap();
    w.u32(0x01, cid1).unwrap();
    w.u8(0x02, 0).unwrap(); // read
    w.write_tlv(0x03, |sub| {
        sub.u8(1)?;
        sub.u32(1)?;
        sub.u32((SHM_BASE + 0x200) as u32)?;
        sub.u32(1)
    }).unwrap();
    w.u8(0x04, 0).unwrap();
    let len = w.finish().unwrap();
    let resp = call_rmtfs(&mut srv, &qbuf[..len]);
    assert!(TlvReader::parse(&resp).unwrap().1.find_result().unwrap().is_ok());
    assert_eq!(&srv.shm()[0x200..0x208], b"JR510SEC");

    // Read sectors 2..6144 of modemst2 into 0xb400_0400 (exact tail length = 6142 sectors).
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 6, MSG_RW_IOVEC).unwrap();
    w.u32(0x01, cid2).unwrap();
    w.u8(0x02, 0).unwrap();
    w.write_tlv(0x03, |sub| {
        sub.u8(1)?;
        sub.u32(2)?;
        sub.u32((SHM_BASE + 0x400) as u32)?;
        sub.u32(JR510_MODEMST_SECTORS - 2)
    }).unwrap();
    w.u8(0x04, 0).unwrap();
    let len = w.finish().unwrap();
    let resp = call_rmtfs(&mut srv, &qbuf[..len]);
    assert!(TlvReader::parse(&resp).unwrap().1.find_result().unwrap().is_ok());

    // Out-of-range physical address (outside [0xb400_0000, 0xb430_0000)) must be refused.
    let mut w = TlvWriter::new(&mut qbuf, MsgType::Request, 7, MSG_RW_IOVEC).unwrap();
    w.u32(0x01, cid1).unwrap();
    w.u8(0x02, 0).unwrap();
    w.write_tlv(0x03, |sub| {
        sub.u8(1)?;
        sub.u32(0)?;
        sub.u32(0x8000_0000)?;
        sub.u32(1)
    }).unwrap();
    w.u8(0x04, 0).unwrap();
    let len = w.finish().unwrap();
    let resp = call_rmtfs(&mut srv, &qbuf[..len]);
    assert!(!TlvReader::parse(&resp).unwrap().1.find_result().unwrap().is_ok());
}
