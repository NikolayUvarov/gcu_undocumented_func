//! Which requests a release carries (docs/hub/README.md 8.4, 100003-APP-0159): the releases a public channel offers,
//! each one's build commit from `releases/<version>/COMMIT` (100003-UPD-0053), the tasks closed in the repository's
//! `issues-done/` at that commit, and the landed requests whose task is among them, delivered by the hub itself.
//! The commit only links a release to its tasks; it is not trusted for anything else (MC-12.3).

use crate::event::Event;
use crate::hub::Hub;
use improve_proto::state::State;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

/// A release a public channel offers: its version, the first public channel that offers it, its build commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered { pub version: u64, pub channel: String, pub commit: String }

/// The release tree, its public channels, and the repository whose `issues-done/` names the tasks a commit closed.
pub struct Link {
    pub root: PathBuf,
    pub public: Vec<String>,
    pub repository: PathBuf,
    // The `issues-done/` names at each commit read: a commit's tree never changes.
    done: Mutex<HashMap<String, Vec<String>>>,
    // What was said once: a commit the repository lacks, a COMMIT that is not one.
    told: Mutex<HashSet<String>>,
}

impl Link {
    /// The tree at `root` and the repository at `repository`, which must be a git checkout.
    pub fn new(root: PathBuf, public: Vec<String>, repository: PathBuf) -> Result<Link, String> {
        let out = Command::new("git").arg("-C").arg(&repository).args(["rev-parse", "--git-dir"]).output()
            .map_err(|e| format!("--repository {}: git: {e}", repository.display()))?;
        if !out.status.success() { return Err(format!("--repository {}: not a git checkout", repository.display())); }
        let public = if public.is_empty() { vec![crate::updates::PUBLIC.to_string()] } else { public };
        Ok(Link { root, public, repository, done: Mutex::new(HashMap::new()), told: Mutex::new(HashSet::new()) })
    }

    /// The `issues-done/` file names at `commit`, read once.
    pub fn done_at(&self, commit: &str) -> Result<Vec<String>, String> {
        if let Some(names) = self.done.lock().unwrap().get(commit) { return Ok(names.clone()); }
        let names = done_at(&self.repository, commit)?;
        self.done.lock().unwrap().insert(commit.to_string(), names.clone());
        Ok(names)
    }

    /// The hub's moves for what the offered releases carry, oldest release first, and a line for each release that
    /// delivered requests or could not be read.
    pub fn events(&self, hub: &Hub, now: u64) -> (Vec<Event>, Vec<String>) {
        let (mut events, mut lines) = (Vec::new(), Vec::new());
        // Nothing landed with a task: nothing to read.
        if !hub.requests().iter().any(|r| r.state == State::Landed && !r.deleted && r.task.is_some()) { return (events, lines); }
        let (offered, problems) = offered(&self.root, &self.public);
        for p in problems { self.tell(&mut lines, p); }
        let mut taken = HashSet::new();
        for release in offered {
            let names = match self.done_at(&release.commit) {
                Ok(names) => names,
                Err(why) => { self.tell(&mut lines, format!("RELEASE {}: {why}", release.version)); continue }
            };
            let moves = hub.carried(now, &release.version.to_string(), &release.channel, &names, &taken);
            let ids: Vec<u64> = moves.iter().filter_map(|e| match e { Event::Moved { id, to: State::Delivered, .. } => Some(*id), _ => None }).collect();
            if !ids.is_empty() {
                let list: Vec<String> = ids.iter().map(|i| format!("#{i}")).collect();
                lines.push(format!("RELEASE {} ON {} CARRIES {}: DELIVERED (its commit {})", release.version, release.channel, list.join(" "), &release.commit[..12]));
            }
            taken.extend(ids);
            events.extend(moves);
        }
        (events, lines)
    }

    fn tell(&self, lines: &mut Vec<String>, line: String) {
        if self.told.lock().unwrap().insert(line.clone()) { lines.push(line); }
    }
}

/// The releases the public channels offer, oldest first: each version at or below a channel's, with a COMMIT of 40
/// hex digits; and what could not be read.
pub fn offered(root: &Path, public: &[String]) -> (Vec<Offered>, Vec<String>) {
    let mut problems = Vec::new();
    let mut tops: Vec<(String, u64)> = Vec::new();
    for channel in public {
        match channel_version(&root.join("channels").join(channel)) {
            Ok(v) => tops.push((channel.clone(), v)),
            Err(why) => problems.push(format!("CHANNELS/{channel}: {why}")),
        }
    }
    let mut versions: Vec<u64> = std::fs::read_dir(root.join("releases")).into_iter().flatten().flatten()
        .filter_map(|e| e.file_name().to_str().filter(|n| !n.is_empty() && n.len() <= 20 && n.bytes().all(|b| b.is_ascii_digit())).and_then(|n| n.parse().ok()))
        .collect();
    versions.sort_unstable();
    let mut out = Vec::new();
    for version in versions {
        let Some((channel, _)) = tops.iter().find(|(_, top)| version <= *top) else { continue };
        let path = root.join("releases").join(version.to_string()).join("COMMIT");
        let Ok(text) = std::fs::read_to_string(&path) else { continue }; // a release built from an unknown commit has none
        match commit_line(&text) {
            Some(commit) => out.push(Offered { version, channel: channel.clone(), commit }),
            None => problems.push(format!("RELEASE {version}: ITS COMMIT FILE IS NOT 40 HEX DIGITS AND A NEWLINE")),
        }
    }
    (out, problems)
}

// The version a channel's file names: its first line, the channel's JSON.
fn channel_version(path: &Path) -> Result<u64, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{e}"))?;
    let line = text.lines().next().unwrap_or("");
    let value = improve_proto::json::parse(line).map_err(|e| format!("not a channel's line ({e:?})"))?;
    value.get("version").and_then(|v| v.as_int()).filter(|&v| v > 0).map(|v| v as u64).ok_or_else(|| "it names no version".to_string())
}

// A COMMIT file's commit: 40 lower-case hex digits and a newline.
fn commit_line(text: &str) -> Option<String> {
    let commit = text.strip_suffix('\n')?;
    (commit.len() == 40 && commit.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))).then(|| commit.to_string())
}

/// The file names in `issues-done/` at `commit` of the checkout at `repository`.
pub fn done_at(repository: &Path, commit: &str) -> Result<Vec<String>, String> {
    if commit_line(&format!("{commit}\n")).is_none() { return Err("not a commit".into()); }
    let out = Command::new("git").arg("-C").arg(repository).args(["ls-tree", "--name-only", "-z", commit, "--", "issues-done/"]).output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() { return Err(format!("ITS COMMIT {} IS NOT IN THE REPOSITORY (git fetch there)", &commit[..12])); }
    Ok(out.stdout.split(|&b| b == 0).filter_map(|n| std::str::from_utf8(n).ok()).filter_map(|n| n.strip_prefix("issues-done/"))
        .filter(|n| n.ends_with(".done")).map(String::from).collect())
}

/// Whether `names` hold the closed issue of `task`: `<task>.done`, or `<task>-<name>.done` whose name does not go on with
/// a track's code, so that a main task (`551`) is not taken for one of its tasks (`551-APP-0161-….done`).
pub fn closes(names: &[String], task: &str) -> bool {
    names.iter().any(|n| {
        let Some(rest) = n.strip_suffix(".done").and_then(|n| n.strip_prefix(task)) else { return false };
        rest.is_empty() || rest.strip_prefix('-').and_then(|r| r.bytes().next()).is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    })
}
