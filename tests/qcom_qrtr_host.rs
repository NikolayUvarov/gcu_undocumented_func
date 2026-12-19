//! Host tests for qcom_ipc's QRTR v1 router/Name Service and QMI TLV codec (100005-MOB-0045, shared with 100005-MOB-0047).
//! Host models only; nothing here has run on the phone (MC-12.1, MC-12.2).
#![allow(dead_code)]

#[path = "../qcom_ipc/src/shm.rs"]
mod shm;
#[path = "../qcom_ipc/src/qrtr.rs"]
mod qrtr;
#[path = "../qcom_ipc/src/qmi.rs"]
mod qmi;

use qmi::{MsgType, QmiResult, SubReader, TlvReader, TlvWriter, TxnAlloc, ERR_INVALID_ARG, ERR_MALFORMED_MSG};
use qrtr::{
    decode_ctrl, decode_packet, encode_ctrl, encode_instance, encode_packet, CtrlMsg, Header,
    Router, RxEvent, ServiceEntry, LOCAL_NODE_AP, NODE_BCAST, PKT_DATA, PORT_CTRL, VERSION_1,
};

#[test]
fn qrtr_name_service_hello_lookup_confirm_rx_and_bye() {
    let mut router = Router::new(LOCAL_NODE_AP);
    // Register local AP servers (servloc, tftp, rmtfs).
    let srv_loc = router.register_server(0x40, encode_instance(1, 1), 0x40).unwrap();
    let srv_tftp = router.register_server(4096, encode_instance(1, 0), 4096).unwrap();
    let srv_rmtfs = router.register_server(14, encode_instance(1, 0), 5000).unwrap();

    // Modem (node 0) sends HELLO.
    let mut pkt = [0u8; 256];
    let n = encode_ctrl(&CtrlMsg::Hello, 0, NODE_BCAST, &mut pkt).unwrap();
    assert_eq!(router.on_rx(&pkt[..n]).unwrap(), RxEvent::Control(CtrlMsg::Hello));
    assert_eq!(router.remote_node(), Some(0));

    // AP queues HELLO + NEW_SERVER for all 3 local servers.
    let mut announced = Vec::new();
    while let Some(res) = router.next_ctrl(&mut pkt) {
        let len = res.unwrap();
        let (hdr, body) = decode_packet(&pkt[..len]).unwrap();
        assert_eq!((hdr.src_node, hdr.dst_node, hdr.dst_port), (LOCAL_NODE_AP, 0, PORT_CTRL));
        announced.push(decode_ctrl(hdr.pkt_type, body).unwrap());
    }
    assert_eq!(
        announced,
        vec![
            CtrlMsg::Hello,
            CtrlMsg::NewServer(srv_loc),
            CtrlMsg::NewServer(srv_tftp),
            CtrlMsg::NewServer(srv_rmtfs),
        ]
    );

    // Modem announces WLFW (0x45, v1, i0) and DMS (0x02, v1, i0).
    let wlfw = ServiceEntry { service: 0x45, instance: encode_instance(1, 0), node: 0, port: 12 };
    let dms = ServiceEntry { service: 0x02, instance: encode_instance(1, 0), node: 0, port: 15 };
    for entry in [wlfw, dms] {
        let n = encode_ctrl(&CtrlMsg::NewServer(entry), 0, LOCAL_NODE_AP, &mut pkt).unwrap();
        assert_eq!(router.on_rx(&pkt[..n]).unwrap(), RxEvent::Control(CtrlMsg::NewServer(entry)));
    }
    assert_eq!(router.lookup(0x45, Some(1), Some(0)), Some(wlfw));
    assert_eq!(router.find_service(0x02), Some(dms));
    assert_eq!(router.lookup(0x45, Some(2), None), None);

    // Modem sends NEW_LOOKUP for service 14 (rmtfs) -> router replays NEW_SERVER(rmtfs).
    let lk = CtrlMsg::NewLookup { service: 14, instance: 0, node: 0, port: 77 };
    let n = encode_ctrl(&lk, 0, LOCAL_NODE_AP, &mut pkt).unwrap();
    assert_eq!(router.on_rx(&pkt[..n]).unwrap(), RxEvent::Control(lk));
    let len = router.next_ctrl(&mut pkt).unwrap().unwrap();
    let (h, b) = decode_packet(&pkt[..len]).unwrap();
    assert_eq!(decode_ctrl(h.pkt_type, b).unwrap(), CtrlMsg::NewServer(srv_rmtfs));
    assert!(router.next_ctrl(&mut pkt).is_none());

    // DATA packet with confirm_rx=1 dispatches payload AND queues RESUME_TX back to sender.
    let data_hdr = Header {
        version: VERSION_1,
        pkt_type: PKT_DATA,
        src_node: 0,
        src_port: 12,
        confirm_rx: 1,
        size: 5,
        dst_node: LOCAL_NODE_AP,
        dst_port: 0x4001,
    };
    let n = encode_packet(&data_hdr, b"hello", &mut pkt).unwrap();
    assert_eq!(n, 32 + 8); // padded to 4-byte boundary (5 -> 8)
    assert_eq!(
        router.on_rx(&pkt[..n]).unwrap(),
        RxEvent::Data { src_node: 0, src_port: 12, dst_node: LOCAL_NODE_AP, dst_port: 0x4001, payload: b"hello" }
    );
    let rlen = router.next_ctrl(&mut pkt).unwrap().unwrap();
    let (rh, rb) = decode_packet(&pkt[..rlen]).unwrap();
    assert_eq!(rh.dst_node, 0); // sent back to the peer that set confirm_rx=1
    // RESUME_TX body names the local destination (node, port) whose RX queue drained.
    assert_eq!(decode_ctrl(rh.pkt_type, rb).unwrap(), CtrlMsg::ResumeTx { node: LOCAL_NODE_AP, port: 0x4001 });

    // Modem BYE clears remote servers.
    let n = encode_ctrl(&CtrlMsg::Bye, 0, NODE_BCAST, &mut pkt).unwrap();
    assert_eq!(router.on_rx(&pkt[..n]).unwrap(), RxEvent::Control(CtrlMsg::Bye));
    assert_eq!(router.find_service(0x45), None);
    assert_eq!(router.remote_node(), None);

    // Ephemeral ports never collide with registered server ports.
    let p1 = router.alloc_port();
    let p2 = router.alloc_port();
    assert_ne!(p1, p2);
    assert!(p1 >= 0x4000 && p2 >= 0x4000);
}

