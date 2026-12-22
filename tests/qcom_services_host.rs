//! Host tests for qcom_ipc's AP services: Service Locator (0x40) and TFTP over QRTR (4096) (100005-MOB-0045).
//! Models the modem's `elf_loader` discovering `wlan_pd` and fetching `wlanmdsp.mbn` with seek/rsize/wsize/blksize.
//! Host models only; nothing here has run on the phone (MC-12.1, MC-12.2).
#![allow(dead_code)]

#[path = "../qcom_ipc/src/shm.rs"]
mod shm;
#[path = "../qcom_ipc/src/qrtr.rs"]
mod qrtr;
#[path = "../qcom_ipc/src/qmi.rs"]
mod qmi;
#[path = "../qcom_ipc/src/servloc.rs"]
mod servloc;
#[path = "../qcom_ipc/src/tftp.rs"]
mod tftp;

use qmi::{MsgType, QmiResult, SubReader, TlvReader, TlvWriter, ERR_MALFORMED_MSG};
use servloc::{ServLoc, MSG_GET_DOMAIN_LIST, MSG_IND_REGISTER, MSG_PFR};
use std::collections::HashMap;
use tftp::{
    FileStore, Outcome, TftpServer, ERR_ACCESS_VIOLATION, ERR_END_OF_TRANSFER, ERR_NOT_FOUND,
    OP_ACK, OP_DATA, OP_ERROR, OP_OACK, OP_RRQ, OP_WRQ,
};

struct MemFs {
    files: HashMap<String, Vec<u8>>,
}

impl FileStore for MemFs {
    fn size(&mut self, path: &str) -> Option<usize> { self.files.get(path).map(|v| v.len()) }
    fn read_at(&mut self, path: &str, offset: usize, out: &mut [u8]) -> Option<usize> {
        let data = self.files.get(path)?;
        if offset > data.len() { return None; }
        let n = (data.len() - offset).min(out.len());
        out[..n].copy_from_slice(&data[offset..offset + n]);
        Some(n)
    }
}

fn build_rrq(path: &str, mode: &str, opts: &[(&str, &str)]) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&OP_RRQ.to_be_bytes());
    v.extend_from_slice(path.as_bytes());
    v.push(0);
    v.extend_from_slice(mode.as_bytes());
    v.push(0);
    for &(k, val) in opts {
        v.extend_from_slice(k.as_bytes());
        v.push(0);
        v.extend_from_slice(val.as_bytes());
        v.push(0);
    }
    v
}

fn build_ack(blk: u16) -> [u8; 4] {
    let mut b = [0u8; 4];
    b[0..2].copy_from_slice(&OP_ACK.to_be_bytes());
    b[2..4].copy_from_slice(&blk.to_be_bytes());
    b
}

#[test]
fn service_locator_serves_jr510_domains_and_pfr() {
    let sl = ServLoc::jr510();
    let mut req = [0u8; 128];
    let mut resp = [0u8; 512];

    // 1. Query "tms/servreg" -> returns both root_pd and wlan_pd with instance 180.
    let mut w = TlvWriter::new(&mut req, MsgType::Request, 1, MSG_GET_DOMAIN_LIST).unwrap();
    w.str(0x01, "tms/servreg").unwrap();
    let rlen = w.finish().unwrap();
    let n = sl.handle(&req[..rlen], &mut resp).unwrap();
    let (hdr, r) = TlvReader::parse(&resp[..n]).unwrap();
    assert_eq!((hdr.msg_type, hdr.txn_id, hdr.msg_id), (MsgType::Response, 1, MSG_GET_DOMAIN_LIST));
    assert_eq!(r.find_result(), Some(QmiResult::SUCCESS));
    assert_eq!(r.find_u16(0x10), Some(2));
    assert_eq!(r.find_u16(0x11), Some(1));
    let mut sub = SubReader::new(r.find(0x12).unwrap());
    assert_eq!(sub.u8().unwrap(), 2);
    assert_eq!(sub.str_u8().unwrap(), "msm/modem/root_pd");
    assert_eq!((sub.u32().unwrap(), sub.bool().unwrap(), sub.u32().unwrap()), (180, false, 0));
    assert_eq!(sub.str_u8().unwrap(), "msm/modem/wlan_pd");
    assert_eq!((sub.u32().unwrap(), sub.bool().unwrap(), sub.u32().unwrap()), (180, false, 0));

    // 2. Paginated query with domain_offset=1 returns only wlan_pd while total_domains stays 2.
    let mut w = TlvWriter::new(&mut req, MsgType::Request, 2, MSG_GET_DOMAIN_LIST).unwrap();
    w.str(0x01, "tms/servreg").unwrap().u32(0x10, 1).unwrap();
    let rlen = w.finish().unwrap();
    let n = sl.handle(&req[..rlen], &mut resp).unwrap();
    let (_, r) = TlvReader::parse(&resp[..n]).unwrap();
    assert_eq!(r.find_u16(0x10), Some(2));
    let mut sub = SubReader::new(r.find(0x12).unwrap());
    assert_eq!(sub.u8().unwrap(), 1);
    assert_eq!(sub.str_u8().unwrap(), "msm/modem/wlan_pd");

    // 3. Query "kernel/elf_loader" and "wlan/fw" -> wlan_pd, instance 180.
    for svc in ["kernel/elf_loader", "wlan/fw"] {
        let mut w = TlvWriter::new(&mut req, MsgType::Request, 3, MSG_GET_DOMAIN_LIST).unwrap();
        w.str(0x01, svc).unwrap();
        let rlen = w.finish().unwrap();
        let n = sl.handle(&req[..rlen], &mut resp).unwrap();
        let (_, r) = TlvReader::parse(&resp[..n]).unwrap();
        assert_eq!(r.find_u16(0x10), Some(1));
        let mut sub = SubReader::new(r.find(0x12).unwrap());
        assert_eq!(sub.u8().unwrap(), 1);
        assert_eq!(sub.str_u8().unwrap(), "msm/modem/wlan_pd");
        assert_eq!(sub.u32().unwrap(), 180);
    }

    // 4. PFR (0x24) and IND_REGISTER (0x20) return SUCCESS.
    for msg_id in [MSG_PFR, MSG_IND_REGISTER] {
        let mut w = TlvWriter::new(&mut req, MsgType::Request, 4, msg_id).unwrap();
        w.str(0x01, "wlan/fw").unwrap().str(0x02, "reason").unwrap();
        let rlen = w.finish().unwrap();
        let n = sl.handle(&req[..rlen], &mut resp).unwrap();
        let (_, r) = TlvReader::parse(&resp[..n]).unwrap();
        assert_eq!(r.find_result(), Some(QmiResult::SUCCESS));
    }

    // 5. Missing service TLV returns ERR_MALFORMED_MSG.
    let w = TlvWriter::new(&mut req, MsgType::Request, 5, MSG_GET_DOMAIN_LIST).unwrap();
    let rlen = w.finish().unwrap();
    let n = sl.handle(&req[..rlen], &mut resp).unwrap();
    let (_, r) = TlvReader::parse(&resp[..n]).unwrap();
    assert_eq!(r.find_result(), Some(QmiResult::failure(ERR_MALFORMED_MSG)));
}

