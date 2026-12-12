// Compare the same tasks at both samples, even if sysmon changes their order.
#[derive(Default)]
pub struct Sample {
    stack: Option<(u64, u64)>,
    drivers: [Option<(u64, u64)>; 8],
}

fn card(name: &str) -> bool {
    let base = match name.split_once('#') {
        Some((base, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => name,
    };
    matches!(base, "virtio_net" | "a733_gmac" | "sun8i_emac" | "rtl8168" | "wlan" | "bcm_fmac" | "bcm_wifi" | "rtw89_wifi" | "rtw88_wifi")
}

impl Sample {
    pub fn add(&mut self, name: &str, pid: u64, ns: u64) -> Option<()> {
        if name == "netstack" {
            if self.stack.replace((pid, ns)).is_some() { return None; }
        } else if card(name) {
            if self.drivers.iter().flatten().any(|&(id, _)| id == pid) { return None; }
            *self.drivers.iter_mut().find(|d| d.is_none())? = Some((pid, ns));
        }
        Some(())
    }

    pub fn since(&self, first: &Self) -> (Option<u64>, Option<u64>) {
        let stack = self.stack.zip(first.stack).and_then(|((pid, ns), (old, start))| {
            if pid == old { ns.checked_sub(start) } else { None }
        });
        let count = self.drivers.iter().flatten().count();
        let drivers = if count == 0 || first.drivers.iter().flatten().count() != count { None } else {
            self.drivers.iter().flatten().try_fold(0u64, |total, &(pid, ns)| {
                let &(_, start) = first.drivers.iter().flatten().find(|&&(id, _)| id == pid)?;
                total.checked_add(ns.checked_sub(start)?)
            })
        };
        (stack, drivers)
    }
}
