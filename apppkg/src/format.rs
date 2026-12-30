//! The package format's name, for `apppkg` and for the shell, which reads an installed package's `helper` lines.

/// The first line of a manifest of format 3: format 2 with the second request word on each `file` line (205-UPD-0069).
pub const FORMAT_LINE: &str = "MIND-APP-MANIFEST 3";
