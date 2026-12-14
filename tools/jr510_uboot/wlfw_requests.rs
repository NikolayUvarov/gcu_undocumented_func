//! Generate the JR510 diagnostic's two fixed QMI requests using MIND's encoder.
#![allow(dead_code)]
#[path = "../../qcom_ipc/src/shm.rs"]
pub mod shm;
#[path = "../../qcom_ipc/src/qrtr.rs"]
pub mod qrtr;
#[path = "../../qcom_ipc/src/qmi.rs"]
pub mod qmi;
mod qcom_ipc {
    pub use crate::{qmi, qrtr};
}
#[path = "../../wcn_wifi/src/wlfw.rs"]
mod wlfw;
#[path = "../../wcn_wifi/src/ce.rs"]
mod ce;

fn main() {
    let mut client = wlfw::WlfwClient::new(0x88700000, 0x200000);
    client.stage = wlfw::Stage::WaitFwReady;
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
}
