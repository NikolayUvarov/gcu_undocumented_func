//! Isolated scratch workspace checkout, pinned `rust-toolchain.toml` check (`MC-9.1`),
//! symlink-safe change application (`MC-11.5`), build execution, and `351` channel publication (`650-DEV-0014`).

use crate::auth::hex_encode;
use crate::protocol::{ChangeOp, FileChange, JobState, JobStatus, SubmitRequest};
use crate::release_sign::{publish_volume, read_store_layout, SigningKeys};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};

pub const MAX_QUEUED_JOBS: usize = 32;

#[derive(Clone)]
pub struct BuilderConfig {
    pub data_dir: PathBuf,
    pub repo_dir: PathBuf,
    pub releases_dir: PathBuf,
    pub channel: String,
    pub keys: SigningKeys,
    /// Optional architecture base volumes (`x86_64 -> usb_root`, `aarch64 -> aarch64_root`) pre-copied into `<job>/volume`
    /// before `--builder-cmd` runs so fast incremental crate rebuilds produce complete signed slot images.
    pub base_volumes: BTreeMap<String, PathBuf>,
    /// Custom build shell command (`sh -c <cmd>`); when `None`, runs full `ARCH=<arch> ./02_build.sh` inside `<job>/work`.
    pub builder_cmd: Option<String>,
    pub build_jobs: usize,
}

struct QueueState {
    next_id: u64,
    jobs: BTreeMap<String, JobStatus>,
    pending: VecDeque<(String, SubmitRequest)>,
    shutdown: bool,
}

pub struct BuildEngine {
    cfg: BuilderConfig,
    state: Mutex<QueueState>,
    wake: Condvar,
}

impl BuildEngine {
    pub fn start(cfg: BuilderConfig) -> Result<Arc<Self>, String> {
        fs::create_dir_all(&cfg.data_dir).map_err(|e| format!("mkdir {}: {e}", cfg.data_dir.display()))?;
        fs::create_dir_all(&cfg.releases_dir).map_err(|e| format!("mkdir {}: {e}", cfg.releases_dir.display()))?;
        if !cfg.repo_dir.exists() {
            return Err(format!("--repo {} does not exist", cfg.repo_dir.display()));
        }
        let engine = Arc::new(Self {
            cfg,
            state: Mutex::new(QueueState {
                next_id: 1,
                jobs: BTreeMap::new(),
                pending: VecDeque::new(),
                shutdown: false,
            }),
            wake: Condvar::new(),
        });
        let worker_engine = engine.clone();
        std::thread::spawn(move || worker_loop(worker_engine));
        Ok(engine)
    }

    pub fn enqueue(&self, req: SubmitRequest) -> Result<JobStatus, (u16, &'static str, String)> {
        let mut st = self.state.lock().unwrap();
        if st.pending.len() >= MAX_QUEUED_JOBS {
            return Err((
                503,
                "queue_full",
                format!("build queue holds its limit of {MAX_QUEUED_JOBS} pending jobs (MC-5.2)"),
            ));
        }
        let job_id = format!("job-{:06}", st.next_id);
        st.next_id += 1;
        let status = JobStatus {
            job_id: job_id.clone(),
            state: JobState::Queued,
            arch: req.arch.clone(),
            base_commit: req.base_commit.clone(),
            patch_files: req.changes.len(),
            patch_bytes: req.total_patch_bytes,
            toolchain: String::new(),
            channel: self.cfg.channel.clone(),
            release_version: 0,
            manifest_sha256: String::new(),
            log_summary: "queued for isolated host build".into(),
        };
        st.jobs.insert(job_id.clone(), status.clone());
        st.pending.push_back((job_id, req));
        self.wake.notify_one();
        Ok(status)
    }

    pub fn get_job(&self, job_id: &str) -> Option<JobStatus> {
        self.state.lock().unwrap().jobs.get(job_id).cloned()
    }

    pub fn shutdown(&self) {
        let mut st = self.state.lock().unwrap();
        st.shutdown = true;
        self.wake.notify_all();
    }
}

