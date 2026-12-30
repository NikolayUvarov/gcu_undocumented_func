//! On-device capability-sandboxed `MindApp` (`.ma` -> `mindc` -> `MindVM`) tool synthesis (`105000-AGT-0009`).
//!
//! Compiles inline `.ma` programs (plus optional relative `import "<module>.ma"` files inside the project's narrowed
//! `Dir::scope`) into `.mapp` v1 packages in memory and runs them in `MindVM`'s `#![forbid(unsafe_code)]` 64-bit
//! `FastOp` interpreter with zero network, TLS, blockstore, UI/window, or shell capabilities (`MC-3.1`, `MC-3.4`,
//! `MC-3.8`, `MC-5.1`, `MC-8.1`), returning scrubbed console output strictly as untrusted tool data (`MC-11.5`).
#![forbid(unsafe_code)]

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::diff::DiffLine;
use crate::llm::JsonValue;
use crate::mindvm::cap::{
    sanitize_rel_path as sanitize_guest_path, ERR_DENIED, ERR_IO, ERR_NOT_FOUND,
    ERR_PATH_TRAVERSAL, ERR_READ_ONLY, ERR_TOO_LARGE,
};
use crate::mindvm::checkpoint::Mode as NeedMode;
use crate::mindvm::mapp::MappPackage;
use crate::mindvm::mindc::{
    compile_entry_to_mapp, CompileOptions, CompileReport, SourceLoader,
};
use crate::mindvm::state::MemBlockStore;
use crate::mindvm::vm::{
    execute_mapp_package, FsMountGrant, FsMountMode, HostFsBackend, LaunchPlan, NullNetBackend,
    VmLimits,
};
use crate::mindvm::wasm_ir::PredecodedModule;
use crate::tools::{sanitize_rel_path, FsError, Workspace};
use crate::webfetch::scrub_untrusted_text;

pub const ENTRY_VIRTUAL_NAME: &str = "synth.ma";
pub const MAX_MINDAPP_SOURCE_BYTES: usize = 64 * 1024;
pub const MAX_MINDAPP_IMPORTS: usize = 8;
pub const MAX_MINDAPP_FUEL: u64 = 5_000_000;
pub const MAX_MINDAPP_MEMORY_PAGES: u32 = 32;
pub const MAX_MINDAPP_CALL_DEPTH: u32 = 64;
pub const MAX_MINDAPP_OPERAND_STACK: usize = 8_192;
pub const MAX_MINDAPP_HANDLES: u32 = 32;
pub const MAX_MINDAPP_FILE_BYTES: usize = 128 * 1024;
pub const MAX_MINDAPP_TOTAL_WRITE_BYTES: usize = 256 * 1024;
pub const MAX_MINDAPP_FILES_WRITTEN: usize = 32;
pub const MAX_MINDAPP_STDOUT_BYTES: usize = 4 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MindAppRequest {
    pub source: String,
    pub read_dir: Option<String>,
    pub write_dir: Option<String>,
    pub fuel_limit: u64,
    pub max_memory_pages: u32,
}

impl MindAppRequest {
    pub fn write_target_display(&self) -> String {
        match &self.write_dir {
            Some(d) if d.is_empty() => String::from("."),
            Some(d) => d.clone(),
            None => String::from("(read-only)"),
        }
    }

    pub fn read_target_display(&self) -> Option<String> {
        self.read_dir.as_ref().map(|d| {
            if d.is_empty() {
                String::from(".")
            } else {
                d.clone()
            }
        })
    }
}

/// Returns true when `run_mindapp` requests a writable mount (`write_dir` is present and non-null).
pub fn requests_write_mount(input: &JsonValue) -> bool {
    input
        .get("write_dir")
        .is_some_and(|v| !matches!(v, JsonValue::Null))
}

