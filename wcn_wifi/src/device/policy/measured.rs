//! Paired B54 receiver record in 100005-MOB-0057, UZ 2447 MHz only.
use super::*;

impl<I: CeBus, D: Pool> Device<'_, I, D> {
    /// Select this once, after the private station has matched the measured unit and firmware.
    pub fn bind_b54(&mut self, radio: &wmi::WcnRadio, sleep: fn(usize)) -> Result<(), Error> {
        if !cfg!(test) && (option_env!("MIND_POCO_WCN_STATION") != Some("1")
            || option_env!("MIND_POCO_USB_NET") != Some("1") || option_env!("MIND_POCO_SCAN_BENCH").is_some()
            || option_env!("MIND_POCO_RATE_PROBE").is_some() || option_env!("MIND_POCO_UZ_TRIAL").is_some()
            || option_env!("MIND_POCO_B54_UNIT").is_none()) {
            return Err(Error::Refused);
        }
        if self.measured.is_some() || self.failed || self.bank || self.started || self.ap.is_some()
            || self.queue.count != 0 || self.stage != "IDLE" || !radio.can_rescan()
            || !radio.station_pool(self.dma) || radio.htt_version != (3, 109)
            || !radio.station_services.regulatory_db || !radio.station_services.management_wmi
            || !radio.station_services.peer_confirmation || radio.tpc_services != Some(0) {
            return Err(Error::Refused);
        }
        self.measured = Some(sleep);
        Ok(())
    }

    // A zero tail is diagnostic. Only the independent record and two fresh cap reports permit a peer.
    pub(super) fn tune_measured(&mut self, ch: u8, cap: u8, sleep: fn(usize)) -> Result<(), Error> {
        if ch != 8 || cap != 5 || self.policy.cap(8) != Some(5)
            || !self.check.country_matches || self.check.status != Some(0) {
            return Err(Error::Refused);
        }
        self.tune_for_report(ch, cap, true)?;
        let passive = self.report_limit(cap, sleep).and_then(|()| self.b54_table());
        self.stop_power_probe()?;
        passive?;
        self.finish_probe_flow(ch)?;

        // START may change limits. Do not reuse any passive START or statistics fields.
        self.check = Check { cap_dbm: cap, status: self.check.status, country_matches: self.check.country_matches,
            rules_2g: self.check.rules_2g, list_submitted: self.check.list_submitted, tpc: self.check.tpc,
            ..Check::default() };
        self.stage = "MEASURED START";
        self.channel = ch;
        let mut cmd = [0; 128];
        let n = wmi::station_start(ch, true, cap, &mut cmd).map_err(|_| Error::Unsupported)?;
        let result = self.command(&cmd[..n]).and_then(|()| self.vdev_ack(true))
            .and_then(|()| self.report_limit(cap, sleep));
        if result.is_err() { self.stop_power_probe()?; }
        result?;

        // B54 comparison only. CE3 completion confirms the request, not a firmware sleep state.
        self.stage = "MEASURED PS OFF";
        let mut mode = [0; 16];
        WmiWriter::new(&mut mode, 0x9001).unwrap().tlv(108, &[0; 8]).unwrap();
        self.command(&mode)
    }

    fn b54_table(&mut self) -> Result<(), Error> {
        let mut cmd = [0; 16];
        WmiWriter::new(&mut cmd, 0x400c).unwrap().tlv(171, &[0, 0, 0, 0, 1, 0, 0, 0]).unwrap();
        self.command(&cmd)?;
        let mut packet = [0; BUF];
        let n = self.response(TPC, &mut packet)?;
        let table = power_reply(&packet[..n], 8, 5, &mut self.check);
        if self.check.tpc == Tpc::ZeroTail && self.check.empty_tpc(8) { return Ok(()); }
        table
    }
}

// The build receives a local SHA-256 binding. Never put a station address or its hash in source.
pub fn b54_unit(expected: &str, address: u64, digest: fn(&[u8]) -> [u8; 32]) -> bool {
    let Some(mac) = crate::station::mac(address) else { return false; };
    let mut input = *b"MIND-POCO-B54\0......";
    input[14..].copy_from_slice(&mac);
    const HEX: &[u8] = b"0123456789abcdef";
    let pin = expected.as_bytes();
    pin.len() == 64 && digest(&input).iter().zip(pin.chunks_exact(2)).all(|(&byte, pair)| {
        pair == [HEX[(byte >> 4) as usize], HEX[(byte & 15) as usize]]
    })
}