#[test]
fn tftp_serves_wlanmdsp_slice_with_options_and_refuses_writes_and_traversal() {
    let mut fs = MemFs { files: HashMap::new() };
    let blob: Vec<u8> = (0..10_000usize).map(|i| ((i * 13 + 7) & 0xFF) as u8).collect();
    fs.files.insert("data/firmware/qcom/jr510/wlanmdsp.mbn".to_string(), blob.clone());

    let mut srv = TftpServer::new("data/firmware/qcom/jr510/", 4096);
    let mut tx_buf = [0u8; 2048];
    let mut next_port = 0x4100u32;

    // 1. Model elf_loader RRQ with blksize=1024, tsize=0, seek=4096, rsize=2500, wsize=2, timeoutms=1000.
    let rrq = build_rrq(
        "/readonly/firmware/image/wlanmdsp.mbn",
        "octet",
        &[("blksize", "1024"), ("tsize", "0"), ("seek", "4096"), ("rsize", "2500"), ("wsize", "2"), ("timeoutms", "1000")],
    );
    let mut sent = Vec::new();
    let out = srv.handle_listen(
        &mut fs,
        4096,
        0,
        77,
        &rrq,
        &mut tx_buf,
        || { let p = next_port; next_port += 1; p },
        |sp, dn, dp, data| sent.push((sp, dn, dp, data.to_vec())),
    );
    assert_eq!(out, Outcome::Started { local_port: 0x4100 });
    assert_eq!(sent.len(), 1);
    let (xfer_port, dn, dp, ref oack) = sent[0];
    assert_eq!((xfer_port, dn, dp), (0x4100, 0, 77));
    assert_eq!(u16::from_be_bytes([oack[0], oack[1]]), OP_OACK);
    let oack_str = String::from_utf8_lossy(&oack[2..]);
    assert!(oack_str.contains("blksize\01024\0"));
    assert!(oack_str.contains("tsize\02500\0"));
    assert!(oack_str.contains("rsize\02500\0"));
    assert!(oack_str.contains("seek\04096\0"));
    assert!(oack_str.contains("wsize\02\0"));

    // 2. Client ACKs OACK (block 0) -> receives window of 2 blocks (1024 + 1024).
    sent.clear();
    let ack0 = build_ack(0);
    assert_eq!(
        srv.handle_session(&mut fs, xfer_port, 0, 77, &ack0, &mut tx_buf, |sp, dn, dp, d| sent.push((sp, dn, dp, d.to_vec()))),
        Outcome::Continued
    );
    assert_eq!(sent.len(), 2);
    assert_eq!(u16::from_be_bytes([sent[0].3[0], sent[0].3[1]]), OP_DATA);
    assert_eq!(u16::from_be_bytes([sent[0].3[2], sent[0].3[3]]), 1);
    assert_eq!(u16::from_be_bytes([sent[1].3[2], sent[1].3[3]]), 2);
    let mut got = Vec::new();
    got.extend_from_slice(&sent[0].3[4..]);
    got.extend_from_slice(&sent[1].3[4..]);

    // 3. Client ACKs block 2 -> receives final short block 3 (452 bytes).
    sent.clear();
    let ack2 = build_ack(2);
    assert_eq!(
        srv.handle_session(&mut fs, xfer_port, 0, 77, &ack2, &mut tx_buf, |sp, dn, dp, d| sent.push((sp, dn, dp, d.to_vec()))),
        Outcome::Continued
    );
    assert_eq!(sent.len(), 1);
    assert_eq!(u16::from_be_bytes([sent[0].3[2], sent[0].3[3]]), 3);
    assert_eq!(sent[0].3.len() - 4, 452);
    got.extend_from_slice(&sent[0].3[4..]);
    assert_eq!(got, blob[4096..4096 + 2500]);

    // 4. Client ACKs block 3 -> session closes cleanly.
    let ack3 = build_ack(3);
    assert_eq!(
        srv.handle_session(&mut fs, xfer_port, 0, 77, &ack3, &mut tx_buf, |_, _, _, _| {}),
        Outcome::Completed
    );
    assert!(!srv.has_session(xfer_port));

    // 5. Error 9 (Qualcomm end-of-transfer) closes cleanly as Completed, not an error.
    let rrq2 = build_rrq("/readonly/firmware/image/wlanmdsp.mbn", "octet", &[("blksize", "512")]);
    let Outcome::Started { local_port: p2 } = srv.handle_listen(
        &mut fs, 4096, 0, 88, &rrq2, &mut tx_buf,
        || { let p = next_port; next_port += 1; p }, |_, _, _, _| {},
    ) else { panic!("expected Started") };
    let mut err9 = [0u8; 8];
    err9[0..2].copy_from_slice(&OP_ERROR.to_be_bytes());
    err9[2..4].copy_from_slice(&ERR_END_OF_TRANSFER.to_be_bytes());
    assert_eq!(srv.handle_session(&mut fs, p2, 0, 88, &err9, &mut tx_buf, |_, _, _, _| {}), Outcome::Completed);

    // 6. Live JR510 vendor path prefix (/readonly/vendor/firmware_mnt/image/wlanmdsp.mbn) with blksize=7680, wsize=10.
    let mut big_srv = TftpServer::new("data/firmware/qcom/jr510/", 8192);
    let mut big_tx = [0u8; 8200];
    let vendor_rrq = build_rrq(
        "/readonly/vendor/firmware_mnt/image/wlanmdsp.mbn",
        "octet",
        &[("blksize", "7680"), ("tsize", "0"), ("seek", "0"), ("rsize", "10000"), ("wsize", "10")],
    );
    sent.clear();
    let Outcome::Started { local_port: vp } = big_srv.handle_listen(
        &mut fs, 4096, 0, 101, &vendor_rrq, &mut big_tx,
        || { let p = next_port; next_port += 1; p },
        |sp, dn, dp, d| sent.push((sp, dn, dp, d.to_vec())),
    ) else { panic!("expected Started for vendor path") };
    assert!(String::from_utf8_lossy(&sent[0].3[2..]).contains("blksize\07680\0"));
    sent.clear();
    assert_eq!(
        big_srv.handle_session(&mut fs, vp, 0, 101, &build_ack(0), &mut big_tx, |sp, dn, dp, d| sent.push((sp, dn, dp, d.to_vec()))),
        Outcome::Continued
    );
    assert_eq!(sent.len(), 2); // 7680 + 2320 = 10000 bytes in 1 window
    assert_eq!((sent[0].3.len() - 4, sent[1].3.len() - 4), (7680, 2320));
    assert_eq!(big_srv.handle_session(&mut fs, vp, 0, 101, &build_ack(2), &mut big_tx, |_, _, _, _| {}), Outcome::Completed);

    // 7. RAM-only WRQ sink for /readwrite/server_check.txt (modem liveness probe: "hello").
    let mut wrq_ok = Vec::new();
    wrq_ok.extend_from_slice(&OP_WRQ.to_be_bytes());
    wrq_ok.extend_from_slice(b"/readwrite/server_check.txt\0octet\0blksize\07680\0wsize\010\0");
    sent.clear();
    let Outcome::Started { local_port: wp } = big_srv.handle_listen(
        &mut fs, 4096, 0, 102, &wrq_ok, &mut big_tx,
        || { let p = next_port; next_port += 1; p },
        |sp, dn, dp, d| sent.push((sp, dn, dp, d.to_vec())),
    ) else { panic!("expected Started for /readwrite/server_check.txt") };
    assert_eq!(u16::from_be_bytes([sent[0].3[0], sent[0].3[1]]), OP_OACK);
    let mut wr_data = Vec::new();
    wr_data.extend_from_slice(&OP_DATA.to_be_bytes());
    wr_data.extend_from_slice(&1u16.to_be_bytes());
    wr_data.extend_from_slice(b"hello");
    sent.clear();
    assert_eq!(
        big_srv.handle_session(&mut fs, wp, 0, 102, &wr_data, &mut big_tx, |sp, dn, dp, d| sent.push((sp, dn, dp, d.to_vec()))),
        Outcome::Completed
    );
    assert_eq!(sent[0].3, build_ack(1));
    assert!(!big_srv.has_session(wp));

    // 8. WRQ outside /readwrite/, traversal paths, and missing files are strictly refused.
    for bad_wrq in ["/readonly/firmware/image/wlanmdsp.mbn", "/readwrite/../escape", "/readwrite/sub/a.tmp", "/etc/passwd"] {
        let mut wrq = Vec::new();
        wrq.extend_from_slice(&OP_WRQ.to_be_bytes());
        wrq.extend_from_slice(bad_wrq.as_bytes());
        wrq.extend_from_slice(b"\0octet\0");
        assert_eq!(srv.handle_listen(&mut fs, 4096, 0, 99, &wrq, &mut tx_buf, || 0x4200, |_, _, _, _| {}), Outcome::Refused(ERR_ACCESS_VIOLATION));
    }

    for bad_path in ["/etc/passwd", "/readonly/firmware/image/../secret", "/readonly/vendor/firmware_mnt/image/../secret", "/readonly/firmware/image/sub/a.mbn", "/readonly/firmware/image/"] {
        let r = build_rrq(bad_path, "octet", &[]);
        assert_eq!(srv.handle_listen(&mut fs, 4096, 0, 99, &r, &mut tx_buf, || 0x4200, |_, _, _, _| {}), Outcome::Refused(ERR_ACCESS_VIOLATION));
    }

    let missing = build_rrq("/readonly/firmware/image/nonexistent.mbn", "octet", &[]);
    assert_eq!(srv.handle_listen(&mut fs, 4096, 0, 99, &missing, &mut tx_buf, || 0x4200, |_, _, _, _| {}), Outcome::Refused(ERR_NOT_FOUND));
}

mod qcom_ipc { pub(crate) use crate::{qmi, qrtr, rmtfs, servloc, tftp}; }
#[path = "../wcn_wifi/src/replies.rs"]
mod replies;

