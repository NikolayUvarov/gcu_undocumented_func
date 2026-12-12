//! Structured audit log for `tools/msgd` (MC-10.2, MC-10.3): records startup, invitations, registrations, sessions,
//! limits and refusals, and NEVER accepts or logs message text or bearer tokens.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct AuditLog {
    inner: Arc<Mutex<Inner>>,
}

struct Inner {
    file: Option<File>,
    stderr: bool,
    kept: Vec<String>,
}

impl AuditLog {
    pub fn open(path: &Path, stderr: bool) -> Result<Self, String> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self {
            inner: Arc::new(Mutex::new(Inner { file: Some(file), stderr, kept: Vec::new() })),
        })
    }

    pub fn memory() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner { file: None, stderr: false, kept: Vec::new() })),
        }
    }

    pub fn record(&self, now_s: u64, kind: &str, detail: &str) {
        let clean: String = detail.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
        let line = format!("[{now_s}] MSGD {kind}: {clean}");
        let mut g = self.inner.lock().unwrap();
        if g.stderr {
            eprintln!("{line}");
        }
        if let Some(f) = g.file.as_mut() {
            let _ = writeln!(f, "{line}");
            let _ = f.flush();
        }
        if g.kept.len() < 4096 {
            g.kept.push(line);
        }
    }

    pub fn lines(&self) -> Vec<String> {
        self.inner.lock().unwrap().kept.clone()
    }
}
