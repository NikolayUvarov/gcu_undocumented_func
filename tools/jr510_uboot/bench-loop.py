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
Path(sys.argv[1]).write_text(scratch + """
fn run(mut store: firmware::Store<'_>, mut services: services::Services<'_>, complete: &mut bool) {
    let (smem_mmio, tcsr_mmio, apcs_mmio) = (false, true, ());
    let (survey, has_vfs) = (true, true);
""" + body)