#[test]
fn jr510_firmware_uses_one_confirmed_block_and_keeps_a_stalled_reply() {
    let mut srv = TftpServer::jr510("fw/");
    let mut fs = MemFs { files: HashMap::new() };
    let blob: Vec<u8> = (0..4_041_588).map(|i| (i % 251) as u8).collect();
    fs.files.insert("fw/wlanmdsp.mbn".into(), blob.clone());
    let mut buf = [0u8; 8200];
    let mut q = replies::Replies::EMPTY;
    let rrq = build_rrq("/readonly/vendor/firmware_mnt/image/wlanmdsp.mbn", "octet",
        &[("blksize", "7680"), ("wsize", "10"), ("rsize", "4041588")]);
    assert_eq!(srv.handle_listen(&mut fs, 4096, 0, 69, &rrq, &mut buf, || 4100,
        |p, n, d, b| q.push(p, n, d, b).unwrap()), Outcome::Started { local_port: 4100 });
    let (_, oack) = qrtr::decode_packet(q.front().unwrap()).unwrap();
    assert!(String::from_utf8_lossy(oack).contains("wsize\0\x31\0"));
    q.sent();
    for ack in 0..527u16 {
        let mut send = |p, n, d, b: &[u8]| q.push(p, n, d, b).unwrap();
        if ack == 0 {
            for wrong in [1, u16::MAX] {
                assert_eq!(srv.handle_session(&mut fs, 4100, 0, 69, &build_ack(wrong), &mut buf, &mut send), Outcome::Ignored);
            }
        }
        assert_eq!(srv.handle_session(&mut fs, 4100, 0, 69, &build_ack(ack), &mut buf, send), Outcome::Continued);
        let (hdr, data) = qrtr::decode_packet(q.front().unwrap()).unwrap();
        assert_eq!((hdr.src_port, hdr.dst_node, hdr.dst_port), (4100, 0, 69));
        assert_eq!(u16::from_be_bytes([data[2], data[3]]), ack + 1);
        let start = ack as usize * 7680;
        assert_eq!(&data[4..], &blob[start..(start + 7680).min(blob.len())]);
        if ack == 41 || ack == 526 {
            let stalled = q.front().unwrap().to_vec();
            assert_eq!(srv.handle_session(&mut fs, 4100, 0, 69, &build_ack(ack), &mut buf,
                |p,n,d,b| q.push(p,n,d,b).unwrap()), Outcome::Continued);
            assert_eq!(q.front().unwrap(), stalled);
            q.sent();
            assert_eq!(q.front().unwrap(), stalled);
        }
        q.sent();
        assert!(q.front().is_none());
    }
    assert_eq!(srv.handle_session(&mut fs, 4100, 0, 69, &build_ack(527), &mut buf, |_,_,_,_| panic!()), Outcome::Completed);
}

#[test]
fn jr510_short_read_and_backpressure_do_not_report_eof_or_overwrite_data() {
    let mut q = replies::Replies::EMPTY;
    for port in 1..=8 { q.push(port, 0, 69, &[1]).unwrap(); }
    assert_eq!(q.push(9, 0, 69, &[2]), Err(qrtr::Error::TableFull));
    for port in 1..=8 {
        assert_eq!(qrtr::decode_packet(q.front().unwrap()).unwrap().0.src_port, port);
        q.sent();
    }
    assert_eq!(q.push(9, 0, 69, &[0; 8256]), Err(qrtr::Error::BufferTooSmall));
    assert!(q.front().is_none());
    let mut srv = TftpServer::jr510("fw/");
    let mut fs = MemFs { files: HashMap::new() };
    fs.files.insert("fw/wlanmdsp.mbn".into(), vec![1; 50]);
    let mut buf = [0u8; 1024];
    let rrq = build_rrq("/readonly/firmware/image/wlanmdsp.mbn", "octet", &[("rsize", "0")]);
    srv.handle_listen(&mut fs, 4096, 0, 69, &rrq, &mut buf, || 4100, |_,_,_,b| {
        assert!(String::from_utf8_lossy(b).contains("rsize\0\x35\x30\0"));
    });
    fs.files.clear();
    let mut error = false;
    let outcome = srv.handle_session(&mut fs, 4100, 0, 69, &build_ack(0), &mut buf, |_,_,_,b| {
        error = b[..2] == OP_ERROR.to_be_bytes();
    });
    assert_eq!(outcome, Outcome::Refused(ERR_NOT_FOUND));
    assert!(error && !srv.has_session(4100));
}

#[path = "../qcom_ipc/src/rmtfs.rs"]
mod rmtfs;

const BASE: u32 = 0x90000000;
struct SharedWindow(std::rc::Rc<std::cell::RefCell<Vec<u8>>>);
impl rmtfs::Window for SharedWindow {
    fn base(&self) -> u64 { BASE as u64 }
    fn len(&self) -> usize { self.0.borrow().len() }
    fn read(&self, off: usize, dst: &mut [u8]) { dst.copy_from_slice(&self.0.borrow()[off..off + dst.len()]); }
    fn write(&mut self, off: usize, data: &[u8]) { self.0.borrow_mut()[off..off + data.len()].copy_from_slice(data); }
}

fn request(mid: u16, fields: &[(u8, &[u8])]) -> Vec<u8> {
    let mut buf = vec![0; 512];
    let mut w = TlvWriter::new(&mut buf, MsgType::Request, 42, mid).unwrap();
    for (tag, data) in fields { w.bytes(*tag, data).unwrap(); }
    let n = w.finish().unwrap();
    buf.truncate(n);
    buf
}

fn io(cid: u32, dir: u8, vectors: &[[u32; 3]]) -> Vec<u8> {
    let mut list = vec![vectors.len() as u8];
    for v in vectors { for x in v { list.extend_from_slice(&x.to_le_bytes()); } }
    request(3, &[(1, &cid.to_le_bytes()), (2, &[dir]), (3, &list), (4, &[1])])
}

fn handle(store: &mut rmtfs::Storage<'_, SharedWindow>, input: &[u8]) -> (bool, Option<u64>) {
    let mut buf = [0; 32];
    let n = store.handle(0, 55, input, &mut buf).unwrap();
    let (h, r) = TlvReader::parse(&buf[..n]).unwrap();
    assert_eq!((h.msg_type, h.txn_id, h.msg_id), (MsgType::Response, 42, input[3] as u16));
    (r.find_result().unwrap().is_ok(), r.find_u64(16).or_else(|| r.find_u32(16).map(u64::from)))
}

fn prepared<'a>(snapshot: &[u8], scratch: &'a mut [u8], window: SharedWindow) -> rmtfs::Storage<'a, SharedWindow> {
    let mut fs = rmtfs::Storage::new(snapshot, scratch, window).unwrap();
    assert_eq!(handle(&mut fs, &request(1, &[(1, b"/boot/modem_fs1")])), (true, Some(1)));
    assert_eq!(handle(&mut fs, &request(1, &[(1, b"/boot/modem_fs2")])), (true, Some(2)));
    assert!(!handle(&mut fs, &io(1, 0, &[[1, BASE, 1]])).0);
    assert_eq!(handle(&mut fs, &request(4, &[(1, &1u32.to_le_bytes()), (2, &0x300000u32.to_le_bytes())])), (true, Some(BASE as u64)));
    fs
}

#[test]
fn ram_modem_storage_replays_the_two_jr510_clients_and_discards_changes() {
    use rmtfs::BYTES;
    let mut snapshot = vec![0x33; 2 * BYTES];
    snapshot[BYTES..].fill(0x44);
    let window = std::rc::Rc::new(std::cell::RefCell::new(vec![0; BYTES]));
    let mut scratch = vec![0; 2 * BYTES];
    {
        let mut fs = prepared(&snapshot, &mut scratch, SharedWindow(window.clone()));
        for cid in [1, 2] {
            assert_eq!(handle(&mut fs, &io(cid, 0, &[[1, BASE + 512, 1]])), (true, None));
            assert_eq!(window.borrow()[512], if cid == 1 { 0x33 } else { 0x44 });
        }
        assert!(handle(&mut fs, &io(2, 0, &[[2, BASE + 1024, 6142]])).0);
        assert_eq!(window.borrow()[BYTES - 1], 0x44);
        for cid in [1, 2, 1] {
            window.borrow_mut().fill(0x5a);
            assert!(handle(&mut fs, &io(cid, 1, &[[0, BASE, 6144]])).0);
        }
        window.borrow_mut().fill(0);
        assert!(handle(&mut fs, &io(1, 0, &[[0, BASE, 6144]])).0);
        assert!(window.borrow().iter().all(|x| *x == 0x5a));
    }
    assert!(scratch.iter().all(|x| *x == 0));
    assert_eq!((snapshot[0], snapshot[BYTES]), (0x33, 0x44));
    let mut fs = prepared(&snapshot, &mut scratch, SharedWindow(window.clone()));
    assert!(handle(&mut fs, &io(1, 0, &[[0, BASE, 1]])).0);
    assert_eq!(window.borrow()[0], 0x33);
}