/// Parses and validates `run_mindapp` JSON parameters, enforcing size, quota, and relative-path bounds (`MC-3.1`, `MC-5.1`).
pub fn parse_mindapp_request(input: &JsonValue) -> Result<MindAppRequest, String> {
    let source = input
        .get("source")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| String::from("run_mindapp requires string 'source' (.ma program text)"))?;
    if source.trim().is_empty() {
        return Err(String::from("run_mindapp 'source' must not be empty"));
    }
    if source.len() > MAX_MINDAPP_SOURCE_BYTES {
        return Err(format!(
            "run_mindapp 'source' ({} bytes) exceeds {} byte limit (MC-5.1)",
            source.len(),
            MAX_MINDAPP_SOURCE_BYTES
        ));
    }
    if source.as_bytes().contains(&0) {
        return Err(String::from("run_mindapp 'source' must not contain NUL bytes"));
    }

    let read_dir = match input.get("read_dir") {
        None | Some(JsonValue::Null) => None,
        Some(v) => {
            let raw = v
                .as_str()
                .ok_or_else(|| String::from("run_mindapp 'read_dir' must be a relative path string"))?;
            if raw.trim().is_empty() {
                return Err(String::from(
                    "run_mindapp 'read_dir' must not be empty (pass '.' for project root, or omit 'read_dir')",
                ));
            }
            Some(sanitize_rel_path(raw, true).map_err(String::from)?)
        }
    };

    let write_dir = match input.get("write_dir") {
        None | Some(JsonValue::Null) => None,
        Some(v) => {
            let raw = v
                .as_str()
                .ok_or_else(|| String::from("run_mindapp 'write_dir' must be a relative path string"))?;
            if raw.trim().is_empty() {
                return Err(String::from(
                    "run_mindapp 'write_dir' must not be empty (pass '.' for project root, or omit 'write_dir')",
                ));
            }
            Some(sanitize_rel_path(raw, true).map_err(String::from)?)
        }
    };

    let fuel_limit = match input.get("fuel_limit") {
        None | Some(JsonValue::Null) => MAX_MINDAPP_FUEL,
        Some(v) => {
            let raw = v.as_u64().ok_or_else(|| {
                String::from("run_mindapp 'fuel_limit' must be a positive integer (MC-5.1)")
            })?;
            if raw == 0 {
                return Err(String::from("run_mindapp 'fuel_limit' must be >= 1 (MC-5.1)"));
            }
            raw.min(MAX_MINDAPP_FUEL)
        }
    };

    let max_memory_pages = match input.get("max_memory_pages") {
        None | Some(JsonValue::Null) => MAX_MINDAPP_MEMORY_PAGES,
        Some(v) => {
            let raw = v.as_u64().ok_or_else(|| {
                String::from("run_mindapp 'max_memory_pages' must be a positive integer (MC-5.1)")
            })?;
            if raw == 0 {
                return Err(String::from("run_mindapp 'max_memory_pages' must be >= 1 (MC-5.1)"));
            }
            (raw.min(MAX_MINDAPP_MEMORY_PAGES as u64)) as u32
        }
    };

    Ok(MindAppRequest {
        source: source.to_string(),
        read_dir,
        write_dir,
        fuel_limit,
        max_memory_pages,
    })
}

/// Builds the diff/preview lines shown in `agent`'s modal approval dialog when `write_dir` is requested.
pub fn build_approval_preview(req: &MindAppRequest) -> Vec<DiffLine> {
    let mut lines = Vec::new();
    let mounts_desc = match (req.read_target_display(), &req.write_dir) {
        (Some(r), Some(_)) => format!("in={}:ro, out={}:rw", r, req.write_target_display()),
        (None, Some(_)) => format!("out={}:rw (no read mount)", req.write_target_display()),
        (Some(r), None) => format!("in={}:ro (read-only)", r),
        (None, None) => String::from("none (pure compute)"),
    };
    lines.push(DiffLine::Header(format!(
        "MindApp sandbox: mounts=[{}] fuel<={} mem_pages<={} (zero net/TLS/store/UI/shell)",
        mounts_desc, req.fuel_limit, req.max_memory_pages
    )));
    for (idx, line) in req.source.lines().take(24).enumerate() {
        lines.push(DiffLine::Added(format!("{:2}: {}", idx + 1, line)));
    }
    let total_lines = req.source.lines().count();
    if total_lines > 24 {
        lines.push(DiffLine::Context(format!(
            "... ({} more lines of synth.ma)",
            total_lines - 24
        )));
    }
    lines
}

