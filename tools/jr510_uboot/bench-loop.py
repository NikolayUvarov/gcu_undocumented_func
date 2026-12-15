#!/usr/bin/env python3
"""Include the driver loop in this isolated bench without changing the MIND build."""
from pathlib import Path
import sys

driver = (Path(__file__).resolve().parents[2] / "wcn_wifi/src/main.rs").read_text()
scratch = driver[driver.index("struct Scratch {"):driver.index("/// Adapts MIND")]
body = driver[driver.index("    // W5: SMEM v12"):]
body = body.replace("mind::println!", "report!").replace("mind::time::uptime_ms()", "now()").replace("mind::time::sleep(", "sleep(")
assert "mind::" not in body
start = body.index("                    startup::State::SurveyDone =>")
end = body.index("                    _ => {}", start)
body = body[:start] + """                    startup::State::SurveyDone => {
                        report!("{} W7: COMPLETE HTT={:?} BSS={} NO ASSOCIATION", TAG,
                            scratch.startup.radio.htt_version, scratch.startup.radio.heard().len());
                        *complete = true;
                        return;
                    }
                    startup::State::Failed(e) => { report!("{} W7: STOP {:?}", TAG, e); return; }
""" + body[end:]
anchor = "        smp.poll("
assert body.count(anchor) == 1
body = body.replace(anchor, """        if now().wrapping_sub(started) >= 67000 { report!("{} bench timeout", TAG); return; }
""" + anchor)
# Trace only QRTR framing and phase counters. Never log message contents.
body = body.replace("    let mut boot =", """    let (mut ctrl, mut recv, mut req, mut sent) = (0u32, 0u32, 0u32, 0u32);
    let mut boot =""")
body = body.replace("Ok(()) => control_len = 0,", "Ok(()) => { ctrl += 1; control_len = 0; }")
body = body.replace("Ok(()) => scratch.replies.sent(),", "Ok(()) => { sent += 1; scratch.replies.sent(); }")
body = body.replace("let incoming = services.receive", """recv += 1;
                if let Ok((h, _)) = qcom_ipc::qrtr::decode_packet(&scratch.rx_copy[..len]) {
                    if h.pkt_type == 1 {
                        req += 1;
                        if req <= 16 || req % 64 == 0 {
                            report!("{} rx#{} dst={} sz={} tx={}", TAG, req, h.dst_port, h.size, sent);
                        }
                    }
                }
                let incoming = services.receive""")
body = body.replace("if smp.jr510_fatal() {", """if smp.jr510_fatal() {
            report!("{} ms={} m={:?} w={:?}", TAG, now().wrapping_sub(started), smp.inbound_value(b"slave-kernel"), smp.inbound_value(b"wlan"));
            report!("{} ctrl={} recv={} req={} tx={}", TAG, ctrl, recv, req, sent);""")
Path(sys.argv[1]).write_text(scratch + """
fn run(mut store: firmware::Store<'_>, mut services: services::Services<'_>, complete: &mut bool) {
    let (smem_mmio, tcsr_mmio, apcs_mmio) = (false, true, ());
    let (survey, has_vfs) = (true, true);
""" + body)