#[test]
fn ram_modem_storage_rejects_bad_owners_and_validates_the_whole_batch_first() {
    use rmtfs::BYTES;
    let snapshot = vec![0x33; 2 * BYTES];
    let mut scratch = vec![0; 2 * BYTES];
    let w = std::rc::Rc::new(std::cell::RefCell::new(vec![0; BYTES]));
    assert!(rmtfs::Storage::new(&[], &mut scratch, SharedWindow(w.clone())).is_none());
    let mut fs = prepared(&snapshot, &mut scratch, SharedWindow(w.clone()));
    let cmd = io(1, 0, &[[0, BASE, 1]]);
    for (node, port) in [(0, 56), (1, 55)] { assert!(fs.handle(node, port, &cmd, &mut [0; 32]).is_err()); }
    assert!(fs.handle(0, 55, &cmd, &mut [0; 24]).is_err());
    for n in 0..cmd.len() { assert!(fs.handle(0, 55, &cmd[..n], &mut [0; 32]).is_err()); }
    assert!(!handle(&mut fs, &request(1, &[(1, b"/boot/modem_fs1.extra")])).0);
    assert!(!handle(&mut fs, &request(1, &[(1, b"/boot/modem_fs1"), (1, b"/boot/modem_fs2")])).0);
    for bad in [[0, 0, 1], [0, BASE - 1, 1], [0, BASE + 1, 1], [0, BASE + BYTES as u32, 1],
                [6144, BASE, 1], [0, BASE, 0], [0, BASE, 6144], [0, BASE, u32::MAX], [u32::MAX, BASE, 2]] {
        for direction in [0, 1] {
            assert!(!handle(&mut fs, &io(1, direction, &[[0, BASE, 1], bad])).0);
        }
    }
    assert_eq!(w.borrow()[0], 0);
    assert!(handle(&mut fs, &cmd).0);
    assert_eq!(w.borrow()[0], 0x33);
    assert!(handle(&mut fs, &request(2, &[(1, &1u32.to_le_bytes())])).0);
    assert!(!handle(&mut fs, &cmd).0);
}

#[path = "../wcn_wifi/src/services.rs"]
mod services;

fn storage_hello(svc: &mut services::Services<'_>, q: &mut replies::Replies) -> bool {
    use qrtr::{CtrlMsg, LOCAL_NODE_AP};
    let mut packet = [0; 64];
    let n = qrtr::encode_ctrl(&CtrlMsg::Hello, 0, LOCAL_NODE_AP, &mut packet).unwrap();
    assert_eq!(svc.receive(&packet[..n], q), Ok(None));
    let mut announced = false;
    while let Some(len) = svc.router.next_ctrl(&mut packet) {
        let (hdr, body) = qrtr::decode_packet(&packet[..len.unwrap()]).unwrap();
        if let CtrlMsg::NewServer(e) = qrtr::decode_ctrl(hdr.pkt_type, body).unwrap() {
            if e.service == 14 {
                assert_eq!((e.node, e.port, e.instance), (LOCAL_NODE_AP, 14, 1));
                assert!(!announced);
                announced = true;
            }
        }
    }
    announced
}

fn modem_packet(port: u32, data: &[u8]) -> Vec<u8> {
    let mut frame = vec![0; 512];
    let n = qrtr::Router::new(0).encode_data(port, qrtr::LOCAL_NODE_AP, 14, false, data, &mut frame).unwrap();
    frame.truncate(n);
    frame
}

#[test]
fn storage_is_not_published_or_answered_without_the_private_snapshot() {
    let mut q = replies::Replies::EMPTY;
    let mut svc = services::Services::new(None).unwrap();
    assert!(!storage_hello(&mut svc, &mut q));
    let mut msg = modem_packet(55, &request(1, &[(1, b"/boot/modem_fs1")]));
    assert_eq!(svc.receive(&msg, &mut q), Ok(None));
    assert!(q.front().is_none());
    msg[28..32].copy_from_slice(&tftp::DEFAULT_PORT.to_le_bytes());
    assert!(matches!(svc.receive(&msg, &mut q), Ok(Some(qrtr::RxEvent::Data { dst_port: tftp::DEFAULT_PORT, .. }))));
}

#[test]
fn qrtr_storage_has_one_peer_and_no_mutation_without_space_for_its_reply() {
    use rmtfs::BYTES;
    let snapshot = vec![0x33; 2 * BYTES];
    let mut scratch = vec![0; 2 * BYTES];
    let window = std::rc::Rc::new(std::cell::RefCell::new(vec![0x54; BYTES]));
    let mut fs = rmtfs::Storage::new(&snapshot, &mut scratch, SharedWindow(window.clone())).unwrap();
    let mut svc = services::Services::new(Some(&mut fs)).unwrap();
    let mut q = replies::Replies::EMPTY;
    let open = request(1, &[(1, b"/boot/modem_fs1")]);
    let other = modem_packet(72, &open);
    assert_eq!(svc.receive(&other, &mut q), Ok(None));
    assert!(q.front().is_none());
    assert!(storage_hello(&mut svc, &mut q));
    let mut trailing = other.clone();
    trailing.extend_from_slice(&[0; 4]);
    assert_eq!(svc.receive(&trailing, &mut q), Ok(None));
    assert!(q.front().is_none());
    for op in [open, request(4, &[(1, &1u32.to_le_bytes()), (2, &0x300000u32.to_le_bytes())])] {
        assert_eq!(svc.receive(&modem_packet(55, &op), &mut q), Ok(None));
        let (hdr, data) = qrtr::decode_packet(q.front().unwrap()).unwrap();
        assert_eq!((hdr.src_node, hdr.src_port, hdr.dst_node, hdr.dst_port), (qrtr::LOCAL_NODE_AP, 14, 0, 55));
        let (h, reader) = TlvReader::parse(data).unwrap();
        assert_eq!((h.msg_type, h.txn_id), (MsgType::Response, 42));
        assert!(reader.find_result().unwrap().is_ok());
        q.sent();
    }
    assert_eq!(svc.receive(&other, &mut q), Ok(None));
    assert!(q.front().is_none());
    while !q.full() { q.push(4096, 0, 69, b"pending").unwrap(); }
    let first = q.front().unwrap().to_vec();
    let write = modem_packet(55, &io(1, 1, &[[0, BASE, 1]]));
    assert_eq!(svc.receive(&write, &mut q), Err(qrtr::Error::TableFull));
    assert_eq!(q.front().unwrap(), first);
    while q.front().is_some() { q.sent(); }
    let read = modem_packet(55, &io(1, 0, &[[0, BASE, 1]]));
    assert_eq!(svc.receive(&read, &mut q), Ok(None));
    assert_eq!(window.borrow()[0], 0x33);
    q.sent();
    window.borrow_mut()[0] = 0x77;
    assert_eq!(svc.receive(&write, &mut q), Ok(None));
    q.sent();
    window.borrow_mut()[0] = 0;
    assert_eq!(svc.receive(&read, &mut q), Ok(None));
    assert_eq!(window.borrow()[0], 0x77);
    assert_eq!(snapshot[0], 0x33);
}

#[test]
fn jr510_routes_each_request_to_its_own_port_on_the_modem_node() {
    use rmtfs::BYTES;
    let mut snapshot = vec![0x33; 2 * BYTES];
    snapshot[BYTES..].fill(0x44);
    let mut scratch = vec![0; 2 * BYTES];
    let window = std::rc::Rc::new(std::cell::RefCell::new(vec![0; BYTES]));
    let mut fs = rmtfs::Storage::jr510_mpss(&snapshot, &mut scratch, SharedWindow(window.clone())).unwrap();
    let mut svc = services::Services::new(Some(&mut fs)).unwrap();
    let mut q = replies::Replies::EMPTY;
    let open = request(1, &[(1, b"/boot/modem_fs1")]);
    let mut ctrl = [0; 64];
    let n = qrtr::encode_ctrl(&qrtr::CtrlMsg::Hello, 3, qrtr::LOCAL_NODE_AP, &mut ctrl).unwrap();
    assert_eq!(svc.receive(&ctrl[..n], &mut q), Ok(None));
    assert_eq!(svc.router.remote_node(), None);
    assert_eq!(svc.receive(&modem_packet(9, &open), &mut q), Ok(None));
    assert!(q.front().is_none());
    assert!(storage_hello(&mut svc, &mut q));
    let mut rogue = modem_packet(9, &open);
    rogue[8..12].copy_from_slice(&3u32.to_le_bytes());
    assert_eq!(svc.receive(&rogue, &mut q), Ok(None));
    assert!(q.front().is_none());
    let mut send = |port, req: &[u8], answered: bool| {
        assert_eq!(svc.receive(&modem_packet(port, req), &mut q), Ok(None));
        if !answered {
            assert!(q.front().is_none());
            return;
        }
        let (hdr, data) = qrtr::decode_packet(q.front().unwrap()).unwrap();
        assert_eq!((hdr.dst_node, hdr.dst_port), (0, port));
        assert!(TlvReader::parse(data).unwrap().1.find_result().unwrap().is_ok());
        q.sent();
    };
    send(0, &open, false);
    send(qrtr::PORT_CTRL, &open, false);
    send(9, &open, true);
    send(10, &request(1, &[(1, b"/boot/modem_fs2")]), true);
    send(12, &request(4, &[(1, &1u32.to_le_bytes()), (2, &0x300000u32.to_le_bytes())]), true);
    for (port, cid, value) in [(13, 1, 0x33), (14, 2, 0x44)] {
        send(port, &io(cid, 0, &[[1, BASE + 512, 1]]), true);
        assert_eq!(window.borrow()[512], value);
    }
    send(15, &io(2, 0, &[[2, BASE + 1024, 6142]]), true);
    assert_eq!(window.borrow()[BYTES - 1], 0x44);
    for (port, cid) in [(18, 1), (22, 2), (83, 1)] {
        window.borrow_mut().fill(port as u8);
        send(port, &io(cid, 1, &[[0, BASE, 6144]]), true);
    }
    for (port, cid, value) in [(84, 1, 83), (85, 2, 22)] {
        send(port, &io(cid, 0, &[[0, BASE, 1]]), true);
        assert_eq!(window.borrow()[0], value);
    }
    assert_eq!((snapshot[0], snapshot[BYTES]), (0x33, 0x44));
    assert_eq!(svc.receive(&modem_packet(86, &open), &mut q), Ok(None));
    let (_, data) = qrtr::decode_packet(q.front().unwrap()).unwrap();
    assert!(!TlvReader::parse(data).unwrap().1.find_result().unwrap().is_ok());
    q.sent();
    let n = qrtr::encode_ctrl(&qrtr::CtrlMsg::Bye, 3, qrtr::LOCAL_NODE_AP, &mut ctrl).unwrap();
    assert_eq!(svc.receive(&ctrl[..n], &mut q), Ok(None));
    assert_eq!(svc.router.remote_node(), Some(0));
    let n = qrtr::encode_ctrl(&qrtr::CtrlMsg::Bye, 0, qrtr::LOCAL_NODE_AP, &mut ctrl).unwrap();
    assert_eq!(svc.receive(&ctrl[..n], &mut q), Err(qrtr::Error::PeerClosed));
    let stale = modem_packet(87, &io(1, 0, &[[0, BASE, 1]]));
    assert_eq!(svc.receive(&stale, &mut q), Ok(None));
    assert!(q.front().is_none());
    assert_eq!(window.borrow()[0], 22);
}