fn build_launch_plan(req: &MindAppRequest) -> (LaunchPlan, Vec<(String, FsMountMode)>) {
    let mut mounts = Vec::new();
    let mut fs_mounts = Vec::new();
    if let Some(rdir) = &req.read_dir {
        mounts.push(FsMountGrant {
            alias: String::from("in"),
            mode: FsMountMode::ReadOnly,
        });
        fs_mounts.push((rdir.clone(), FsMountMode::ReadOnly));
    }
    if let Some(wdir) = &req.write_dir {
        mounts.push(FsMountGrant {
            alias: String::from("out"),
            mode: FsMountMode::ReadWrite,
        });
        fs_mounts.push((wdir.clone(), FsMountMode::ReadWrite));
    }
    let plan = LaunchPlan {
        args: Vec::new(),
        mounts,
        store_name: None,
        allow_console: true,
        allow_ui: false,
        allow_clock: true,
        deterministic_clock_ns: Some(1_000_000_000),
        wall_clock_utc_s: 1_797_206_400,
        net_allowlist: Vec::new(),
        initial_ui_events: Vec::new(),
        limits: VmLimits {
            fuel_limit: req.fuel_limit.min(MAX_MINDAPP_FUEL),
            max_memory_pages: req.max_memory_pages.min(MAX_MINDAPP_MEMORY_PAGES),
            max_call_depth: MAX_MINDAPP_CALL_DEPTH,
            max_operand_stack: MAX_MINDAPP_OPERAND_STACK,
            max_handles: MAX_MINDAPP_HANDLES,
        },
    };
    (plan, fs_mounts)
}

struct WorkspaceSourceLoader<'a> {
    entry_source: &'a str,
    read_dir: Option<&'a str>,
    ws: &'a dyn Workspace,
    imports_loaded: usize,
}

impl SourceLoader for WorkspaceSourceLoader<'_> {
    fn load_source(&mut self, path: &str) -> Result<String, String> {
        if path == ENTRY_VIRTUAL_NAME {
            return Ok(self.entry_source.to_string());
        }
        if self.imports_loaded >= MAX_MINDAPP_IMPORTS {
            return Err(format!(
                "import limit exceeded: at most {} imported .ma modules per synthesis call (MC-5.1)",
                MAX_MINDAPP_IMPORTS
            ));
        }
        let clean = sanitize_rel_path(path, false).map_err(String::from)?;
        if !clean.ends_with(".ma") {
            return Err(format!("imported module {:?} must end with '.ma'", clean));
        }
        let bytes = match self.ws.read_file(&clean, MAX_MINDAPP_SOURCE_BYTES) {
            Ok(b) => b,
            Err(FsError::NotFound) => {
                if let Some(base) = self.read_dir.filter(|b| !b.is_empty()) {
                    let alt = format!("{}/{}", base, clean);
                    let alt_clean = sanitize_rel_path(&alt, false).map_err(String::from)?;
                    self.ws
                        .read_file(&alt_clean, MAX_MINDAPP_SOURCE_BYTES)
                        .map_err(|e| format!("{}: {:?}", clean, e))?
                } else {
                    return Err(format!("{}: NotFound", clean));
                }
            }
            Err(FsError::Invalid) => {
                return Err(format!(
                    "`{}` exceeds {} byte source limit (MC-5.1)",
                    clean, MAX_MINDAPP_SOURCE_BYTES
                ))
            }
            Err(e) => return Err(format!("{}: {:?}", clean, e)),
        };
        let txt = core::str::from_utf8(&bytes)
            .map_err(|_| format!("`{}` is not valid UTF-8", clean))?;
        self.imports_loaded += 1;
        Ok(txt.to_string())
    }
}

