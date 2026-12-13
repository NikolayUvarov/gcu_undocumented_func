//! Host tests for the 3GPP TS 23.040 / TS 23.038 SMS PDU codec (100005-MOB-0047).
extern crate alloc;

#[path = "../telephony/src/pdu.rs"]
mod pdu;

use pdu::{
    decode_deliver, decode_scts, decode_submit, decode_ucs2, encode_submit, encode_ucs2,
    gsm7_septets_to_text, is_gsm7, pack_gsm7, text_to_gsm7_septets, unpack_gsm7, Coding,
    ConcatInfo, MultipartAssembler, PduError,
};

fn from_hex(s: &str) -> Vec<u8> {
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    assert_eq!(clean.len() % 2, 0);
    clean
        .chunks_exact(2)
        .map(|c| {
            let s = core::str::from_utf8(c).unwrap();
            u8::from_str_radix(s, 16).unwrap()
        })
        .collect()
}

/// Builds a synthetic SMS-DELIVER PDU (with SMSC prefix) for testing incoming SMS decoding.
fn make_deliver_pdu(
    smsc: &[u8],
    sender_tp: &[u8],
    dcs: u8,
    udhi: bool,
    udl: u8,
    ud: &[u8],
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(smsc);
    out.push(if udhi { 0x44 } else { 0x04 }); // MTI=SMS-DELIVER, MMS=1, optional UDHI
    out.extend_from_slice(sender_tp);
    out.push(0x00); // TP-PID
    out.push(dcs);
    // TP-SCTS: 2026-12-13 18:30:45 +03:00 (12 quarters = 0x21 swapped BCD)
    out.extend_from_slice(&[0x62, 0x21, 0x31, 0x81, 0x03, 0x54, 0x21]);
    out.push(udl);
    out.extend_from_slice(ud);
    out
}

#[test]
fn gsm7_standard_vector_hellohello() {
    // 3GPP TS 23.038 classic "hellohello" vector -> E8 32 9B FD 46 97 D9 EC 37
    let septets = text_to_gsm7_septets("hellohello").unwrap();
    let packed = pack_gsm7(&septets, 0);
    assert_eq!(packed, from_hex("E8329BFD4697D9EC37"));
    let unpacked = unpack_gsm7(&packed, 0, septets.len()).unwrap();
    assert_eq!(gsm7_septets_to_text(&unpacked), "hellohello");
}

#[test]
fn gsm7_extension_table_roundtrip() {
    let msg = "Price: 10€ [ok] {yes} ^~|\\ @£$¥";
    assert!(is_gsm7(msg));
    let septets = text_to_gsm7_septets(msg).unwrap();
    let packed = pack_gsm7(&septets, 0);
    let unpacked = unpack_gsm7(&packed, 0, septets.len()).unwrap();
    assert_eq!(gsm7_septets_to_text(&unpacked), msg);
}

#[test]
fn gsm7_trailing_at_sign_preserved_at_seven_octets() {
    // 8 septets ending in '@' (0x00) packs into 7 octets; 7 septets ending in '@' also round-trips cleanly.
    for msg in ["123456@", "1234567@", "@@@@@@@@", "12345678@"] {
        let septets = text_to_gsm7_septets(msg).unwrap();
        let packed = pack_gsm7(&septets, 0);
        let unpacked = unpack_gsm7(&packed, 0, septets.len()).unwrap();
        assert_eq!(gsm7_septets_to_text(&unpacked), msg);
    }
}

#[test]
fn submit_single_gsm7_roundtrip() {
    let pdus = encode_submit("+79001234567", "Hello MIND Core!", 7, 1, Some("+79000000001")).unwrap();
    assert_eq!(pdus.len(), 1);
    let dec = decode_submit(&pdus[0], true).unwrap();
    assert_eq!(dec.smsc, "+79000000001");
    assert_eq!(dec.msg_ref, 7);
    assert_eq!(dec.recipient, "+79001234567");
    assert_eq!(dec.coding, Coding::Gsm7);
    assert_eq!(dec.concat, None);
    assert_eq!(dec.text, "Hello MIND Core!");
}

#[test]
fn submit_single_ucs2_cyrillic_and_emoji_roundtrip() {
    let text = "Привет, MIND Core! 🚀";
    assert!(!is_gsm7(text));
    let pdus = encode_submit("+79005550100", text, 3, 2, None).unwrap();
    assert_eq!(pdus.len(), 1);
    let dec = decode_submit(&pdus[0], true).unwrap();
    assert_eq!(dec.smsc, "");
    assert_eq!(dec.recipient, "+79005550100");
    assert_eq!(dec.coding, Coding::Ucs2);
    assert_eq!(dec.text, text);
}

#[test]
fn submit_multipart_gsm7_never_splits_escape_and_roundtrips() {
    // 152 'A's + '€' (2 septets: 0x1B, 0x65) + 10 'B's = 164 septets -> must split before 0x1B!
    let mut text = String::new();
    for _ in 0..152 {
        text.push('A');
    }
    text.push('€');
    for _ in 0..10 {
        text.push('B');
    }
    let pdus = encode_submit("+15550199", &text, 10, 0x42, None).unwrap();
    assert_eq!(pdus.len(), 2);

    let p1 = decode_submit(&pdus[0], true).unwrap();
    let p2 = decode_submit(&pdus[1], true).unwrap();
    assert_eq!(p1.concat, Some(ConcatInfo { reference: 0x42, total: 2, seq: 1 }));
    assert_eq!(p2.concat, Some(ConcatInfo { reference: 0x42, total: 2, seq: 2 }));
    assert_eq!(p1.text.len(), 152);
    assert!(p2.text.starts_with('€'));
    let combined = format!("{}{}", p1.text, p2.text);
    assert_eq!(combined, text);
}