#[test]
fn panel_announces_without_answering_or_touching_storage() {
    struct NoAccess;
    impl services::ModemStorage for NoAccess {
        fn respond(&mut self, _: u32, _: u32, _: &[u8], _: &mut [u8]) -> Option<usize> {
            panic!("panel probe reached the storage handler");
        }
    }
    let mut storage = NoAccess;
    let mut svc = services::Services::new(Some(&mut storage)).unwrap();
    let mut packet = [0; 96];
    let request = modem_packet(42, b"test");
    assert_eq!(svc.first_request(&request), Err(()));
    let n = qrtr::encode_ctrl(&qrtr::CtrlMsg::Hello, 0, qrtr::NODE_BCAST, &mut packet).unwrap();
    assert_eq!(svc.first_request(&packet[..n]), Ok(None));
    let mut announced = Vec::new();
    while let Some(n) = svc.router.next_ctrl(&mut packet) {
        let (h, body) = qrtr::decode_packet(&packet[..n.unwrap()]).unwrap();
        if let qrtr::CtrlMsg::NewServer(e) = qrtr::decode_ctrl(h.pkt_type, body).unwrap() {
            announced.push(e.port);
        }
    }
    assert_eq!(announced, [64, 4096, 4096, 4096, 14]);
    for (port, kind) in [(14, services::FirstRequest::Storage), (64, services::FirstRequest::Locator),
        (4096, services::FirstRequest::Tftp)] {
        let n = qrtr::Router::new(0).encode_data(23, qrtr::LOCAL_NODE_AP, port, true, b"x", &mut packet).unwrap();
        assert_eq!(svc.first_request(&packet[..n]), Ok(Some(kind)));
        assert!(svc.router.next_ctrl(&mut packet).is_none());
    }
}

#[test]
fn panel_rejects_unknown_or_malformed_requests_and_closed_peers() {
    let mut svc = services::Services::new(None).unwrap();
    let mut packet = [0; 96];
    let n = qrtr::encode_ctrl(&qrtr::CtrlMsg::Hello, 0, qrtr::LOCAL_NODE_AP, &mut packet).unwrap();
    assert_eq!(svc.first_request(&packet[..n]), Ok(None));
    assert_eq!(svc.first_request(&modem_packet(42, b"test")), Err(()));
    let n = qrtr::Router::new(0).encode_data(23, qrtr::LOCAL_NODE_AP, 64, false, b"test", &mut packet).unwrap();
    for len in (0..n).chain([n + 1]) { assert_eq!(svc.first_request(&packet[..len]), Err(())); }
    for (at, word) in [(8, 1), (12, qrtr::PORT_CTRL), (24, qrtr::NODE_BCAST), (28, 81)] {
        let mut bad = packet;
        bad[at..at+4].copy_from_slice(&word.to_le_bytes());
        assert_eq!(svc.first_request(&bad[..n]), Err(()));
    }
    let n = qrtr::encode_ctrl(&qrtr::CtrlMsg::Bye, 0, qrtr::LOCAL_NODE_AP, &mut packet).unwrap();
    assert_eq!(svc.first_request(&packet[..n]), Err(()));
}

#[test]
fn panel_one_locator_preserves_the_transaction_and_resume_policy() {
    for confirm in [false, true] {
        let mut svc = services::Services::new(None).unwrap();
        let (mut packet, mut body, mut out) = ([0; 256], [0; 128], [0; 512]);
        let n = qrtr::encode_ctrl(&qrtr::CtrlMsg::Hello, 0, qrtr::NODE_BCAST, &mut packet).unwrap();
        assert_eq!(svc.first_request(&packet[..n]), Ok(None));
        while let Some(n) = svc.router.next_ctrl(&mut packet) { n.unwrap(); }
        let mut w = TlvWriter::new(&mut body, MsgType::Request, 5, MSG_GET_DOMAIN_LIST).unwrap();
        w.str(0x01, "tms/servreg").unwrap();
        let size = w.finish().unwrap();
        let n = qrtr::Router::new(0).encode_data(23, qrtr::LOCAL_NODE_AP, 64, confirm, &body[..size], &mut packet).unwrap();
        let mut replies = replies::Replies::EMPTY;
        assert_eq!(svc.one_locator(&packet[..n], &mut replies, &mut out), Ok(confirm));
        assert_eq!(svc.one_locator(&packet[..n], &mut replies, &mut out), Err(()));
        let (h, response) = qrtr::decode_packet(replies.front().unwrap()).unwrap();
        assert_eq!((h.src_port, h.dst_node, h.dst_port), (64, 0, 23));
        let (h, tlvs) = TlvReader::parse(response).unwrap();
        assert_eq!((h.msg_type, h.txn_id, h.msg_id), (MsgType::Response, 5, MSG_GET_DOMAIN_LIST));
        assert_eq!(tlvs.find_u16(0x10), Some(2));
        if confirm {
            let size = svc.router.next_ctrl(&mut packet).unwrap().unwrap();
            let (h, data) = qrtr::decode_packet(&packet[..size]).unwrap();
            assert!(matches!(qrtr::decode_ctrl(h.pkt_type, data), Ok(qrtr::CtrlMsg::ResumeTx { node: qrtr::LOCAL_NODE_AP, port: 64 })));
        }
        assert!(svc.router.next_ctrl(&mut packet).is_none());
    }
}

#[test]
fn panel_one_locator_rejects_other_services_and_malformed_data_without_reply() {
    struct Trap;
    impl services::ModemStorage for Trap {
        fn respond(&mut self, _: u32, _: u32, _: &[u8], _: &mut [u8]) -> Option<usize> {
            panic!("unexpected storage request");
        }
    }
    let mut storage = Trap;
    let mut svc = services::Services::new(Some(&mut storage)).unwrap();
    let (mut packet, mut body, mut out) = ([0; 128], [0; 64], [0; 512]);
    let n = qrtr::encode_ctrl(&qrtr::CtrlMsg::Hello, 0, qrtr::NODE_BCAST, &mut packet).unwrap();
    assert_eq!(svc.first_request(&packet[..n]), Ok(None));
    while let Some(n) = svc.router.next_ctrl(&mut packet) { n.unwrap(); }
    let mut replies = replies::Replies::EMPTY;
    for (port, kind, id, trailing) in [
        (14, MsgType::Request, MSG_IND_REGISTER, 0), (4096, MsgType::Request, MSG_IND_REGISTER, 0),
        (64, MsgType::Response, MSG_IND_REGISTER, 0), (64, MsgType::Request, MSG_IND_REGISTER, 1),
        (64, MsgType::Request, 0x7777, 0),
    ] {
        let size = TlvWriter::new(&mut body, kind, 1, id).unwrap().finish().unwrap() + trailing;
        let n = qrtr::Router::new(0).encode_data(23, qrtr::LOCAL_NODE_AP, port, true, &body[..size], &mut packet).unwrap();
        assert_eq!(svc.one_locator(&packet[..n], &mut replies, &mut out), Err(()));
        assert!(replies.front().is_none());
        assert!(svc.router.next_ctrl(&mut packet).is_none());
    }
}