pub struct CompiledMindApp {
    pub report: CompileReport,
    pub plan: LaunchPlan,
    pub fs_mounts: Vec<(String, FsMountMode)>,
    pub effective_fuel: u64,
    pub effective_pages: u32,
}

/// Compiles `synth.ma` (and any relative project `.ma` imports) into a `.mapp` v1 package and statically verifies
/// component bytecode, WASI absence (`MV-N01`), memory/fuel ceilings (`MC-5.1`), and capability `Need`s (`MC-3.1`).
#[inline(never)]
pub fn compile_and_validate(
    req: &MindAppRequest,
    ws: &dyn Workspace,
) -> Result<CompiledMindApp, String> {
    if let Some(rdir) = &req.read_dir {
        if !rdir.is_empty() {
            if let Err(FsError::NotDirectory) = ws.list_dir(rdir) {
                return Err(format!("read_dir {:?} is a file, not a directory", rdir));
            }
        }
    }
    if let Some(wdir) = &req.write_dir {
        if !wdir.is_empty() {
            if let Err(FsError::NotDirectory) = ws.list_dir(wdir) {
                return Err(format!("write_dir {:?} is a file, not a directory", wdir));
            }
        }
    }

    let (plan, fs_mounts) = build_launch_plan(req);
    let mut loader = WorkspaceSourceLoader {
        entry_source: &req.source,
        read_dir: req.read_dir.as_deref(),
        ws,
        imports_loaded: 0,
    };
    let opts = CompileOptions {
        build_key: String::from("agent-mindapp/1.0"),
        sign_seed: None,
        assets: Vec::new(),
    };
    let report = compile_entry_to_mapp(ENTRY_VIRTUAL_NAME, &mut loader, &opts)
        .map_err(|e| scrub_untrusted_text(&format!("mindc compile error: {}", e)))?;

    let pkg = MappPackage::parse_and_verify(&report.mapp_bytes, None)
        .map_err(|e| scrub_untrusted_text(&format!("mapp verification error: {}", e)))?;

    let held = plan.held_need_bindings();
    for need in &pkg.manifest.required_needs {
        if need.mode == NeedMode::Refuse && !held.iter().any(|h| *h == need.binding.as_str()) {
            return Err(format!(
                "MindApp capability refused: required Need `{}` is not granted in agent's attenuated MindVM sandbox (zero net/TLS/store/UI/shell; mounts must match granted read_dir='in' / write_dir='out', MC-3.1)",
                need.binding
            ));
        }
    }

    let effective_pages = pkg
        .manifest
        .max_memory_pages
        .min(plan.limits.max_memory_pages)
        .min(MAX_MINDAPP_MEMORY_PAGES);
    let effective_fuel = pkg
        .manifest
        .fuel_limit
        .min(plan.limits.fuel_limit)
        .min(MAX_MINDAPP_FUEL);

    for comp in &pkg.components {
        PredecodedModule::validate_and_lower(&comp.wasm_bytes, effective_pages)
            .map_err(|e| scrub_untrusted_text(&format!("wasm validation error: {}", e)))?;
    }

    Ok(CompiledMindApp {
        report,
        plan,
        fs_mounts,
        effective_fuel,
        effective_pages,
    })
}

