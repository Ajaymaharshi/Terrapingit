//! Status agent for the Finder Sync extension.
//!
//! The Finder extension (Swift) must run in Apple's App Sandbox, so it cannot
//! run git or read your repositories itself. Instead it asks this small
//! background process, over a local TCP socket on 127.0.0.1, for:
//!   - file / folder status, used for the overlay badges
//!   - repository info (root, branch), used to build the context menu
//!   - "run" requests, which open a TerrapinGit dialog
//!
//! Protocol: one JSON object per line, one request per connection.
//!   {"op":"ping"}
//!   {"op":"status","paths":["/abs/a","/abs/b"]} -> {"statuses":{"/abs/a":"modified", ...}}
//!   {"op":"info","paths":["/abs/x"]}            -> {"repo":"/abs/root","branch":"main"}
//!   {"op":"run","cmd":"commit","paths":[...]}   -> {"ok":true}

use crate::git::{self, FileStatus};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const DEFAULT_PORT: u16 = 47823;
const CACHE_TTL: Duration = Duration::from_millis(1500);

/// Dialog commands the extension may open. Anything else (in particular
/// `exec`, which runs arbitrary git commands) is refused.
pub const ALLOWED_COMMANDS: &[&str] = &[
    "menu", "commit", "log", "diff", "repostatus", "pull", "fetch", "push", "sync", "switch", "branch", "tag", "merge", "add", "revert", "resolve", "remove", "rename", "ignore", "cleanup",
    "stashsave", "stashpop", "stashapply", "settings", "about", "clone", "init", "conflicteditor", "resolvemine", "resolvetheirs",
    "blame", "prevdiff", "udiff", "repobrowser", "export", "createpatch", "applypatch", "statistics", "subupdate",
];

pub fn port() -> u16 {
    std::env::var("TERRAPIN_AGENT_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT)
}

pub fn is_running() -> bool {
    request(&json!({"op":"ping"})).is_some()
}

/// Client helper (used by Settings to show whether the agent is up).
pub fn request(v: &Value) -> Option<Value> {
    let mut s = TcpStream::connect_timeout(&([127, 0, 0, 1], port()).into(), Duration::from_millis(300)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    s.write_all(format!("{v}\n").as_bytes()).ok()?;
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).ok()?;
    serde_json::from_str(&line).ok()
}

#[derive(Deserialize)]
struct Request {
    op: String,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    cmd: String,
}

struct RepoCache {
    at: Instant,
    /// exact relative path -> status
    entries: HashMap<String, FileStatus>,
    /// collapsed untracked/ignored directories ("build/") -> status
    dirs: Vec<(String, FileStatus)>,
}

#[derive(Default)]
pub struct StatusCache {
    repos: Mutex<HashMap<PathBuf, Arc<RepoCache>>>,
}

/// Find the working-tree root by walking up to a `.git` entry (no process spawn).
pub fn find_root(p: &Path) -> Option<PathBuf> {
    let start = if p.is_dir() { p } else { p.parent()? };
    for anc in start.ancestors() {
        if anc.file_name().map(|n| n == ".git").unwrap_or(false) {
            return None; // inside the .git directory itself
        }
        if anc.join(".git").exists() {
            return Some(anc.to_path_buf());
        }
    }
    None
}

/// Current branch, read straight from .git/HEAD.
pub fn head_branch(root: &Path) -> String {
    let mut gitdir = root.join(".git");
    if gitdir.is_file() {
        // worktree / submodule: "gitdir: <path>"
        if let Ok(s) = std::fs::read_to_string(&gitdir) {
            if let Some(p) = s.trim().strip_prefix("gitdir:") {
                let p = PathBuf::from(p.trim());
                gitdir = if p.is_absolute() { p } else { root.join(p) };
            }
        }
    }
    match std::fs::read_to_string(gitdir.join("HEAD")) {
        Ok(s) => s.trim().strip_prefix("ref: refs/heads/").map(|b| b.to_string()).unwrap_or_else(|| "HEAD (detached)".into()),
        Err(_) => String::new(),
    }
}

fn badge(s: Option<FileStatus>) -> &'static str {
    match s {
        None => "normal",
        Some(FileStatus::Modified) | Some(FileStatus::TypeChanged) => "modified",
        Some(FileStatus::Added) | Some(FileStatus::Copied) => "added",
        Some(FileStatus::Deleted) => "deleted",
        Some(FileStatus::Renamed) => "renamed",
        Some(FileStatus::Conflicted) => "conflicted",
        Some(FileStatus::Unversioned) => "unversioned",
        Some(FileStatus::Ignored) => "ignored",
    }
}