#[test]
fn panel_after_locator_never_dispatches_or_acknowledges_the_next_data_packet() {
    struct Trap;
    impl services::ModemStorage for Trap {
        fn respond(&mut self, _: u32, _: u32, _: &[u8], _: &mut [u8]) -> Option<usize> {
            panic!("probe reached storage");
        }
    }
    let mut trap = Trap;
    let mut svc = services::Services::new(Some(&mut trap)).unwrap();
    let mut packet = [0; 256];
    let n = qrtr::encode_ctrl(&qrtr::CtrlMsg::Hello, 0, qrtr::NODE_BCAST, &mut packet).unwrap();
    assert_eq!(svc.first_request(&packet[..n]), Ok(None));
    assert_eq!(svc.after_locator(&packet[..n], false), Err(()));
    while let Some(n) = svc.router.next_ctrl(&mut packet) { n.unwrap(); }
    for (port, expected) in [(14, services::FirstRequest::Storage), (64, services::FirstRequest::Locator),
        (4096, services::FirstRequest::Tftp)] {
        let n = qrtr::Router::new(0).encode_data(23, qrtr::LOCAL_NODE_AP, port, true, b"next", &mut packet).unwrap();
        assert_eq!(svc.after_locator(&packet[..n], true), Err(()));
        assert_eq!(svc.after_locator(&packet[..n - 1], false), Err(()));
        for (at, word) in [(8, 1u32), (12, 0), (12, qrtr::PORT_CTRL), (16, 2), (24, qrtr::NODE_BCAST), (28, 23)] {
            let mut bad = packet;
            bad[at..at + 4].copy_from_slice(&word.to_le_bytes());
            assert_eq!(svc.after_locator(&bad[..n], false), Err(()));
        }
        assert_eq!(svc.after_locator(&packet[..n], false), Ok(Some(expected)));
        assert!(svc.router.next_ctrl(&mut packet).is_none());
    }
}

#[test]
fn panel_storage_timing_reads_an_exact_request_header_without_responding() {
    struct Trap;
    impl services::ModemStorage for Trap {
        fn respond(&mut self, _: u32, _: u32, _: &[u8], _: &mut [u8]) -> Option<usize> {
            panic!("timing probe dispatched storage");
        }
    }
    let mut trap = Trap;
    let mut svc = services::Services::new(Some(&mut trap)).unwrap();
    let mut packet = [0; 256];
    let n = qrtr::encode_ctrl(&qrtr::CtrlMsg::Hello, 0, qrtr::NODE_BCAST, &mut packet).unwrap();
    assert_eq!(svc.first_request(&packet[..n]), Ok(None));
    while let Some(n) = svc.router.next_ctrl(&mut packet) { n.unwrap(); }
    for (port, kind, extra) in [(14, MsgType::Request, 0), (14, MsgType::Response, 0),
        (14, MsgType::Request, 1), (64, MsgType::Request, 0), (4096, MsgType::Request, 0)] {
        let mut body = [0; 64];
        let size = TlvWriter::new(&mut body, kind, 3, 1).unwrap().finish().unwrap() + extra;
        let n = qrtr::Router::new(0).encode_data(23, qrtr::LOCAL_NODE_AP, port, true, &body[..size], &mut packet).unwrap();
        assert_eq!(svc.storage_envelope(&packet[..n], true), Err(()));
        let expected = if port == 14 && kind == MsgType::Request && extra == 0 { Ok(Some(1)) } else { Err(()) };
        assert_eq!(svc.storage_envelope(&packet[..n], false), expected);
        assert!(svc.router.next_ctrl(&mut packet).is_none());
    }
}

#[test]
fn panel_storage_open_returns_exactly_one_ram_handle_and_never_moves_data() {
    use rmtfs::BYTES;
    for (path, handle) in [(b"/boot/modem_fs1", 1), (b"/boot/modem_fs2", 2)] {
        let snapshot = vec![0x32; 2 * BYTES];
        let mut scratch = vec![0; 2 * BYTES];
        let window = std::rc::Rc::new(std::cell::RefCell::new(vec![0; BYTES]));
        let mut fs = rmtfs::Storage::jr510_mpss(&snapshot, &mut scratch, SharedWindow(window.clone())).unwrap();
        let mut svc = services::Services::new(Some(&mut fs)).unwrap();
        let mut q = replies::Replies::EMPTY;
        assert!(storage_hello(&mut svc, &mut q));
        let mut packet = [0; 128];
        let data = request(1, &[(1, path)]);
        let n = qrtr::Router::new(0).encode_data(23, qrtr::LOCAL_NODE_AP, 14, true, &data, &mut packet).unwrap();
        let wire = &packet[..n];
        assert_eq!(svc.one_storage_open(wire, false, &mut q), Ok(true));
        let (hdr, data) = qrtr::decode_packet(q.front().unwrap()).unwrap();
        assert_eq!((hdr.src_port, hdr.dst_node, hdr.dst_port), (14, 0, 23));
        let (r, result) = TlvReader::parse(data).unwrap();
        assert_eq!((r.msg_type, r.txn_id, r.msg_id), (MsgType::Response, 42, 1));
        assert_eq!(result.find_result(), Some(QmiResult::SUCCESS));
        assert_eq!(result.find_u32(16), Some(handle));
        q.sent();
        assert!(q.front().is_none());
        let n = svc.router.next_ctrl(&mut packet).unwrap().unwrap();
        assert_eq!(qrtr::decode_packet(&packet[..n]).unwrap().0.pkt_type, qrtr::PKT_RESUME_TX);
        for msg in [request(1, &[(1, b"/boot/modem_fs2")]), request(4, &[]), io(1, 0, &[[0, 0, 1]])] {
            assert_eq!(svc.one_storage_open(&modem_packet(24, &msg), false, &mut q), Err(()));
        }
        assert!(window.borrow().iter().all(|&x| x == 0));
        assert!(q.front().is_none() && svc.router.next_ctrl(&mut packet).is_none());
    }
}

#[test]
fn panel_storage_open_refuses_unexpected_fields_busy_or_non_open_before_dispatch() {
    struct Trap;
    impl services::ModemStorage for Trap {
        fn respond(&mut self, _: u32, _: u32, _: &[u8], _: &mut [u8]) -> Option<usize> {
            panic!("invalid OPEN reached RAM storage");
        }
    }
    let mut trap = Trap;
    let mut svc = services::Services::new(Some(&mut trap)).unwrap();
    let mut q = replies::Replies::EMPTY;
    assert!(storage_hello(&mut svc, &mut q));
    let path = b"/boot/modem_fs1";
    let open = request(1, &[(1, path)]);
    for bad in [request(1, &[]), request(1, &[(1, b"/boot/modem_fs3")]), request(1, &[(2, path)]),
        request(1, &[(1, path), (1, path)]), request(2, &[(1, path)]), request(4, &[(1, path)]),
        io(1, 0, &[[0, 0, 1]]), [open.clone(), vec![0]].concat()] {
        assert_eq!(svc.one_storage_open(&modem_packet(23, &bad), false, &mut q), Err(()));
    }
    assert_eq!(svc.one_storage_open(&modem_packet(0, &open), false, &mut q), Err(()));
    assert_eq!(svc.one_storage_open(&modem_packet(23, &open), true, &mut q), Err(()));
    assert!(q.front().is_none());
    q.push(64, 0, 23, &[7]).unwrap();
    assert_eq!(svc.one_storage_open(&modem_packet(23, &open), false, &mut q), Err(()));
}

#[test]
fn panel_after_open_classifies_one_request_without_dispatch_or_resume() {
    use services::NextRequest::*;
    struct Once(bool);
    impl services::ModemStorage for Once {
        fn respond(&mut self, node: u32, port: u32, data: &[u8], out: &mut [u8]) -> Option<usize> {
            assert_eq!((node, port, self.0), (0, 23, false));
            self.0 = true;
            assert_eq!(data, request(1, &[(1, b"/boot/modem_fs1")]));
            let mut w = TlvWriter::new(out, MsgType::Response, 42, 1).unwrap();
            w.result(QmiResult::SUCCESS).unwrap().u32(16, 1).unwrap();
            w.finish().ok()
        }
    }
    for (port, id, expected) in [(14, 1, Open), (14, 2, Close), (14, 3, Io), (14, 4, Allocate),
                                 (14, 99, OtherStorage), (4096, 1, Tftp), (64, 1, Locator)] {
        let mut once = Once(false);
        let mut svc = services::Services::new(Some(&mut once)).unwrap();
        let mut q = replies::Replies::EMPTY;
        assert!(storage_hello(&mut svc, &mut q));
        let mut wire = [0; 128];
        let len = qrtr::Router::new(0).encode_data(25, qrtr::LOCAL_NODE_AP, port, true, &request(id, &[]), &mut wire).unwrap();
        let packet = &wire[..len];
        assert_eq!(svc.after_open(packet, false, &q), Err(()));
        let open = modem_packet(23, &request(1, &[(1, b"/boot/modem_fs1")]));
        assert_eq!(svc.one_storage_open(&open, false, &mut q), Ok(true));
        assert_eq!(svc.after_open(packet, false, &q), Err(()));
        q.sent();
        assert_eq!(svc.after_open(packet, true, &q), Err(()));
        assert_eq!(svc.after_open(packet, false, &q), Ok(Some(expected)));
        assert_eq!(svc.after_open(packet, false, &q), Err(()));
        assert!(q.front().is_none() && svc.router.next_ctrl(&mut wire).is_none());
    }
}