fn worker_loop(engine: Arc<BuildEngine>) {
    loop {
        let next = {
            let mut st = engine.state.lock().unwrap();
            while st.pending.is_empty() && !st.shutdown {
                st = engine.wake.wait(st).unwrap();
            }
            if st.shutdown && st.pending.is_empty() {
                return;
            }
            st.pending.pop_front()
        };
        let Some((job_id, req)) = next else { continue };
        {
            let mut st = engine.state.lock().unwrap();
            if let Some(job) = st.jobs.get_mut(&job_id) {
                job.state = JobState::Building;
                job.log_summary = format!("checking out {} and running pinned build", req.base_commit);
            }
        }

        let outcome = execute_job(&engine.cfg, &job_id, &req);
        let mut st = engine.state.lock().unwrap();
        if let Some(job) = st.jobs.get_mut(&job_id) {
            match outcome {
                Ok((toolchain, version, manifest_sha256, summary)) => {
                    job.state = JobState::Ready;
                    job.toolchain = toolchain;
                    job.release_version = version;
                    job.manifest_sha256 = manifest_sha256;
                    job.log_summary = summary;
                }
                Err(why) => {
                    job.state = JobState::Failed;
                    job.log_summary = why;
                }
            }
        }
    }
}

fn execute_job(
    cfg: &BuilderConfig,
    job_id: &str,
    req: &SubmitRequest,
) -> Result<(String, u64, String, String), String> {
    let job_root = cfg.data_dir.join("jobs").join(job_id);
    let work_dir = job_root.join("work");
    let volume_dir = job_root.join("volume");
    if job_root.exists() {
        let _ = fs::remove_dir_all(&job_root);
    }
    fs::create_dir_all(&work_dir).map_err(|e| format!("mkdir work: {e}"))?;
    fs::create_dir_all(&volume_dir).map_err(|e| format!("mkdir volume: {e}"))?;

    // 1. Verify `base_commit` exists in `repo_dir` and extract clean tree via `git archive` (no hooks, no symlinks trusted).
    checkout_commit_archive(&cfg.repo_dir, &req.base_commit, &work_dir)?;

    // 2. Verify `rust-toolchain.toml` exists and pins an explicit toolchain channel (`MC-9.1`).
    let toolchain = verify_pinned_toolchain(&work_dir)?;

    // 3. Apply validated working-tree changes inside `work_dir` with symlink checks at every component (`MC-11.5`).
    apply_changes_confined(&work_dir, &req.changes)?;

    // 4. Seed `volume_dir` if `--base-volume <arch>=<dir>` was provided.
    if let Some(base_vol) = cfg.base_volumes.get(&req.arch) {
        copy_base_volume(base_vol, &volume_dir)?;
    }

    // 5. Run pinned builder command.
    let build_log = run_builder(cfg, &work_dir, &volume_dir, &req.arch, &req.base_commit, &toolchain)?;

    // 6. Compute deterministic inputs SHA-256 over `Cargo.lock`s in `work_dir` plus applied changes.
    let inputs_sha256 = compute_inputs_digest(&work_dir, &req.changes)?;
    let store_layout = read_store_layout(&work_dir)?;

    // 7. Sign volume (`350`) and publish into `351` HTTPS channel layout (`channels/<channel>`, `timestamps/<channel>`, `blobs/`).
    let (version, manifest_sha256) = publish_volume(
        &volume_dir,
        &cfg.releases_dir,
        &req.arch,
        &cfg.channel,
        &cfg.keys,
        &req.base_commit,
        &toolchain,
        &inputs_sha256,
        store_layout,
        None,
    )?;

    // Clean up temporary scratch worktree once blobs & manifests are published, keeping job log summary.
    let _ = fs::remove_dir_all(&job_root);

    let summary = format!(
        "built {} ({} change(s), {} bytes) with {} -> channel {} release {} (manifest {}) | {}",
        &req.base_commit[..12],
        req.changes.len(),
        req.total_patch_bytes,
        toolchain,
        cfg.channel,
        version,
        &manifest_sha256[..16],
        tail_summary(&build_log, 400),
    );
    Ok((toolchain, version, manifest_sha256, summary))
}

