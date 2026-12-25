// The first NVMe disk shares the A733 with Ubuntu (205-KRN-0350).
use crate::fdt::Tree;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Policy {
    #[default]
    ReadOnly,
    DriverWrites,
    Normal,
}

impl Policy {
    pub fn from_tree(tree: &Tree, link: &[u8]) -> Self {
        let Some(root) = tree.at_path(b"/") else { return Self::ReadOnly };
        let mut compatible = root.props().filter(|(k, _)| *k == b"compatible");
        if compatible.next().is_none_or(|(_, v)| v.len() < 2 || v.last() != Some(&0)) || compatible.next().is_some() {
            return Self::ReadOnly;
        }
        if !root.compatible(&["arm,sun60iw2p1"]) { return Self::Normal; }
        // The loader hands over whole words followed by NUL padding.
        let words = core::str::from_utf8(link).unwrap_or("").trim_end_matches('\0');
        if !words.contains('\0') && words.split_ascii_whitespace().any(|w| w == "nvme-write") {
            Self::DriverWrites
        } else {
            Self::ReadOnly
        }
    }

    pub fn argument(self, instance: usize, out: &mut impl core::fmt::Write) -> core::fmt::Result {
        match (instance, self) {
            (0, Self::ReadOnly) => out.write_str("read-only"),
            (0, _) => Ok(()),
            (n, _) => write!(out, "{}", n),
        }
    }

    // Even nvme-write selects only the driver mode until a bounded MIND partition grant exists.
    pub fn may_lend(self, driver: &str) -> bool {
        !driver.starts_with("nvme#") && (driver != "nvme" || self == Self::Normal)
    }
}