impl StatusCache {
    fn repo(&self, root: &Path) -> Arc<RepoCache> {
        if let Some(c) = self.repos.lock().unwrap().get(root) {
            if c.at.elapsed() < CACHE_TTL {
                return c.clone();
            }
        }
        // compute outside the lock so other repos are not blocked
        let c = Arc::new(compute(root));
        self.repos.lock().unwrap().insert(root.to_path_buf(), c.clone());
        c
    }

    /// Badge identifier for one absolute path, or "" when it is not in a working tree.
    pub fn status_of(&self, path: &Path) -> &'static str {
        let Some(root) = find_root(path) else { return "" };
        let rel = path.strip_prefix(&root).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
        if rel == ".git" || rel.starts_with(".git/") {
            return "";
        }
        let c = self.repo(&root);
        if rel.is_empty() {
            return badge(aggregate(c.entries.values().copied()));
        }
        if let Some(s) = c.entries.get(&rel) {
            return badge(Some(*s));
        }
        for (d, s) in &c.dirs {
            if rel == d.trim_end_matches('/') || rel.starts_with(d.as_str()) {
                return badge(Some(*s));
            }
        }
        if path.is_dir() {
            let prefix = format!("{rel}/");
            return badge(aggregate(c.entries.iter().filter(|(p, _)| p.starts_with(&prefix)).map(|(_, s)| *s)));
        }
        "normal"
    }
}

/// Folder status: conflicted beats modified; folders that only contain
/// unversioned or ignored files still count as unmodified (as in TortoiseGit).
fn aggregate(it: impl Iterator<Item = FileStatus>) -> Option<FileStatus> {
    let mut out = None;
    for s in it {
        match s {
            FileStatus::Conflicted => return Some(FileStatus::Conflicted),
            FileStatus::Unversioned | FileStatus::Ignored => {}
            _ => out = Some(FileStatus::Modified),
        }
    }
    out
}

fn compute(root: &Path) -> RepoCache {
    let mut entries = HashMap::new();
    let mut dirs = vec![];
    let raw = git::run_raw(root, &["status", "--porcelain=v1", "-z", "--untracked-files=normal", "--ignored"]).unwrap_or_default();
    let mut parts = raw.split(|b| *b == 0).filter(|p| !p.is_empty());
    while let Some(p) = parts.next() {
        if p.len() < 4 {
            continue;
        }
        let (x, y) = (p[0], p[1]);
        let path = String::from_utf8_lossy(&p[3..]).to_string();
        if x == b'R' || x == b'C' {
            parts.next(); // skip original path
        }
        let st = git::classify(x, y);
        if path.ends_with('/') {
            dirs.push((path, st));
        } else {
            entries.insert(path, st);
        }
    }
    RepoCache { at: Instant::now(), entries, dirs }
}

fn handle(cache: &StatusCache, req: Request) -> Value {
    match req.op.as_str() {
        "ping" => json!({"ok": true, "version": crate::VERSION}),
        "status" => {
            let mut m = serde_json::Map::new();
            for p in req.paths.iter().take(5000) {
                let s = cache.status_of(Path::new(p));
                if !s.is_empty() {
                    m.insert(p.clone(), Value::String(s.into()));
                }
            }
            json!({ "statuses": m })
        }
        "info" => {
            let p = req.paths.first().map(PathBuf::from).unwrap_or_default();
            match find_root(&p) {
                // "conflicted" lets the extension show Edit conflicts / Resolved at the top, as TortoiseSVN does
                Some(root) => json!({"repo": root.to_string_lossy(), "branch": head_branch(&root), "conflicted": cache.status_of(&p) == "conflicted"}),
                None => json!({"repo": Value::Null, "branch": ""}),
            }
        }
        "run" => {
            if !ALLOWED_COMMANDS.contains(&req.cmd.as_str()) {
                return json!({"ok": false, "error": "command not allowed"});
            }
            let paths: Vec<String> = req.paths.into_iter().filter(|p| Path::new(p).is_absolute() && Path::new(p).exists()).collect();
            let mut args = vec![req.cmd.clone()];
            args.extend(paths);
            crate::launch_gui(&args);
            json!({"ok": true})
        }
        _ => json!({"ok": false, "error": "unknown op"}),
    }
}