fn checkout_commit_archive(repo_dir: &Path, commit: &str, work_dir: &Path) -> Result<(), String> {
    let verify = Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .args(["rev-parse", "--verify", "--quiet", &format!("{commit}^{{commit}}")])
        .output()
        .map_err(|e| format!("failed to run git rev-parse: {e}"))?;
    if !verify.status.success() {
        return Err(format!("unknown base_commit {commit} in host repository"));
    }

    let mut archive = Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .args(["archive", "--format=tar", commit])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to spawn git archive: {e}"))?;

    let archive_out = archive.stdout.take().ok_or("missing git archive stdout")?;
    let tar = Command::new("tar")
        .args(["-xf", "-", "--no-same-owner", "--no-same-permissions", "-C"])
        .arg(work_dir)
        .stdin(Stdio::from(archive_out))
        .output()
        .map_err(|e| format!("failed to extract git archive with tar: {e}"))?;
    let arch_status = archive.wait().map_err(|e| format!("git archive wait: {e}"))?;
    if !arch_status.success() || !tar.status.success() {
        return Err(format!(
            "git archive extraction failed: {}",
            String::from_utf8_lossy(&tar.stderr).trim()
        ));
    }
    Ok(())
}

/// Verifies `rust-toolchain.toml` exists and pins a concrete toolchain version or dated nightly (`MC-9.1`).
pub fn verify_pinned_toolchain(work_dir: &Path) -> Result<String, String> {
    let path = work_dir.join("rust-toolchain.toml");
    let text = fs::read_to_string(&path)
        .map_err(|_| "rust-toolchain.toml is missing in checked-out tree (MC-9.1)".to_string())?;
    let mut channel = None;
    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if let Some(rest) = line.strip_prefix("channel") {
            let rest = rest.trim_start();
            if let Some(val) = rest.strip_prefix('=') {
                let val = val.trim().trim_matches('"').trim_matches('\'');
                if !val.is_empty() {
                    channel = Some(val.to_string());
                    break;
                }
            }
        }
    }
    let Some(ch) = channel else {
        return Err("rust-toolchain.toml names no 'channel = \"...\"' (MC-9.1)".into());
    };
    if matches!(ch.as_str(), "nightly" | "stable" | "beta") {
        return Err(format!(
            "rust-toolchain.toml channel '{ch}' is unpinned: a dated nightly or exact version is required (MC-9.1)"
        ));
    }
    if !ch.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')) {
        return Err("rust-toolchain.toml channel contains invalid characters (MC-9.1)".into());
    }
    Ok(ch)
}

fn ensure_no_symlink_along(work_dir: &Path, rel_path: &str) -> Result<PathBuf, String> {
    let mut cur = work_dir.to_path_buf();
    for seg in rel_path.split('/') {
        cur.push(seg);
        if let Ok(meta) = fs::symlink_metadata(&cur) {
            if meta.file_type().is_symlink() {
                return Err(format!("refused symlink at '{}' in worktree (MC-11.5)", rel_path));
            }
        }
    }
    Ok(cur)
}

pub fn apply_changes_confined(work_dir: &Path, changes: &[FileChange]) -> Result<(), String> {
    for change in changes {
        let target = ensure_no_symlink_along(work_dir, &change.path)?;
        match change.op {
            ChangeOp::Delete => {
                if target.exists() {
                    let meta = fs::symlink_metadata(&target).map_err(|e| format!("stat {}: {e}", change.path))?;
                    if !meta.is_file() {
                        return Err(format!("cannot delete non-regular-file path '{}'", change.path));
                    }
                    fs::remove_file(&target).map_err(|e| format!("remove {}: {e}", change.path))?;
                }
            }
            ChangeOp::Add | ChangeOp::Modify => {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent).map_err(|e| format!("mkdir parent of {}: {e}", change.path))?;
                }
                // Re-check after parent creation that target is not a directory or symlink.
                if let Ok(meta) = fs::symlink_metadata(&target) {
                    if meta.file_type().is_symlink() || meta.is_dir() {
                        return Err(format!("refused writing over directory or symlink '{}'", change.path));
                    }
                }
                let mut f = fs::File::create(&target).map_err(|e| format!("write {}: {e}", change.path))?;
                f.write_all(&change.content).map_err(|e| format!("write {}: {e}", change.path))?;
                f.sync_all().map_err(|e| format!("sync {}: {e}", change.path))?;
            }
        }
    }
    Ok(())
}

fn copy_base_volume(src: &Path, dst: &Path) -> Result<(), String> {
    copy_dir_filtered(src, src, dst)
}