#[test]
fn qmi_tlv_roundtrip_composite_and_validation() {
    let mut txns = TxnAlloc::new();
    assert_eq!(txns.next(), 1);
    assert_eq!(txns.next(), 2);
    // Wraparound skips 0: 1, 2, then 65532 more (3..=65534), then 65535, then 1.
    for _ in 0..65532 { let _ = txns.next(); }
    assert_eq!(txns.next(), 65535);
    assert_eq!(txns.next(), 1);

    // Encode a composite QMI response with result, scalar fields, nested iovec array (rmtfs style), and PDU (WMS style).
    let mut buf = [0u8; 256];
    let mut w = TlvWriter::new(&mut buf, MsgType::Response, 42, 0x0021).unwrap();
    w.result(QmiResult::SUCCESS).unwrap()
        .u32(0x10, 0x1234_5678).unwrap()
        .bool(0x11, true).unwrap()
        .str(0x12, "wlan/fw").unwrap()
        .write_tlv(0x13, |sub| {
            // 2 iovecs: (sector_addr, phys_off, num_sector)
            sub.u8(2)?;
            sub.u32(0)?; sub.u32(0x1000)?; sub.u32(4)?;
            sub.u32(4)?; sub.u32(0x2000)?; sub.u32(8)?;
            Ok(())
        }).unwrap()
        .write_tlv(0x14, |sub| {
            sub.u8(6)?; // GSM/UMTS format
            sub.str_u16("hello sms pdu")?;
            Ok(())
        }).unwrap();
    let len = w.finish().unwrap();

    let (hdr, reader) = TlvReader::parse(&buf[..len]).unwrap();
    assert_eq!(hdr.msg_type, MsgType::Response);
    assert_eq!((hdr.txn_id, hdr.msg_id), (42, 0x0021));
    assert_eq!(reader.find_result(), Some(QmiResult::SUCCESS));
    assert_eq!(reader.find_u32(0x10), Some(0x1234_5678));
    assert_eq!(reader.find_bool(0x11), Some(true));
    assert_eq!(reader.find_str(0x12), Some("wlan/fw"));

    let mut iov = SubReader::new(reader.find(0x13).unwrap());
    assert_eq!(iov.u8().unwrap(), 2);
    assert_eq!((iov.u32().unwrap(), iov.u32().unwrap(), iov.u32().unwrap()), (0, 0x1000, 4));
    assert_eq!((iov.u32().unwrap(), iov.u32().unwrap(), iov.u32().unwrap()), (4, 0x2000, 8));
    assert!(iov.is_empty());

    let mut pdu = SubReader::new(reader.find(0x14).unwrap());
    assert_eq!(pdu.u8().unwrap(), 6);
    assert_eq!(pdu.str_u16().unwrap(), "hello sms pdu");

    // Error result encoding and malformed/truncated packet rejection.
    let mut ebuf = [0u8; 32];
    let mut ew = TlvWriter::new(&mut ebuf, MsgType::Response, 7, 0x0024).unwrap();
    ew.result(QmiResult::failure(ERR_INVALID_ARG)).unwrap();
    let elen = ew.finish().unwrap();
    let (_, er) = TlvReader::parse(&ebuf[..elen]).unwrap();
    let res = er.find_result().unwrap();
    assert!(!res.is_ok() && res.error == ERR_INVALID_ARG);

    // Truncated TLV rejected.
    let bad_tlv = [0x00, 1, 0, 0x21, 0, 5, 0, 0x01, 10, 0, 0xAA, 0xBB];
    assert_eq!(TlvReader::parse(&bad_tlv).err(), Some(qmi::Error::MalformedTlv));
    assert_eq!(ERR_MALFORMED_MSG, 1);
}