fn trace_reply(port: u32, payload: &[u8]) -> Vec<u8> {
    let mut q = replies::Replies::EMPTY;
    q.push(port, 0, 23, payload).unwrap();
    q.front().unwrap().to_vec()
}

fn trace_result(method: u16, result: QmiResult) -> Vec<u8> {
    let mut data = [0; 32];
    let mut w = TlvWriter::new(&mut data, MsgType::Response, 88, method).unwrap();
    w.result(result).unwrap();
    let size = w.finish().unwrap();
    data[..size].to_vec()
}

#[test]
fn discovery_trace_records_local_submissions_without_releasing_the_queue() {
    let mut trace = services::DiscoveryTrace::default();
    let mut q = replies::Replies::EMPTY;
    let mut svc = services::Services::new(None).unwrap();
    assert!(!storage_hello(&mut svc, &mut q));
    let mut msg = modem_packet(72, &request(MSG_GET_DOMAIN_LIST, &[(1, b"wlan/fw")]));
    msg[28..32].copy_from_slice(&servloc::DEFAULT_PORT.to_le_bytes());
    let mut out = [0; 512];
    svc.one_locator(&msg, &mut q, &mut out).unwrap();
    let first = q.front().unwrap().to_vec();
    trace.submitted(q.front().unwrap());
    assert_eq!(q.front(), Some(first.as_slice()));
    for method in 1..=4 {
        trace.submitted(&trace_reply(14, &trace_result(method, QmiResult::SUCCESS)));
    }
    for packet in [b"\0\x06tsize\x001\0".as_slice(), b"\0\x03\0\x01private", b"\0\x03\0\x02", b"\0\x04\0\x01"] {
        trace.submitted(&trace_reply(0x4002, packet));
    }
    trace.submitted(&trace_reply(4096, b"\0\x05\0\x02private\0"));
    trace.submitted(&trace_reply(14, &trace_result(1, QmiResult::failure(ERR_MALFORMED_MSG))));
    assert_eq!(trace.to_string(), "runs=LOCIAFDRE L1 O1 C1 I1 A1 F1 D2 R1 E2 partial=false");
}

#[test]
fn discovery_trace_marks_unknown_or_malformed_replies_without_counting_them() {
    let mut trace = services::DiscoveryTrace::default();
    let mut extra = trace_result(1, QmiResult::SUCCESS);
    extra.push(0);
    let mut trailing = trace_reply(14, &trace_result(1, QmiResult::SUCCESS));
    trailing.extend_from_slice(&[0; 4]);
    for packet in [vec![], trailing, modem_packet(55, &request(1, &[])),
        trace_reply(14, &extra), trace_reply(14, &request(1, &[])),
        trace_reply(14, &trace_result(42, QmiResult::SUCCESS)), trace_reply(64, &trace_result(1, QmiResult::SUCCESS)),
        trace_reply(0x4001, &[0, 4, 0]), trace_reply(0x4001, &[0, 5, 1, 2, 3]),
        trace_reply(4096, &[0, 3, 0, 1]), trace_reply(0x4002, &[0, 6, 0, 0])] {
        trace.submitted(&packet);
    }
    assert_eq!(trace.to_string(), "runs= L0 O0 C0 I0 A0 F0 D0 R0 E0 partial=true");
}

#[test]
fn discovery_trace_keeps_a_fixed_prefix_and_saturates_counts() {
    let mut trace = services::DiscoveryTrace::default();
    let read = trace_reply(0x4002, &[0, 3, 0, 1]);
    let ack = trace_reply(0x4003, &[0, 4, 0, 2]);
    for _ in 0..16 {
        trace.submitted(&read);
        trace.submitted(&ack);
    }
    let prefix = format!("runs={} L0 O0 C0 I0 A0 F0 ", "DR".repeat(16));
    assert_eq!(trace.to_string(), prefix.clone() + "D16 R16 E0 partial=false");
    trace.submitted(&read);
    assert_eq!(trace.to_string(), prefix + "D17 R16 E0 partial=true");
    let mut trace = services::DiscoveryTrace::default();
    for _ in 0..=u16::MAX { trace.submitted(&read); }
    assert_eq!(trace.to_string(), "runs=D L0 O0 C0 I0 A0 F0 D65535 R0 E0 partial=true");
}

#[test]
fn panel_before_tftp_observes_only_the_first_file_envelope_without_resume() {
    struct Trap;
    impl services::ModemStorage for Trap {
        fn respond(&mut self, _: u32, _: u32, _: &[u8], _: &mut [u8]) -> Option<usize> { panic!() }
    }
    let mut trap = Trap;
    let mut svc = services::Services::new(Some(&mut trap)).unwrap();
    let mut q = replies::Replies::EMPTY;
    let mut packet = [0; 256];
    let mut req = build_rrq("sample", "OcTeT", &[("blksize", "512")]);
    let router = qrtr::Router::new(0);
    let n = router.encode_data(23, qrtr::LOCAL_NODE_AP, 4096, true, &req, &mut packet).unwrap();
    assert_eq!(svc.before_tftp(&packet[..n]), Err(()));
    assert!(storage_hello(&mut svc, &mut q));
    for port in [64, 14, 4096] {
        for op in [OP_RRQ, OP_WRQ] {
            req[..2].copy_from_slice(&op.to_be_bytes());
            let n = router.encode_data(23, qrtr::LOCAL_NODE_AP, port, true, &req, &mut packet).unwrap();
            assert_eq!(svc.before_tftp(&packet[..n]), Ok(port == 4096));
            assert_eq!(svc.before_tftp(&packet[..qrtr::HEADER_SIZE + req.len()]), Ok(port == 4096));
        }
    }
    assert!(svc.router.next_ctrl(&mut packet).is_none());
    assert!(q.front().is_none());
}

#[test]
fn panel_before_tftp_rejects_bad_routing_and_incomplete_requests() {
    let mut svc = services::Services::new(None).unwrap();
    let mut q = replies::Replies::EMPTY;
    let mut packet = [0; 256];
    let n = qrtr::encode_ctrl(&qrtr::CtrlMsg::Hello, 0, qrtr::NODE_BCAST, &mut packet).unwrap();
    assert_eq!(svc.before_tftp(&packet[..n]), Ok(false));
    assert_eq!(svc.router.remote_node(), None);
    assert!(!storage_hello(&mut svc, &mut q));
    let router = qrtr::Router::new(0);
    let req = build_rrq("x", "octet", &[]);
    let n = router.encode_data(23, qrtr::LOCAL_NODE_AP, 4096, false, &req, &mut packet).unwrap();
    assert_eq!(svc.before_tftp(&packet[..n]), Ok(true));
    for (at, word) in [(0, 3u32), (8, 1), (12, 0), (12, qrtr::PORT_CTRL), (16, 2),
        (24, qrtr::NODE_BCAST), (28, 14), (28, 23)] {
        let mut bad = packet;
        bad[at..at+4].copy_from_slice(&word.to_le_bytes());
        assert_eq!(svc.before_tftp(&bad[..n]), Err(()));
    }
    assert_eq!(svc.before_tftp(&packet[..n+1]), Err(()));
    for end in 0..qrtr::HEADER_SIZE + req.len() {
        assert_eq!(svc.before_tftp(&packet[..end]), Err(()));
    }
    for body in [b"".as_slice(), b"\0", b"\0\x03x\0octet\0", b"\0\x01\0octet\0",
        b"\0\x01x\0text\0", b"\0\x01x\0octet", b"\0\x01x\0octet\0opt\0"] {
        let n = router.encode_data(23, qrtr::LOCAL_NODE_AP, 4096, true, body, &mut packet).unwrap();
        assert_eq!(svc.before_tftp(&packet[..n]), Err(()));
    }
    assert!(svc.router.next_ctrl(&mut packet).is_none());
}

#[test]
fn panel_io_stop_preserves_prior_replies_and_never_queues_resume() {
    struct Trap;
    impl services::ModemStorage for Trap {
        fn respond(&mut self, _: u32, _: u32, _: &[u8], _: &mut [u8]) -> Option<usize> { panic!() }
    }
    let mut trap = Trap;
    let mut svc = services::Services::new(Some(&mut trap)).unwrap();
    let mut q = replies::Replies::EMPTY;
    let mut packet = [0; 256];
    let router = qrtr::Router::new(0);
    let req = io(1, 0, &[[0, BASE, 1]]);
    assert_eq!(svc.before_io(&modem_packet(42, &req)), Err(()));
    assert!(storage_hello(&mut svc, &mut q));
    q.push(14, 0, 42, b"earlier").unwrap();
    let old = q.front().unwrap().to_vec();
    for id in [1, 2, 4] {
        assert_eq!(svc.before_io(&modem_packet(42, &request(id, &[]))), Ok(false));
    }
    let n = router.encode_data(42, qrtr::LOCAL_NODE_AP, 64, true, b"locator", &mut packet).unwrap();
    assert_eq!(svc.before_io(&packet[..n]), Ok(false));
    for dir in [0, 1] {
        let msg = io(1, dir, &[[0, BASE, 1]]);
        let n = router.encode_data(42, qrtr::LOCAL_NODE_AP, 14, true, &msg, &mut packet).unwrap();
        assert_eq!(svc.before_io(&packet[..n]), Ok(true));
        assert_eq!(svc.before_io(&packet[..n-4]), Err(()));
        assert!(svc.router.next_ctrl(&mut packet).is_none());
        assert_eq!(q.front(), Some(old.as_slice()));
    }
}

