//! One fixed POCO owner comparison. No general frame API, peer, association or data service.
use super::*;
use crate::station::{mac, management};

// Keep the label on the air independent of the user's configured networks.
fn request(own: &[u8; 6], cap: u8, ordinal: u8, frame: &mut [u8; 160]) -> Result<usize, Error> {
    if !matches!(cap, 5 | 2) || ordinal >= 50 { return Err(Error::Refused); }
    let mut label = *b"MIND-B52-UZ8-0-00";
    label[13] += cap;
    label[15] += ordinal / 10;
    label[16] += ordinal % 10;
    let seq = u16::from(ordinal) + if cap == 5 { 0 } else { 50 };
    dot11::frame::probe_request(frame, own, &label, 8, true, seq).map_err(|_| Error::Transport)
}

impl<I: CeBus, D: Pool> Device<'_, I, D> {
    // Consume the sole transport. A failed command may have reached the radio and is never retried.
    pub fn compare_uz(mut self, radio: &mut wmi::WcnRadio, sleep: fn(usize),
                      mut record: impl FnMut(u8, u8, u8, Check)) -> Result<(), Error> {
        if !cfg!(test) && (option_env!("MIND_POCO_SCAN_BENCH") != Some("sd-compare8")
            || option_env!("MIND_POCO_UZ_TRIAL") != Some("B52") || option_env!("MIND_POCO_USB_NET") != Some("1")
            || option_env!("MIND_POCO_WCN_STATION").is_some() || option_env!("MIND_POCO_RATE_PROBE").is_some()) {
            return Err(Error::Refused);
        }
        if !radio.can_rescan() || !radio.station_pool(self.dma) || !radio.station_services.management_wmi
            || radio.htt_version != (3, 109) || self.failed || self.started || self.ap.is_some()
            || self.bank || self.queue.count != 0 || radio.next_management != 0 {
            return Err(Error::Busy);
        }
        let own = mac(radio.mac).ok_or(Error::Refused)?;
        self.set_country(radio, *b"UZ", &[(8, 5, false)])?;
        if self.allowed() != [8] || self.policy.cap(8) != Some(5) || radio.country != *b"UZ" {
            return Err(Error::Refused);
        }
        for cap in [5, 2] {
            if self.queue.count != 0 { return Err(Error::Transport); }
            self.tune_for_report(8, cap, true)?;
            let (mut sent, mut done) = (0, 0);
            let result = self.series(&own, cap, sleep, &mut sent, &mut done);
            let stop = self.stop_power_probe();
            record(cap, sent, done, self.check);
            stop?;
            result?;
        }
        Ok(())
    }

    fn series(&mut self, own: &[u8; 6], cap: u8, sleep: fn(usize), sent: &mut u8, done: &mut u8) -> Result<(), Error> {
        if self.check.start_pdev != Some(0) || self.check.start_mask != Some(1)
            || self.check.start_max_dbm != Some(i32::from(cap)) || !self.check.list_submitted {
            return Err(Error::Refused);
        }
        self.set_vdev_limit(cap)?;
        // Management frames have a separate whole-dBm ceiling on this firmware.
        let mut fields = [0; 12];
        fields[4] = 0x65;
        fields[8] = cap;
        let mut cmd = [0; 20];
        WmiWriter::new(&mut cmd, VDEV_SET_PARAM).unwrap().tlv(95, &fields).unwrap();
        self.command(&cmd)?;
        sleep(120);
        let mut packet = [0; BUF];
        let mut len = 0;
        self.check.stats = self.sample_channel(&mut packet, &mut len);
        self.check.stats_len = len;
        if len != 240 || self.check.stats != PowerStats::HalfDbm(2 * u32::from(cap)) {
            return Err(Error::Refused);
        }
        // One descriptor at a time, cleared by its exact completion before DMA reuse.
        for id in 0..50u8 {
            let mut frame = [0; 160];
            let n = request(own, cap, id, &mut frame)?;
            let mut command = [0; 40 + management::PREFIX];
            let size = management::encode(self.dma, u32::from(id), &frame, n, &mut command)?;
            self.check.completion = Completion::Command;
            *sent += 1;
            self.command(&command[..size])?;
            let start = (self.now)();
            loop {
                self.check.completion = Completion::Wait;
                self.wait(start)?;
                self.check.completion = Completion::Read;
                let Incoming::Wmi(n) = self.read(false, &mut packet)? else { continue; };
                let (event, tlvs) = WmiIter::parse(&packet[..n]).map_err(|_| Error::Transport)?;
                match event {
                    wmi::WMI_MGMT_RX_EVENTID | 0x401f | 0x4002 => continue,
                    management::TX_COMPLETE | management::TX_BUNDLE_COMPLETE => {
                        let header = packet.get(4..n).and_then(|v| v.get(..4)).map_or(0, |v| word(v, 0));
                        self.check.completion = Completion::Shape { event, packet: n, tag: (header >> 16) as u16, length: header as u16 };
                        let (descriptor, status) = management::report(event, tlvs)?;
                        self.check.completion = Completion::Report { event, packet: n, descriptor, status };
                        if descriptor != u32::from(id) || status != 0 { return Err(Error::Transport); }
                        break;
                    }
                    _ => { self.check.completion = Completion::Other(event); return Err(Error::Transport); }
                }
            }
            *done += 1;
            // Vary the spacing across beacon intervals without changing the two sample counts.
            sleep(60 + (usize::from(id) * 17 % 37));
        }
        Ok(())
    }
}