#[test]
fn submit_multipart_ucs2_never_splits_surrogate_pair() {
    // 66 BMP chars (132 bytes) + 1 supplementary emoji (4 bytes) + 5 BMP chars -> 146 bytes > 140.
    // Max per multipart segment is 134 bytes; emoji must move whole into part 2.
    let mut text = String::new();
    for _ in 0..66 {
        text.push('Я');
    }
    text.push('📡');
    text.push_str("тест!");
    let pdus = encode_submit("+79000001234", &text, 1, 0x77, None).unwrap();
    assert_eq!(pdus.len(), 2);
    let p1 = decode_submit(&pdus[0], true).unwrap();
    let p2 = decode_submit(&pdus[1], true).unwrap();
    assert_eq!(p1.concat, Some(ConcatInfo { reference: 0x77, total: 2, seq: 1 }));
    assert_eq!(p2.concat, Some(ConcatInfo { reference: 0x77, total: 2, seq: 2 }));
    assert_eq!(format!("{}{}", p1.text, p2.text), text);
}

#[test]
fn deliver_alphanumeric_sender_and_timestamp() {
    // Alphanumeric sender "MIND" (4 GSM 7-bit chars = 28 bits = 7 semi-octets, TON=5 -> 0xD0).
    let sender_septets = text_to_gsm7_septets("MIND").unwrap();
    let sender_packed = pack_gsm7(&sender_septets, 0);
    let mut sender_tp = vec![7u8, 0xD0];
    sender_tp.extend_from_slice(&sender_packed);

    let msg_septets = text_to_gsm7_septets("Code 1234").unwrap();
    let msg_packed = pack_gsm7(&msg_septets, 0);
    let raw = make_deliver_pdu(&[0x00], &sender_tp, 0x00, false, msg_septets.len() as u8, &msg_packed);

    let dec = decode_deliver(&raw, true).unwrap();
    assert_eq!(dec.sender, "MIND");
    assert_eq!(dec.timestamp, "2026-12-13 18:30:45+03:00");
    assert_eq!(dec.text, "Code 1234");
}

#[test]
fn deliver_out_of_order_multipart_16bit_udh_reassembly() {
    // Test 16-bit concat UDH (IEI=0x08, IEDL=0x04, ref=0x1234, total=3, seq=1..3) arriving as 3, 1, 1 (dup), 2.
    let sender_tp = pdu::encode_tp_address("+79007778899").unwrap();
    let parts_text = ["Первая часть, ", "вторая часть, ", "третья часть!"];
    let mut pdus = Vec::new();
    for (idx, part) in parts_text.iter().enumerate() {
        let mut ud = vec![0x06, 0x08, 0x04, 0x12, 0x34, 3, (idx + 1) as u8];
        ud.extend_from_slice(&encode_ucs2(part));
        pdus.push(make_deliver_pdu(&[0x00], &sender_tp, 0x08, true, ud.len() as u8, &ud));
    }

    let mut asm = MultipartAssembler::new(8);
    assert_eq!(asm.push(decode_deliver(&pdus[2], true).unwrap()).unwrap(), None);
    assert_eq!(asm.pending_count(), 1);
    assert_eq!(asm.push(decode_deliver(&pdus[0], true).unwrap()).unwrap(), None);
    // Duplicate part 1 must be ignored cleanly.
    assert_eq!(asm.push(decode_deliver(&pdus[0], true).unwrap()).unwrap(), None);
    let done = asm.push(decode_deliver(&pdus[1], true).unwrap()).unwrap().unwrap();
    assert_eq!(asm.pending_count(), 0);
    assert_eq!(done.sender, "+79007778899");
    assert_eq!(done.parts, 3);
    assert_eq!(done.body, "Первая часть, вторая часть, третья часть!");
}

#[test]
fn malformed_pdus_rejected_without_panic() {
    assert_eq!(decode_deliver(&[], true), Err(PduError::Truncated));
    assert_eq!(decode_deliver(&[0x05, 0x91], true), Err(PduError::Truncated));
    // Wrong MTI (SMS-SUBMIT fed to decode_deliver)
    let sub = encode_submit("+79001112233", "hi", 1, 1, None).unwrap();
    assert_eq!(decode_deliver(&sub[0], true), Err(PduError::InvalidMti));
    // Odd-length UCS-2 rejected
    assert_eq!(decode_ucs2(&[0x00, 0x41, 0x00]), Err(PduError::InvalidLength));
    // Invalid empty message or bad address
    assert_eq!(encode_submit("+79001112233", "", 0, 0, None), Err(PduError::EmptyMessage));
    assert_eq!(encode_submit("not-a-number!", "hi", 0, 0, None), Err(PduError::InvalidAddress));
    // Negative timezone SCTS (-05:30 -> 22 quarters, bit 3 of low nibble set: 0x2A -> low 0xA = sign(8)+2, hi 2)
    let neg_tz = decode_scts(&[0x62, 0x21, 0x31, 0x01, 0x02, 0x03, 0x2A]).unwrap();
    assert_eq!(neg_tz, "2026-12-13 10:20:30-05:30");
}
