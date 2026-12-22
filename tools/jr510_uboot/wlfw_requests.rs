//! Generate the JR510 diagnostic's QMI and HTC requests using MIND's encoder.
#![allow(dead_code)]
#[path = "../../qcom_ipc/src/shm.rs"]
pub mod shm;
#[path = "../../qcom_ipc/src/qrtr.rs"]
pub mod qrtr;
#[path = "../../qcom_ipc/src/qmi.rs"]
pub mod qmi;
mod qcom_ipc {
    pub use crate::{qmi, qrtr, shm};
}
#[path = "../../wcn_wifi/src/wlfw.rs"]
mod wlfw;
#[path = "../../wcn_wifi/src/ce.rs"]
mod ce;

#[path = "../../wcn_wifi/src/htc.rs"]
mod htc;
#[path = "../../wcn_wifi/src/wmi_htt.rs"]
mod wmi_htt;

// The bootloader only listens. Its pinned survey has one fixed TLV and patches the MAC at HTC offset 28.
fn survey_vdev(out: &mut [u8]) -> Result<usize, wmi_htt::Error> {
    let mut fixed = [0u8; 20];
    fixed[4] = 2;
    fixed[12] = 2;
    let mut cmd = wmi_htt::WmiWriter::new(out, wmi_htt::WMI_VDEV_CREATE_CMDID)?;
    cmd.tlv(86, &fixed)?;
    Ok(cmd.finish())
}

fn main() {
    let mut client = wlfw::WlfwClient::new(0x88700000, 0x200000);
    // The optional DMS exchange runs on-device before these static templates.
    client.stage = wlfw::Stage::NeedCfg;
    client.fw_ready_seen = true;
    let mut req = [0u8; 768];
    let mut resp = [0u8; 32];
    for (name, mid) in [("cfg", wlfw::MSG_WLAN_CFG), ("mode", wlfw::MSG_WLAN_MODE)] {
        let n = client.next_request(&[], &mut req).unwrap().unwrap();
        let (hdr, _) = qmi::TlvReader::parse(&req[..n]).unwrap();
        assert_eq!(hdr.msg_id, mid);
        let len = wlfw::encode_result_resp(hdr.txn_id, mid, qmi::QmiResult::SUCCESS, &mut resp).unwrap();
        client.on_rx(&resp[..len]).unwrap();
        // The live request counter belongs to the U-Boot session.
        req[1..3].fill(0);
        println!("static const u8 wlfw_{name}[] = {{");
        for chunk in req[..n].chunks(12) {
            print!("\t");
            for byte in chunk {
                print!("0x{byte:02x},");
            }
            println!();
        }
        println!("}};");
    }
    assert_eq!(client.stage, wlfw::Stage::MissionReady);
    // Endpoint numbers come from the phone. Only the outgoing control bytes are fixed.
    let mut h = htc::Htc::new();
    h.on_rx(&[0, 0, 8, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 4, 9, 0]).unwrap();
    for (seq, (name, svc, ep)) in [("wmi", htc::SVC_WMI_CONTROL, 1), ("htt", htc::SVC_HTT_DATA, 2), ("setup", 0, 0)].into_iter().enumerate() {
        let n = if svc == 0 {
            h.build_setup_complete(&mut req).unwrap()
        } else {
            let n = h.build_connect_service(svc, &mut req).unwrap();
            let [lo, hi] = svc.to_le_bytes();
            h.on_rx(&[0, 0, 8, 0, 0, 0, 0, 0, 3, 0, lo, hi, 0, ep, 0, 4]).unwrap();
            n
        };
        req[5] = seq as u8;
        println!("static const u8 htc_{name}[] = {{");
        for byte in &req[..n] {
            print!("0x{byte:02x},");
        }
        println!("\n}};");
    }
    let target = wmi_htt::ServiceReady {
        abi_revision: 1186, rf_chains: 1, memory_requests: 0, max_scan_channels: 68,
    };
    let n = wmi_htt::build_jr510_init(target, &mut req).unwrap();
    let mut frame = [0u8; 256];
    let len = h.wrap_tx(1, &req[..n], &mut frame).unwrap();
    println!("static const u8 wmi_init[] = {{");
    for chunk in frame[..len].chunks(12) {
        for byte in chunk {
            print!("0x{byte:02x},");
        }
        println!();
    }
    println!("}};");
    let n = wmi_htt::encode_htt_ver_req(&mut req).unwrap();
    let len = h.wrap_tx(2, &req[..n], &mut frame).unwrap();
    println!("static const u8 htt_version[] = {{");
    for byte in &frame[..len] { print!("0x{byte:02x},"); }
    println!("\n}};");
    let n = wmi_htt::encode_htt_rx_ring(0xb7010000, &mut req).unwrap();
    let len = h.wrap_tx(2, &req[..n], &mut frame).unwrap();
    frame[5] = 1;
    println!("static const u8 htt_ring[] = {{");
    for byte in &frame[..len] { print!("0x{byte:02x},"); }
    println!("\n}};");
    // Generate the three commands with the same one-credit endpoint as the phone.
    let mut radio = wmi_htt::WcnRadio::new();
    radio.service = Some(target);
    radio.ready = true;
    for (k, name) in ["channel", "station", "passive"].iter().enumerate() {
        let n = match k {
            0 => wmi_htt::passive_channels(wmi_htt::JR510_SURVEY, &mut req),
            1 => survey_vdev(&mut req),
            _ => radio.build_survey(0, &mut req),
        }.unwrap();
        h.on_rx(&[1, 2, 8, 0, 8, 0, 0, 0, 1, 4, 0, 0, 1, 1, 0, 0]).unwrap();
        let len = h.wrap_tx(1, &req[..n], &mut frame).unwrap();
        frame[5] = k as u8 + 1;
        if k == 1 {
            assert_eq!(len, 36);
            assert_eq!(&frame[28..34], &[2, 0, 0, 0, 0, 0]);
        }
        println!("static const u8 wmi_{name}[] = {{");
        for chunk in frame[..len].chunks(12) {
            for byte in chunk { print!("0x{byte:02x},"); }
            println!();
        }
        println!("}};");
    }
}