fn copy_dir_filtered(root: &Path, cur: &Path, dst_root: &Path) -> Result<(), String> {
    for entry in fs::read_dir(cur).map_err(|e| format!("read_dir {}: {e}", cur.display()))? {
        let entry = entry.map_err(|e| format!("dir entry: {e}"))?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| format!("stat {}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let rel = path.strip_prefix(root).map_err(|_| "strip_prefix".to_string())?;
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if matches!(rel_str.as_str(), "MANIFEST" | "MANIFEST.SIG" | "KEYS")
            || (rel_str.starts_with("KEYS.") && !rel_str.contains('/'))
            || rel_str.starts_with("smoke-")
        {
            continue;
        }
        let target = dst_root.join(rel);
        if meta.is_dir() {
            fs::create_dir_all(&target).map_err(|e| format!("mkdir {}: {e}", target.display()))?;
            copy_dir_filtered(root, &path, dst_root)?;
        } else if meta.is_file() {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
            }
            fs::copy(&path, &target).map_err(|e| format!("copy {}: {e}", rel_str))?;
        }
    }
    Ok(())
}

fn run_builder(
    cfg: &BuilderConfig,
    work_dir: &Path,
    volume_dir: &Path,
    arch: &str,
    base_commit: &str,
    toolchain: &str,
) -> Result<String, String> {
    let jobs = cfg.build_jobs.max(1).to_string();
    match &cfg.builder_cmd {
        Some(cmd) => {
            let out = Command::new("sh")
                .arg("-c")
                .arg(cmd)
                .current_dir(work_dir)
                .env("MBUILD_WORK", work_dir)
                .env("MBUILD_VOLUME", volume_dir)
                .env("MBUILD_ARCH", arch)
                .env("MBUILD_BASE_COMMIT", base_commit)
                .env("MBUILD_TOOLCHAIN", toolchain)
                .env("CARGO_BUILD_JOBS", &jobs)
                .env("MIND_BUILD_JOBS", &jobs)
                .output()
                .map_err(|e| format!("failed to launch builder command: {e}"))?;
            let combined = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            if !out.status.success() {
                return Err(format!(
                    "builder command exited with {:?}: {}",
                    out.status.code(),
                    tail_summary(&combined, 800)
                ));
            }
            Ok(combined)
        }
        None => {
            let out = Command::new("bash")
                .arg("./02_build.sh")
                .current_dir(work_dir)
                .env("ARCH", arch)
                .env("CARGO_BUILD_JOBS", &jobs)
                .env("MIND_BUILD_JOBS", &jobs)
                .output()
                .map_err(|e| format!("failed to launch ./02_build.sh: {e}"))?;
            let combined = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            if !out.status.success() {
                return Err(format!(
                    "./02_build.sh exited with {:?}: {}",
                    out.status.code(),
                    tail_summary(&combined, 800)
                ));
            }
            let built_root = work_dir.join(if arch == "aarch64" { "aarch64_root" } else { "usb_root" });
            copy_base_volume(&built_root, volume_dir)?;
            Ok(combined)
        }
    }
}

fn compute_inputs_digest(work_dir: &Path, changes: &[FileChange]) -> Result<String, String> {
    let mut hasher = Sha256::new();
    let mut lock_entries = Vec::new();
    if let Ok(entries) = fs::read_dir(work_dir) {
        for e in entries.flatten() {
            let p = e.path().join("Cargo.lock");
            if p.is_file() {
                let rel = format!("{}/Cargo.lock", e.file_name().to_string_lossy());
                let bytes = fs::read(&p).map_err(|err| format!("read {rel}: {err}"))?;
                lock_entries.push((rel, hex_encode(&Sha256::digest(&bytes))));
            }
        }
    }
    lock_entries.sort();
    for (rel, digest) in lock_entries {
        hasher.update(format!("{rel} {digest}\n").as_bytes());
    }
    for c in changes {
        let sha = c.sha256.map(|d| hex_encode(&d)).unwrap_or_else(|| "deleted".into());
        hasher.update(format!("change {} {} {}\n", c.op.as_str(), c.path, sha).as_bytes());
    }
    Ok(hex_encode(&hasher.finalize()))
}

fn tail_summary(text: &str, max_chars: usize) -> String {
    let collapsed: String = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ; ");
    if collapsed.len() <= max_chars {
        collapsed
    } else {
        let mut start = collapsed.len() - max_chars;
        while !collapsed.is_char_boundary(start) {
            start += 1;
        }
        collapsed[start..].to_string()
    }
}
