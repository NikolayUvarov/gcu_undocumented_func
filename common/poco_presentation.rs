//! The private POCO presentation is an explicit AArch64 build for the enrolled panel (100005-KRN-0385).

pub fn selected(profile: Option<&str>, slot: bool, panel: (usize, usize)) -> bool {
    profile == Some("1") && slot && panel == (720, 1650)
}

pub fn enabled(slot: bool, panel: (usize, usize)) -> bool {
    cfg!(target_arch = "aarch64") && selected(option_env!("MIND_POCO_PRESENTATION"), slot, panel)
}