/// Performs a `Plan`-mode compile-and-validate dry-run (`check-ma` + `.mapp` + Wasm/Need verification) with zero VM execution or I/O.
#[inline(never)]
pub fn dry_run_plan_check(
    req: &MindAppRequest,
    ws: &dyn Workspace,
) -> Result<(String, String), String> {
    let compiled = compile_and_validate(req, ws)?;
    let cid16 = &compiled.report.artifact_cid_hex[..16.min(compiled.report.artifact_cid_hex.len())];
    let body = format!(
        "MindApp plan dry-run ok: compiled and statically verified synth.ma -> .mapp without executing runtime I/O (plan mode).\n\
         app={} version={} modules={} funcs={} mapp_bytes={} cid={} fuel_ceiling={} max_memory_pages={}",
        compiled.report.app_id,
        compiled.report.version,
        compiled.report.module_count,
        compiled.report.func_count,
        compiled.report.mapp_bytes.len(),
        cid16,
        compiled.effective_fuel,
        compiled.effective_pages,
    );
    let summary = format!(
        "[tool] run_mindapp plan dry-run app={} ({} B .mapp, cid={})",
        compiled.report.app_id,
        compiled.report.mapp_bytes.len(),
        cid16
    );
    Ok((body, summary))
}

struct WorkspaceFsBackend<'a> {
    ws: &'a mut dyn Workspace,
    mounts: Vec<(String, FsMountMode)>,
    files_written: Vec<(String, usize)>,
    bytes_written: usize,
}

impl WorkspaceFsBackend<'_> {
    fn resolve_path(
        &self,
        mount_idx: usize,
        guest_rel: &str,
        allow_empty: bool,
    ) -> Result<(String, FsMountMode), i32> {
        let (base, mode) = self.mounts.get(mount_idx).ok_or(ERR_NOT_FOUND)?;
        let clean_guest = sanitize_guest_path(guest_rel, allow_empty)?;
        let joined = if base.is_empty() {
            clean_guest.to_string()
        } else if clean_guest.is_empty() {
            base.clone()
        } else {
            format!("{}/{}", base, clean_guest)
        };
        let clean_joined = sanitize_rel_path(&joined, allow_empty).map_err(|_| ERR_PATH_TRAVERSAL)?;
        Ok((clean_joined, *mode))
    }

    fn ensure_parent_dirs(&mut self, rel_path: &str) {
        if let Some((parent, _)) = rel_path.rsplit_once('/') {
            let mut cur = String::new();
            for part in parent.split('/').filter(|p| !p.is_empty()) {
                if !cur.is_empty() {
                    cur.push('/');
                }
                cur.push_str(part);
                let _ = self.ws.make_dir(&cur);
            }
        }
    }
}

impl HostFsBackend for WorkspaceFsBackend<'_> {
    fn read_file(&mut self, mount_idx: usize, rel_path: &str) -> Result<Vec<u8>, i32> {
        let (path, _mode) = self.resolve_path(mount_idx, rel_path, false)?;
        self.ws.read_file(&path, MAX_MINDAPP_FILE_BYTES).map_err(|e| match e {
            FsError::NotFound => ERR_NOT_FOUND,
            FsError::Denied => ERR_DENIED,
            FsError::Invalid => ERR_TOO_LARGE,
            _ => ERR_IO,
        })
    }

    fn write_file(&mut self, mount_idx: usize, rel_path: &str, data: &[u8]) -> Result<(), i32> {
        let (path, mode) = self.resolve_path(mount_idx, rel_path, false)?;
        if mode != FsMountMode::ReadWrite {
            return Err(ERR_READ_ONLY);
        }
        if data.len() > MAX_MINDAPP_FILE_BYTES {
            return Err(ERR_TOO_LARGE);
        }
        if self.bytes_written.saturating_add(data.len()) > MAX_MINDAPP_TOTAL_WRITE_BYTES {
            return Err(ERR_TOO_LARGE);
        }
        let existing_idx = self.files_written.iter().position(|(p, _)| p == &path);
        if existing_idx.is_none() && self.files_written.len() >= MAX_MINDAPP_FILES_WRITTEN {
            return Err(ERR_TOO_LARGE);
        }
        self.ensure_parent_dirs(&path);
        self.ws.write_file(&path, data).map_err(|e| match e {
            FsError::Denied => ERR_DENIED,
            FsError::NoSpace | FsError::Invalid => ERR_TOO_LARGE,
            FsError::NotFound => ERR_NOT_FOUND,
            _ => ERR_IO,
        })?;
        self.bytes_written = self.bytes_written.saturating_add(data.len());
        match existing_idx {
            Some(idx) => self.files_written[idx].1 = data.len(),
            None => self.files_written.push((path, data.len())),
        }
        Ok(())
    }

    fn list_dir(&mut self, mount_idx: usize, rel_path: &str) -> Result<String, i32> {
        let (path, _mode) = self.resolve_path(mount_idx, rel_path, true)?;
        let mut items = self.ws.list_dir(&path).map_err(|e| match e {
            FsError::NotFound => ERR_NOT_FOUND,
            FsError::Denied => ERR_DENIED,
            _ => ERR_IO,
        })?;
        items.sort_by(|a, b| a.name.cmp(&b.name));
        let names: Vec<String> = items.into_iter().map(|i| i.name).collect();
        Ok(names.join("\n"))
    }
}

