//! Thin wrapper around the `git` command line, the same approach TortoiseGit
//! takes on Windows (it drives git.exe for most operations).

use anyhow::{anyhow, bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Locate the git executable. Honour the user's setting, then common
/// macOS locations (Homebrew on Apple Silicon, Xcode CLT), then PATH.
pub fn git_exe() -> PathBuf {
    let s = crate::settings::Settings::load();
    if !s.git_path.trim().is_empty() {
        return PathBuf::from(s.git_path.trim());
    }
    for p in ["/opt/homebrew/bin/git", "/usr/local/bin/git", "/usr/bin/git"] {
        if Path::new(p).exists() {
            return PathBuf::from(p);
        }
    }
    PathBuf::from("git")
}

pub fn cmd(dir: &Path) -> Command {
    let mut c = Command::new(git_exe());
    c.current_dir(dir);
    c.env("GIT_TERMINAL_PROMPT", "0");
    c.env("LC_ALL", "C");
    c.stdin(Stdio::null());
    c
}

/// Run git and return stdout as raw bytes, failing with stderr on error.
pub fn run_raw(dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = cmd(dir)
        .args(args)
        .output()
        .with_context(|| format!("could not start git ({})", git_exe().display()))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        bail!("git {} failed: {}", args.join(" "), err);
    }
    Ok(out.stdout)
}

pub fn run(dir: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8_lossy(&run_raw(dir, args)?).to_string())
}

pub fn version() -> String {
    Command::new(git_exe())
        .arg("--version")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "git not found".into())
}