fn serve(cache: Arc<StatusCache>, stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let mut line = String::new();
    // cap request size at 4 MB
    if BufReader::new((&stream).take(4 << 20)).read_line(&mut line).is_err() {
        return;
    }
    let resp = match serde_json::from_str::<Request>(&line) {
        Ok(r) => handle(&cache, r),
        Err(_) => json!({"ok": false, "error": "bad request"}),
    };
    let mut w = &stream;
    let _ = w.write_all(format!("{resp}\n").as_bytes());
}

/// Run the agent in the foreground. Exits quietly if one is already running.
pub fn run() -> anyhow::Result<()> {
    let listener = match TcpListener::bind(("127.0.0.1", port())) {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            eprintln!("TerrapinGit agent is already running on port {}", port());
            return Ok(());
        }
        Err(e) => return Err(e.into()),
    };
    eprintln!("TerrapinGit agent listening on 127.0.0.1:{}", port());
    let cache = Arc::new(StatusCache::default());
    for s in listener.incoming().flatten() {
        let c = cache.clone();
        std::thread::spawn(move || serve(c, s));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(dir: &Path, args: &[&str]) {
        let o = std::process::Command::new("git").current_dir(dir).args(args).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }

    #[test]
    fn badges_for_files_and_folders() {
        let dir = std::env::temp_dir().join(format!("tgit-agent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src/deep")).unwrap();
        std::fs::create_dir_all(dir.join("docs")).unwrap();
        sh(&dir, &["init", "-q", "-b", "trunk"]);
        sh(&dir, &["config", "user.name", "T"]);
        sh(&dir, &["config", "user.email", "t@e.x"]);
        std::fs::write(dir.join("src/deep/a.rs"), "a").unwrap();
        std::fs::write(dir.join("docs/readme.md"), "r").unwrap();
        std::fs::write(dir.join(".gitignore"), "build/\n").unwrap();
        sh(&dir, &["add", "."]);
        sh(&dir, &["commit", "-qm", "init"]);
        std::fs::write(dir.join("src/deep/a.rs"), "changed").unwrap();
        std::fs::write(dir.join("new.txt"), "n").unwrap();
        std::fs::create_dir_all(dir.join("build")).unwrap();
        std::fs::write(dir.join("build/out.o"), "o").unwrap();
        std::fs::create_dir_all(dir.join("scratch")).unwrap();
        std::fs::write(dir.join("scratch/x"), "x").unwrap();

        let c = StatusCache::default();
        assert_eq!(c.status_of(&dir.join("src/deep/a.rs")), "modified");
        assert_eq!(c.status_of(&dir.join("src")), "modified");
        assert_eq!(c.status_of(&dir.join("src/deep")), "modified");
        assert_eq!(c.status_of(&dir.join("docs")), "normal");
        assert_eq!(c.status_of(&dir.join("docs/readme.md")), "normal");
        assert_eq!(c.status_of(&dir.join("new.txt")), "unversioned");
        assert_eq!(c.status_of(&dir.join("build")), "ignored");
        assert_eq!(c.status_of(&dir.join("build/out.o")), "ignored");
        assert_eq!(c.status_of(&dir.join("scratch/x")), "unversioned");
        assert_eq!(c.status_of(&dir), "modified");
        assert_eq!(c.status_of(&dir.join(".git/config")), "");
        assert_eq!(c.status_of(Path::new("/")), "");
        assert_eq!(head_branch(&dir), "trunk");

        // agent protocol round trip
        let r = handle(&c, Request { op: "info".into(), paths: vec![dir.join("src").to_string_lossy().into()], cmd: String::new() });
        assert_eq!(r["branch"], "trunk");
        assert_eq!(r["conflicted"], false);
        let r = handle(&c, Request { op: "run".into(), paths: vec![], cmd: "exec".into() });
        assert_eq!(r["ok"], false);
        std::fs::remove_dir_all(&dir).ok();
    }
}