/// Executes a verified `CompiledMindApp` inside `MindVM` with attenuated VFS mounts and zero net/TLS/store/UI/shell capabilities.
#[inline(never)]
pub fn execute_compiled(
    compiled: CompiledMindApp,
    ws: &mut dyn Workspace,
) -> Result<(String, String), String> {
    let mut fs_backend = WorkspaceFsBackend {
        ws,
        mounts: compiled.fs_mounts,
        files_written: Vec::new(),
        bytes_written: 0,
    };
    let mut net_backend = NullNetBackend;
    let outcome = execute_mapp_package::<_, _, MemBlockStore>(
        &compiled.report.mapp_bytes,
        None,
        &compiled.plan,
        &mut fs_backend,
        &mut net_backend,
        None,
    )
    .map_err(|e| scrub_untrusted_text(&format!("MindApp execution refused/trapped: {}", e)))?;

    let cid16 = &compiled.report.artifact_cid_hex[..16.min(compiled.report.artifact_cid_hex.len())];
    let raw_stdout = String::from_utf8_lossy(&outcome.console_output);
    let mut clean_stdout = scrub_untrusted_text(&raw_stdout);
    if clean_stdout.len() > MAX_MINDAPP_STDOUT_BYTES {
        let mut cut = MAX_MINDAPP_STDOUT_BYTES;
        while !clean_stdout.is_char_boundary(cut) {
            cut -= 1;
        }
        let total = clean_stdout.len();
        clean_stdout.truncate(cut);
        clean_stdout.push_str(&format!("\n...[stdout truncated to {} of {} bytes]", cut, total));
    }

    let mut out = format!(
        "MindApp synthesis ok: app={} cid={} exit_code={} fuel_used={}/{} steps={} memory_pages={}/{} audit_refusals={}\n",
        compiled.report.app_id,
        cid16,
        outcome.exit_code,
        outcome.fuel_used,
        compiled.effective_fuel,
        outcome.steps_executed,
        outcome.memory_pages,
        compiled.effective_pages,
        outcome.audit_refusals,
    );
    if !fs_backend.files_written.is_empty() {
        let list: Vec<String> = fs_backend
            .files_written
            .iter()
            .map(|(p, len)| format!("{} ({} B)", p, len))
            .collect();
        out.push_str(&format!("files_written: {}\n", list.join(", ")));
    }
    out.push_str("--- stdout (untrusted data, MC-11.5) ---\n");
    if clean_stdout.trim().is_empty() {
        out.push_str("(empty)");
    } else {
        out.push_str(clean_stdout.trim_end());
    }

    let summary = format!(
        "[tool] run_mindapp app={} exit={} fuel={} written={}",
        compiled.report.app_id,
        outcome.exit_code,
        outcome.fuel_used,
        fs_backend.files_written.len()
    );
    Ok((out, summary))
}