/// Directory that contains `p` (or `p` itself if it is a directory).
pub fn dir_of(p: &Path) -> PathBuf {
    if p.is_dir() {
        p.to_path_buf()
    } else {
        p.parent().map(|x| x.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
    }
}

pub fn repo_root(p: &Path) -> Result<PathBuf> {
    let d = dir_of(p);
    let s = run(&d, &["rev-parse", "--show-toplevel"])
        .map_err(|_| anyhow!("{} is not inside a git working tree", p.display()))?;
    Ok(PathBuf::from(s.trim()))
}

pub fn is_repo(p: &Path) -> bool {
    repo_root(p).is_ok()
}

/// Path of `p` relative to the repository root, using forward slashes.
pub fn rel_path(root: &Path, p: &Path) -> String {
    let abs = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    abs.strip_prefix(&root)
        .map(|r| r.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default()
}

pub fn current_branch(root: &Path) -> String {
    match run(root, &["symbolic-ref", "--short", "-q", "HEAD"]) {
        Ok(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => "HEAD (detached)".into(),
    }
}

pub fn has_head(root: &Path) -> bool {
    run(root, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok()
}

pub fn local_branches(root: &Path) -> Vec<String> {
    lines(run(root, &["for-each-ref", "--format=%(refname:short)", "refs/heads"]))
}

pub fn remote_branches(root: &Path) -> Vec<String> {
    lines(run(root, &["for-each-ref", "--format=%(refname:short)", "refs/remotes"]))
        .into_iter()
        .filter(|b| !b.ends_with("/HEAD"))
        .collect()
}

pub fn tags(root: &Path) -> Vec<String> {
    lines(run(root, &["tag", "--sort=-creatordate"]))
}

pub fn remotes(root: &Path) -> Vec<String> {
    lines(run(root, &["remote"]))
}

pub fn remote_url(root: &Path, remote: &str) -> String {
    run(root, &["remote", "get-url", remote]).map(|s| s.trim().to_string()).unwrap_or_default()
}

pub fn upstream(root: &Path) -> Option<(String, String)> {
    let s = run(root, &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]).ok()?;
    let s = s.trim();
    let (r, b) = s.split_once('/')?;
    Some((r.to_string(), b.to_string()))
}

pub fn config_get(root: Option<&Path>, scope: &str, key: &str) -> String {
    let dir = root.map(|p| p.to_path_buf()).unwrap_or_else(|| dirs::home_dir().unwrap_or_default());
    let mut args = vec!["config"];
    if !scope.is_empty() {
        args.push(scope);
    }
    args.push("--get");
    args.push(key);
    run(&dir, &args).map(|s| s.trim().to_string()).unwrap_or_default()
}

pub fn config_set(root: Option<&Path>, scope: &str, key: &str, value: &str) -> Result<()> {
    let dir = root.map(|p| p.to_path_buf()).unwrap_or_else(|| dirs::home_dir().unwrap_or_default());
    if value.is_empty() {
        let _ = run(&dir, &["config", scope, "--unset", key]);
        return Ok(());
    }
    run(&dir, &["config", scope, key, value]).map(|_| ())
}

fn lines(r: Result<String>) -> Vec<String> {
    r.map(|s| s.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------- status

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileStatus {
    Modified,
    Added,
    Deleted,
    Renamed,
    Copied,
    Unversioned,
    Conflicted,
    TypeChanged,
    Ignored,
}

impl FileStatus {
    pub fn label(&self) -> &'static str {
        match self {
            FileStatus::Modified => "Modified",
            FileStatus::Added => "Added",
            FileStatus::Deleted => "Deleted",
            FileStatus::Renamed => "Renamed",
            FileStatus::Copied => "Copied",
            FileStatus::Unversioned => "Unversioned",
            FileStatus::Conflicted => "Conflicted",
            FileStatus::TypeChanged => "Type changed",
            FileStatus::Ignored => "Ignored",
        }
    }
    pub fn is_versioned(&self) -> bool {
        !matches!(self, FileStatus::Unversioned | FileStatus::Ignored)
    }
}

#[derive(Clone, Debug)]
pub struct StatusEntry {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub staged: bool,
    pub added: Option<u32>,
    pub removed: Option<u32>,
}

impl StatusEntry {
    pub fn extension(&self) -> String {
        Path::new(&self.path)
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default()
    }
}

pub fn classify(x: u8, y: u8) -> FileStatus {
    match (x, y) {
        (b'?', b'?') => FileStatus::Unversioned,
        (b'!', b'!') => FileStatus::Ignored,
        (b'U', _) | (_, b'U') | (b'A', b'A') | (b'D', b'D') => FileStatus::Conflicted,
        (b'R', _) => FileStatus::Renamed,
        (b'C', _) => FileStatus::Copied,
        (b'A', _) => FileStatus::Added,
        (b'D', _) | (_, b'D') => FileStatus::Deleted,
        (b'T', _) | (_, b'T') => FileStatus::TypeChanged,
        _ => FileStatus::Modified,
    }
}

/// Working-tree status relative to HEAD, limited to `filter` paths (relative
/// to the root) unless empty.
pub fn status(root: &Path, filter: &[String], unversioned: bool, ignored: bool) -> Result<Vec<StatusEntry>> {
    let mut args: Vec<String> = vec!["status".into(), "--porcelain=v1".into(), "-z".into()];
    args.push(if unversioned { "--untracked-files=all".into() } else { "--untracked-files=no".into() });
    if ignored {
        args.push("--ignored".into());
    }
    args.push("--".into());
    args.extend(filter.iter().filter(|f| !f.is_empty()).cloned());
    let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let raw = run_raw(root, &a)?;
    let mut out = Vec::new();
    let mut parts = raw.split(|b| *b == 0).filter(|p| !p.is_empty());
    while let Some(p) = parts.next() {
        if p.len() < 4 {
            continue;
        }
        let (x, y) = (p[0], p[1]);
        let path = String::from_utf8_lossy(&p[3..]).to_string();
        let status = classify(x, y);
        let old_path = if x == b'R' || x == b'C' {
            parts.next().map(|o| String::from_utf8_lossy(o).to_string())
        } else {
            None
        };
        out.push(StatusEntry {
            path,
            old_path,
            status,
            staged: x != b' ' && x != b'?' && x != b'!',
            added: None,
            removed: None,
        });
    }
    // line counts, like TortoiseGit's "Lines added / removed" columns
    let base = if has_head(root) { "HEAD" } else { "" };
    let numstat = if base.is_empty() {
        run_raw(root, &["diff", "--cached", "--numstat", "-z"])
    } else {
        run_raw(root, &["diff", base, "--numstat", "-z"])
    };
    if let Ok(ns) = numstat {
        for (a, r, p) in parse_numstat(&ns) {
            if let Some(e) = out.iter_mut().find(|e| e.path == p) {
                e.added = a;
                e.removed = r;
            }
        }
    }
    for e in out.iter_mut().filter(|e| e.status == FileStatus::Unversioned) {
        if let Ok(t) = std::fs::read(root.join(&e.path)) {
            if !t.contains(&0) {
                e.added = Some(t.iter().filter(|b| **b == b'\n').count() as u32);
                e.removed = Some(0);
            }
        }
    }
    out.sort_by(|a, b| a.path.to_lowercase().cmp(&b.path.to_lowercase()));
    Ok(out)
}

/// Parse `--numstat -z` output into (added, removed, path).
fn parse_numstat(raw: &[u8]) -> Vec<(Option<u32>, Option<u32>, String)> {
    let mut res = Vec::new();
    let mut parts = raw.split(|b| *b == 0);
    while let Some(rec) = parts.next() {
        if rec.is_empty() {
            continue;
        }
        let s = String::from_utf8_lossy(rec).to_string();
        let mut f = s.splitn(3, '\t');
        let a = f.next().and_then(|x| x.trim().parse().ok());
        let r = f.next().and_then(|x| x.parse().ok());
        let mut p = f.next().unwrap_or("").to_string();
        if p.is_empty() {
            // rename: next two NUL-separated fields are old and new path
            let _old = parts.next();
            p = parts.next().map(|x| String::from_utf8_lossy(x).to_string()).unwrap_or_default();
        }
        res.push((a, r, p));
    }
    res
}

// ---------------------------------------------------------------- log

#[derive(Clone, Debug)]
pub struct Commit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub time: i64,
    pub subject: String,
    pub refs: Vec<RefLabel>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RefKind {
    Head,
    Local,
    Remote,
    Tag,
    Stash,
}

#[derive(Clone, Debug)]
pub struct RefLabel {
    pub name: String,
    pub kind: RefKind,
}

pub fn log(root: &Path, path: &str, all: bool, limit: usize, first_parent: bool) -> Result<Vec<Commit>> {
    if !has_head(root) {
        return Ok(vec![]);
    }
    let n = format!("-n{}", limit);
    let mut args = vec![
        "log",
        "--date-order",
        "--decorate=full",
        "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%s%x1f%D%x1e",
        n.as_str(),
    ];
    if all {
        args.push("--all");
    }
    if first_parent {
        args.push("--first-parent");
    }
    if !path.is_empty() {
        args.push("--");
        args.push(path);
    }
    let s = run(root, &args)?;
    let mut out = Vec::new();
    for rec in s.split('\x1e') {
        let rec = rec.trim_start_matches('\n');
        if rec.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = rec.split('\x1f').collect();
        if f.len() < 7 {
            continue;
        }
        out.push(Commit {
            hash: f[0].to_string(),
            parents: f[1].split_whitespace().map(|x| x.to_string()).collect(),
            author: f[2].to_string(),
            email: f[3].to_string(),
            time: f[4].parse().unwrap_or(0),
            subject: f[5].to_string(),
            refs: parse_refs(f[6]),
        });
    }
    Ok(out)
}

fn parse_refs(d: &str) -> Vec<RefLabel> {
    let mut v = Vec::new();
    for r in d.split(", ").map(|x| x.trim()).filter(|x| !x.is_empty()) {
        if let Some(b) = r.strip_prefix("HEAD -> refs/heads/") {
            v.push(RefLabel { name: b.into(), kind: RefKind::Head });
        } else if r == "HEAD" {
            v.push(RefLabel { name: "HEAD".into(), kind: RefKind::Head });
        } else if let Some(t) = r.strip_prefix("tag: refs/tags/") {
            v.push(RefLabel { name: t.into(), kind: RefKind::Tag });
        } else if let Some(b) = r.strip_prefix("refs/heads/") {
            v.push(RefLabel { name: b.into(), kind: RefKind::Local });
        } else if let Some(b) = r.strip_prefix("refs/remotes/") {
            if !b.ends_with("/HEAD") {
                v.push(RefLabel { name: b.into(), kind: RefKind::Remote });
            }
        } else if r.starts_with("refs/stash") {
            v.push(RefLabel { name: "stash".into(), kind: RefKind::Stash });
        }
    }
    v
}

pub fn full_message(root: &Path, hash: &str) -> String {
    run(root, &["show", "-s", "--format=Commit: %H%nParents: %P%nAuthor: %an <%ae>%nDate: %ad%nCommitter: %cn <%ce>%n%n%B", "--date=format:%Y-%m-%d %H:%M:%S", hash])
        .unwrap_or_default()
}

#[derive(Clone, Debug)]
pub struct ChangedFile {
    pub path: String,
    pub old_path: Option<String>,
    pub action: char,
    pub added: Option<u32>,
    pub removed: Option<u32>,
}

/// Files changed by `hash` (against its first parent).
pub fn commit_files(root: &Path, hash: &str) -> Vec<ChangedFile> {
    let raw = run_raw(root, &["diff-tree", "--root", "-r", "-M", "--no-commit-id", "--name-status", "-z", hash]).unwrap_or_default();
    let mut v = Vec::new();
    let mut parts = raw.split(|b| *b == 0).filter(|p| !p.is_empty());
    while let Some(st) = parts.next() {
        let st = String::from_utf8_lossy(st).to_string();
        let action = st.chars().next().unwrap_or('M');
        let first = parts.next().map(|x| String::from_utf8_lossy(x).to_string()).unwrap_or_default();
        let (old_path, path) = if action == 'R' || action == 'C' {
            let second = parts.next().map(|x| String::from_utf8_lossy(x).to_string()).unwrap_or_default();
            (Some(first), second)
        } else {
            (None, first)
        };
        v.push(ChangedFile { path, old_path, action, added: None, removed: None });
    }
    let ns = run_raw(root, &["diff-tree", "--root", "-r", "-M", "--no-commit-id", "--numstat", "-z", hash]).unwrap_or_default();
    for (a, r, p) in parse_numstat(&ns) {
        if let Some(e) = v.iter_mut().find(|e| e.path == p) {
            e.added = a;
            e.removed = r;
        }
    }
    v
}

/// Content of `path` at revision `rev`; `None` if it does not exist there.
pub fn show_file(root: &Path, rev: &str, path: &str) -> Option<Vec<u8>> {
    run_raw(root, &["show", &format!("{}:{}", rev, path)]).ok()
}

pub fn ahead_behind(root: &Path, local: &str, remote: &str) -> (Vec<Commit>, Vec<Commit>) {
    let range_out = format!("{}..{}", remote, local);
    let range_in = format!("{}..{}", local, remote);
    let f = |range: &str| -> Vec<Commit> {
        run(root, &["log", "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%s%x1f%x1e", range])
            .map(|s| {
                s.split('\x1e')
                    .filter_map(|rec| {
                        let rec = rec.trim_start_matches('\n');
                        let f: Vec<&str> = rec.split('\x1f').collect();
                        if f.len() < 6 {
                            return None;
                        }
                        Some(Commit {
                            hash: f[0].into(),
                            parents: vec![],
                            author: f[2].into(),
                            email: f[3].into(),
                            time: f[4].parse().unwrap_or(0),
                            subject: f[5].into(),
                            refs: vec![],
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    (f(&range_out), f(&range_in))
}

pub fn stash_list(root: &Path) -> Vec<String> {
    lines(run(root, &["stash", "list", "--format=%gd: %s"]))
}

pub fn recent_messages(root: &Path, n: usize) -> Vec<String> {
    lines(run(root, &["log", &format!("-n{}", n), "--format=%s"]))
}

pub fn last_message(root: &Path) -> String {
    run(root, &["log", "-1", "--format=%B"]).map(|s| s.trim_end().to_string()).unwrap_or_default()
}

pub fn short(hash: &str) -> &str {
    &hash[..hash.len().min(8)]
}

// ---------------------------------------------------------------- conflicts
//
// What TortoiseSVN gives you on a conflict: a Theirs / Mine / Merged editor,
// "Resolve using theirs / mine", and "Resolved". Git keeps the three versions
// in the index as stages 1 (base), 2 (ours) and 3 (theirs).

/// Absolute path of the repository's git directory (works for worktrees too).
pub fn git_dir(root: &Path) -> PathBuf {
    run(root, &["rev-parse", "--absolute-git-dir"])
        .map(|s| PathBuf::from(s.trim()))
        .unwrap_or_else(|_| root.join(".git"))
}

/// The multi-step operation that is waiting for conflicts to be resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    None,
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

impl Operation {
    pub fn label(&self) -> &'static str {
        match self {
            Operation::None => "",
            Operation::Merge => "Merge",
            Operation::Rebase => "Rebase",
            Operation::CherryPick => "Cherry-pick",
            Operation::Revert => "Revert",
        }
    }
    pub fn abort_args(&self) -> Option<Vec<String>> {
        let a: &[&str] = match self {
            Operation::None => return None,
            Operation::Merge => &["merge", "--abort"],
            Operation::Rebase => &["rebase", "--abort"],
            Operation::CherryPick => &["cherry-pick", "--abort"],
            Operation::Revert => &["revert", "--abort"],
        };
        Some(a.iter().map(|s| s.to_string()).collect())
    }
    pub fn continue_args(&self) -> Option<Vec<String>> {
        let a: &[&str] = match self {
            Operation::None | Operation::Merge => return None, // a merge is finished by committing
            Operation::Rebase => &["rebase", "--continue"],
            Operation::CherryPick => &["cherry-pick", "--continue"],
            Operation::Revert => &["revert", "--continue"],
        };
        Some(a.iter().map(|s| s.to_string()).collect())
    }
}

pub fn operation(root: &Path) -> Operation {
    let g = git_dir(root);
    if g.join("rebase-merge").is_dir() || g.join("rebase-apply").is_dir() {
        Operation::Rebase
    } else if g.join("MERGE_HEAD").exists() {
        Operation::Merge
    } else if g.join("CHERRY_PICK_HEAD").exists() {
        Operation::CherryPick
    } else if g.join("REVERT_HEAD").exists() {
        Operation::Revert
    } else {
        Operation::None
    }
}

/// Paths (relative to the root) that still have unresolved conflicts.
pub fn conflicted_paths(root: &Path) -> Vec<String> {
    let raw = run_raw(root, &["diff", "--name-only", "--diff-filter=U", "-z"]).unwrap_or_default();
    let mut v: Vec<String> = raw.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).to_string()).collect();
    v.sort();
    v.dedup();
    v
}

/// The three versions of a conflicted file. `None` means the file does not
/// exist on that side (for example it was deleted there).
#[derive(Default, Clone)]
pub struct ConflictStages {
    pub base: Option<Vec<u8>>,
    pub ours: Option<Vec<u8>>,
    pub theirs: Option<Vec<u8>>,
}

impl ConflictStages {
    pub fn is_binary(&self) -> bool {
        [&self.base, &self.ours, &self.theirs].iter().any(|s| s.as_ref().map(|b| b.contains(&0)).unwrap_or(false))
    }
}

pub fn conflict_stages(root: &Path, path: &str) -> ConflictStages {
    let mut st = ConflictStages::default();
    let raw = run_raw(root, &["ls-files", "-u", "-z", "--", path]).unwrap_or_default();
    for rec in raw.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        // "<mode> <sha> <stage>\t<path>"
        let s = String::from_utf8_lossy(rec);
        let Some((meta, _)) = s.split_once('\t') else { continue };
        let f: Vec<&str> = meta.split_whitespace().collect();
        if f.len() < 3 {
            continue;
        }
        let blob = run_raw(root, &["cat-file", "blob", f[1]]).ok();
        match f[2] {
            "1" => st.base = blob,
            "2" => st.ours = blob,
            "3" => st.theirs = blob,
            _ => {}
        }
    }
    st
}

/// True if `data` still contains a complete set of conflict markers.
pub fn has_conflict_markers(data: &[u8]) -> bool {
    let s = String::from_utf8_lossy(data);
    let (mut start, mut mid) = (false, false);
    for l in s.lines() {
        if l.starts_with("<<<<<<<") {
            start = true;
            mid = false;
        } else if start && l.trim_end() == "=======" {
            mid = true;
        } else if start && mid && l.starts_with(">>>>>>>") {
            return true;
        }
    }
    false
}

/// During a rebase git's "ours" is the branch being rebased onto and "theirs"
/// is your own commit, so "mine" is swapped (TortoiseGit does the same).
pub fn mine_is_ours(op: Operation) -> bool {
    op != Operation::Rebase
}

fn first_line(p: &Path) -> String {
    std::fs::read_to_string(p).ok().and_then(|s| s.lines().next().map(|l| l.trim().to_string())).unwrap_or_default()
}

fn describe_commit(root: &Path, rev: &str) -> String {
    run(root, &["log", "-1", "--format=%h %s", rev]).map(|s| s.trim().to_string()).unwrap_or_else(|_| short(rev).to_string())
}

/// Human labels for (mine, theirs), e.g. ("main", "feature/login").
pub fn side_labels(root: &Path, op: Operation) -> (String, String) {
    let g = git_dir(root);
    let branch = current_branch(root);
    match op {
        Operation::Merge => {
            let msg = first_line(&g.join("MERGE_MSG"));
            // "Merge branch 'x' of url into y" / "Merge remote-tracking branch 'origin/x'" / "Merge commit 'abc'"
            let theirs = msg.split('\'').nth(1).map(|s| s.to_string()).unwrap_or_else(|| describe_commit(root, "MERGE_HEAD"));
            (branch, theirs)
        }
        Operation::Rebase => {
            let mine = describe_commit(root, "REBASE_HEAD");
            let onto = ["rebase-merge/onto", "rebase-apply/onto"].iter().map(|f| first_line(&g.join(f))).find(|s| !s.is_empty()).unwrap_or_default();
            let theirs = if onto.is_empty() { "upstream".to_string() } else { format!("upstream ({})", describe_commit(root, &onto)) };
            (format!("your commit {mine}"), theirs)
        }
        Operation::CherryPick => (branch, format!("cherry-picked {}", describe_commit(root, "CHERRY_PICK_HEAD"))),
        Operation::Revert => (branch, format!("revert of {}", describe_commit(root, "REVERT_HEAD"))),
        // stash pop/apply and other single-step commands
        Operation::None => (format!("{branch} (working tree)"), "stashed / incoming changes".to_string()),
    }
}

/// git commands that resolve `path` by taking one whole side, like
/// TortoiseSVN's "Resolve conflict using 'mine' / 'theirs'".
pub fn resolve_side_steps(root: &Path, path: &str, mine: bool) -> Vec<Vec<String>> {
    let op = operation(root);
    let use_ours = mine == mine_is_ours(op);
    let st = conflict_stages(root, path);
    let side = if use_ours { &st.ours } else { &st.theirs };
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
    if side.is_some() {
        vec![s(&["checkout", if use_ours { "--ours" } else { "--theirs" }, "--", path]), s(&["add", "--", path])]
    } else {
        // the chosen side deleted the file
        vec![s(&["rm", "-q", "--ignore-unmatch", "--", path])]
    }
}

/// Mark files as resolved, also when a file was deleted (git add -A stages that).
pub fn mark_resolved_args(paths: &[String]) -> Vec<String> {
    let mut a: Vec<String> = vec!["add".into(), "-A".into(), "--".into()];
    a.extend(paths.iter().cloned());
    a
}

/// Re-create the conflicted file with markers from the index stages
/// (diff3 style, so the common ancestor is shown too). Returns None for
/// binary files or when a side is missing.
pub fn merge_file_from_stages(root: &Path, st: &ConflictStages, labels: [&str; 3]) -> Option<Vec<u8>> {
    let (ours, theirs) = (st.ours.as_ref()?, st.theirs.as_ref()?);
    if st.is_binary() {
        return None;
    }
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("terrapin-merge-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).ok()?;
    let (o, b, t) = (dir.join("ours"), dir.join("base"), dir.join("theirs"));
    std::fs::write(&o, ours).ok()?;
    std::fs::write(&b, st.base.clone().unwrap_or_default()).ok()?;
    std::fs::write(&t, theirs).ok()?;
    let out = cmd(root)
        .args(["merge-file", "-p", "--diff3", "-L", labels[0], "-L", labels[1], "-L", labels[2]])
        .arg(&o)
        .arg(&b)
        .arg(&t)
        .output()
        .ok()?;
    let _ = std::fs::remove_dir_all(&dir);
    // exit code = number of conflicts (0..127); negative / >127 means an error
    match out.status.code() {
        Some(c) if (0..128).contains(&c) => Some(out.stdout),
        _ => None,
    }
}

// ---------------------------------------------------------------- blame

#[derive(Clone, Debug, Default)]
pub struct BlameCommit {
    pub author: String,
    pub time: i64,
    pub summary: String,
    /// file name in that commit (it may have been renamed since)
    pub filename: String,
    pub previous: Option<String>,
}

#[derive(Clone, Debug)]
pub struct BlameLine {
    pub hash: String,
    #[allow(dead_code)]
    pub orig_line: usize,
    pub text: String,
}

/// `git blame --porcelain`, parsed. `rev` empty = working tree.
pub fn blame(root: &Path, rev: &str, path: &str, ignore_ws: bool, follow_moves: bool) -> Result<(Vec<BlameLine>, std::collections::HashMap<String, BlameCommit>)> {
    let mut args = vec!["blame", "--porcelain"];
    if ignore_ws {
        args.push("-w");
    }
    if follow_moves {
        args.push("-M");
        args.push("-C");
    }
    if !rev.is_empty() {
        args.push(rev);
    }
    args.push("--");
    args.push(path);
    let raw = run(root, &args)?;
    let mut lines = vec![];
    let mut commits: std::collections::HashMap<String, BlameCommit> = Default::default();
    let mut cur = String::new();
    let mut orig = 0usize;
    for l in raw.lines() {
        if let Some(t) = l.strip_prefix('\t') {
            lines.push(BlameLine { hash: cur.clone(), orig_line: orig, text: t.to_string() });
            continue;
        }
        let mut f = l.split(' ');
        let first = f.next().unwrap_or("");
        if first.len() == 40 && first.chars().all(|c| c.is_ascii_hexdigit()) {
            cur = first.to_string();
            orig = f.next().and_then(|x| x.parse().ok()).unwrap_or(0);
            commits.entry(cur.clone()).or_default();
            continue;
        }
        let rest = l.splitn(2, ' ').nth(1).unwrap_or("").to_string();
        if let Some(c) = commits.get_mut(&cur) {
            match first {
                "author" => c.author = rest,
                "author-time" => c.time = rest.parse().unwrap_or(0),
                "summary" => c.summary = rest,
                "filename" => c.filename = rest,
                "previous" => c.previous = rest.split(' ').next().map(|s| s.to_string()),
                _ => {}
            }
        }
    }
    Ok((lines, commits))
}

/// Last commit that changed `path` (for "Diff with previous version").
pub fn last_change(root: &Path, path: &str) -> Option<String> {
    run(root, &["log", "-1", "--format=%H", "--", path]).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Entries of a tree: (path, is_dir, size) for everything under `rev`.
pub fn ls_tree(root: &Path, rev: &str) -> Result<Vec<(String, bool, Option<u64>)>> {
    let raw = run_raw(root, &["ls-tree", "-r", "-t", "-l", "-z", rev])?;
    let mut v = vec![];
    for rec in raw.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let s = String::from_utf8_lossy(rec);
        let Some((meta, path)) = s.split_once('\t') else { continue };
        let f: Vec<&str> = meta.split_whitespace().collect();
        if f.len() < 4 {
            continue;
        }
        let is_dir = f[1] == "tree";
        let is_sub = f[1] == "commit";
        let size = f[3].parse().ok();
        v.push((path.to_string() + if is_sub { " (submodule)" } else { "" }, is_dir, size));
    }
    Ok(v)
}