#[test]
fn panel_io_stop_rejects_other_endpoints_early_files_and_bad_envelopes() {
    struct Trap;
    impl services::ModemStorage for Trap {
        fn respond(&mut self, _: u32, _: u32, _: &[u8], _: &mut [u8]) -> Option<usize> { panic!() }
    }
    let mut trap = Trap;
    let mut svc = services::Services::new(Some(&mut trap)).unwrap();
    let mut q = replies::Replies::EMPTY;
    assert!(storage_hello(&mut svc, &mut q));
    let mut packet = [0; 256];
    let n = qrtr::Router::new(0).encode_data(42, qrtr::LOCAL_NODE_AP, 4096, true,
        &build_rrq("sample", "octet", &[]), &mut packet).unwrap();
    assert_eq!(svc.before_io(&packet[..n]), Err(()));
    let mut trailing = request(3, &[]);
    trailing.push(0);
    let mut wrong = request(3, &[]);
    wrong[0] = MsgType::Response as u8;
    for body in [vec![], vec![1,2], request(5, &[]), trailing, wrong] {
        assert_eq!(svc.before_io(&modem_packet(42, &body)), Err(()));
    }
    let mut msg = modem_packet(42, &request(3, &[]));
    msg[8] = 1;
    assert_eq!(svc.before_io(&msg), Err(()));
    let mut absent = services::Services::new(None).unwrap();
    assert!(!storage_hello(&mut absent, &mut q));
    assert_eq!(absent.before_io(&modem_packet(42, &request(3, &[]))), Err(()));
    assert!(q.front().is_none());
}

#[test]
fn panel_one_io_consumes_ram_responder_and_only_queues_one_success() {
    use rmtfs::BYTES;
    for dir in [0, 1] {
        let snapshot = vec![0x53; 2 * BYTES];
        let mut scratch = vec![0; 2 * BYTES];
        let window = std::rc::Rc::new(std::cell::RefCell::new(vec![0x71; BYTES]));
        let mut fs = prepared(&snapshot, &mut scratch, SharedWindow(window.clone()));
        let mut svc = services::Services::new(Some(&mut fs)).unwrap();
        let mut trial = services::PanelIo::new(1);
        let mut q = replies::Replies::EMPTY;
        assert!(storage_hello(&mut svc, &mut q));
        let msg = io(1, dir, &[[0, BASE, 1]]);
        let mut buf = [0; 192];
        let n = qrtr::Router::new(0).encode_data(55, qrtr::LOCAL_NODE_AP, 14, true, &msg, &mut buf).unwrap();
        let wire = &buf[..n];
        assert_eq!(svc.panel_io(&mut trial, wire, true, &mut q), Err(()));
        q.push(64, 0, 77, b"prior").unwrap();
        let old = q.front().unwrap().to_vec();
        assert_eq!(svc.panel_io(&mut trial, wire, false, &mut q), Err(()));
        assert_eq!(q.front(), Some(old.as_slice()));
        q.sent();
        assert_eq!(window.borrow()[0], 0x71);
        let mut ctrl = [0; 96];
        assert!(svc.router.next_ctrl(&mut ctrl).is_none());
        assert_eq!(svc.panel_io(&mut trial, wire, false, &mut q), Ok(dir == 1));
        let (h, data) = qrtr::decode_packet(q.front().unwrap()).unwrap();
        assert_eq!((h.src_port, h.dst_node, h.dst_port), (14, 0, 55));
        let (ack, result) = TlvReader::parse(data).unwrap();
        assert_eq!((ack.msg_type, ack.txn_id, ack.msg_id), (MsgType::Response, 42, 3));
        assert_eq!(result.find_result(), Some(QmiResult::SUCCESS));
        assert!(svc.router.next_ctrl(&mut ctrl).unwrap().is_ok());
        q.sent();
        assert_eq!(trial.result(), None);
        trial.submitted();
        assert_eq!(trial.result(), Some(dir));
        assert_eq!(svc.panel_io(&mut trial, wire, false, &mut q), Err(()));
        assert_eq!(svc.receive(&modem_packet(55, &io(1, 0, &[[1, BASE, 1]])), &mut q), Ok(None));
        assert!(q.front().is_none());
        assert_eq!(window.borrow()[0], if dir == 1 { 0x71 } else { 0x53 });
        assert_eq!(window.borrow()[512], 0x71);
        if dir == 1 {
            window.borrow_mut()[0] = 0;
            assert!(handle(&mut fs, &io(1, 0, &[[0, BASE, 1]])).0);
            assert_eq!(window.borrow()[0], 0x71);
        }
    }
}

#[test]
fn panel_one_io_refuses_unsuccessful_or_unrelated_replies() {
    struct Bad(Vec<u8>);
    impl services::ModemStorage for Bad {
        fn respond(&mut self, _: u32, _: u32, _: &[u8], out: &mut [u8]) -> Option<usize> {
            out[..self.0.len()].copy_from_slice(&self.0);
            Some(self.0.len())
        }
    }
    for (method, txn, result) in [(3, 88, QmiResult::SUCCESS), (1, 42, QmiResult::SUCCESS),
                                  (3, 42, QmiResult::failure(3))] {
        let mut reply = trace_result(method, result);
        reply[1] = txn;
        let mut bad = Bad(reply);
        let mut svc = services::Services::new(Some(&mut bad)).unwrap();
        let mut trial = services::PanelIo::new(1);
        let mut q = replies::Replies::EMPTY;
        assert!(storage_hello(&mut svc, &mut q));
        for msg in [request(4, &[]), io(1, 2, &[[0, BASE, 1]]), io(1, 0, &[[0, BASE, 1]])] {
            assert_eq!(svc.panel_io(&mut trial, &modem_packet(55, &msg), false, &mut q), Err(()));
            assert!(q.front().is_none());
        }
    }
}

#[test]
fn panel_io_stops_at_each_limit_and_tracks_only_submitted_directions() {
    use rmtfs::BYTES;
    for limit in 1..=5 {
        let snapshot = vec![0x53; 2 * BYTES];
        let mut scratch = vec![0; 2 * BYTES];
        let window = std::rc::Rc::new(std::cell::RefCell::new(vec![0x71; BYTES]));
        let mut fs = prepared(&snapshot, &mut scratch, SharedWindow(window.clone()));
        let mut svc = services::Services::new(Some(&mut fs)).unwrap();
        let mut q = replies::Replies::EMPTY;
        assert!(storage_hello(&mut svc, &mut q));
        let mut trial = services::PanelIo::new(limit);
        let mut mask = 0;
        for i in 0..limit {
            let dir = i % 2;
            let packet = modem_packet(55, &io(1, dir, &[[i as u32, BASE, 1]]));
            assert_eq!(svc.panel_io(&mut trial, &packet, false, &mut q), Ok(dir != 0));
            assert!(q.front().is_some());
            assert!(trial.pending());
            q.sent();
            assert_eq!(svc.panel_io(&mut trial, &packet, false, &mut q), Err(()));
            assert_eq!(trial.result(), None);
            trial.submitted();
            trial.submitted();
            mask |= dir << i;
            assert!(!trial.pending());
            assert_eq!(trial.result(), (i + 1 == limit).then_some(mask));
        }
        window.borrow_mut().fill(0x11);
        let extra = modem_packet(55, &io(1, 0, &[[0, BASE, 1]]));
        assert_eq!(svc.panel_io(&mut trial, &extra, false, &mut q), Err(()));
        assert_eq!(svc.receive(&extra, &mut q), Ok(None));
        assert!(q.front().is_none());
        assert_eq!(window.borrow()[0], 0x11);
    }
}

#[test]
fn panel_io_rejects_out_of_range_limits_before_touching_the_window() {
    use rmtfs::BYTES;
    let snapshot = vec![0x52; 2 * BYTES];
    let mut scratch = vec![0; 2 * BYTES];
    let window = std::rc::Rc::new(std::cell::RefCell::new(vec![0x77; BYTES]));
    let mut fs = prepared(&snapshot, &mut scratch, SharedWindow(window.clone()));
    let mut svc = services::Services::new(Some(&mut fs)).unwrap();
    let mut q = replies::Replies::EMPTY;
    assert!(storage_hello(&mut svc, &mut q));
    for n in [0, 6, 255] {
        let mut trial = services::PanelIo::new(n);
        let msg = modem_packet(55, &io(1, 0, &[[0, BASE, 1]]));
        assert_eq!(svc.panel_io(&mut trial, &msg, false, &mut q), Err(()));
        trial.submitted();
        assert_eq!(trial.result(), None);
        assert!(!trial.pending());
        assert!(q.front().is_none());
        assert_eq!(window.borrow()[0], 0x77);
    }
}
