//! Smaller dialogs: Add, Revert, Resolve, Remove, Rename, Ignore, Clean up,
//! Create repository, About and the password prompt used as GIT_ASKPASS.

use super::progress::Progress;
use super::{ok_cancel_help, title_for, Action, Dialog};
use crate::filelist::FileList;
use crate::git::{self, FileStatus};
use crate::style;
use egui::{RichText, TextEdit};
use std::path::PathBuf;

fn sv(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

// ================================================================== Add / Revert / Resolve

#[derive(Clone, Copy, PartialEq)]
pub enum FileAction {
    Add,
    Revert,
    Resolve,
}

pub struct FileActionDlg {
    root: PathBuf,
    filter: Vec<String>,
    action: FileAction,
    list: FileList,
    all: bool,
    include_ignored: bool,
    last_refresh: std::time::Instant,
    /// Resolve: files that still contain conflict markers, waiting for "mark anyway?"
    confirm_markers: Option<Vec<String>>,
    confirm_abort: bool,
    op: git::Operation,
}

impl FileActionDlg {
    pub fn new(root: PathBuf, filter: Vec<String>, action: FileAction) -> Self {
        let mut d = FileActionDlg {
            op: git::operation(&root),
            root,
            filter,
            action,
            list: FileList::new(vec![], true, |_| true),
            all: true,
            include_ignored: false,
            last_refresh: std::time::Instant::now(),
            confirm_markers: None,
            confirm_abort: false,
        };
        d.refresh();
        d
    }

    fn resolve_paths(&self, paths: Vec<String>) -> Action {
        Action::Replace(Box::new(Progress::new(self.root.clone(), "Resolve", vec![git::mark_resolved_args(&paths)])))
    }

    /// Resolve OK: warn first if any file still has <<<<<<< markers.
    fn try_resolve(&mut self, paths: Vec<String>) -> Action {
        let with_markers: Vec<String> = paths.iter().filter(|p| std::fs::read(self.root.join(p)).map(|d| git::has_conflict_markers(&d)).unwrap_or(false)).cloned().collect();
        if with_markers.is_empty() {
            self.resolve_paths(paths)
        } else {
            self.confirm_markers = Some(paths);
            Action::None
        }
    }

    fn refresh(&mut self) {
        self.last_refresh = std::time::Instant::now();
        self.op = git::operation(&self.root);
        let entries = git::status(&self.root, &self.filter, self.action == FileAction::Add, self.include_ignored && self.action == FileAction::Add).unwrap_or_default();
        let entries = entries
            .into_iter()
            .filter(|e| match self.action {
                FileAction::Add => matches!(e.status, FileStatus::Unversioned | FileStatus::Ignored),
                FileAction::Revert => e.status.is_versioned(),
                FileAction::Resolve => e.status == FileStatus::Conflicted,
            })
            .collect();
        self.list.set_entries(entries, |_| true);
    }
}

impl Dialog for FileActionDlg {
    fn title(&self) -> String {
        title_for(&self.root, match self.action {
            FileAction::Add => "Add",
            FileAction::Revert => "Revert",
            FileAction::Resolve => "Resolve",
        })
    }
    fn size(&self) -> [f32; 2] {
        [720.0, 460.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        if self.action == FileAction::Resolve {
            // pick up files resolved in the conflict editor or elsewhere
            if self.last_refresh.elapsed().as_secs_f32() > 2.0 && self.confirm_markers.is_none() {
                self.refresh();
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(2000));
            if let Some(paths) = self.confirm_markers.clone() {
                egui::Window::new("Resolve").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ui.ctx(), |ui| {
                    ui.label("These files still contain conflict markers (<<<<<<< ======= >>>>>>>):");
                    for p in paths.iter().filter(|p| std::fs::read(self.root.join(p)).map(|d| git::has_conflict_markers(&d)).unwrap_or(false)).take(8) {
                        ui.label(RichText::new(format!("  {p}")).color(crate::style::TEXT_ERROR));
                    }
                    ui.label("Mark them as resolved anyway? The markers would be committed.");
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if style::button(ui, "Mark as resolved").clicked() {
                            self.confirm_markers = None;
                            act = self.resolve_paths(paths.clone());
                        }
                        if style::button(ui, "Edit conflicts").clicked() {
                            self.confirm_markers = None;
                            if let Some(p) = paths.first() {
                                act = Action::Spawn(vec!["conflicteditor".into(), self.root.join(p).to_string_lossy().to_string()]);
                            }
                        }
                        if style::default_button(ui, "Cancel").clicked() {
                            self.confirm_markers = None;
                        }
                    });
                });
            }
            if self.confirm_abort {
                egui::Window::new("Abort").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ui.ctx(), |ui| {
                    ui.label(format!("Abort the {} and go back to the state before it started?\nConflict resolutions made so far will be lost.", self.op.label().to_lowercase()));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if style::destructive_button(ui, &format!("Abort {}", self.op.label())).clicked() {
                            self.confirm_abort = false;
                            if let Some(a) = self.op.abort_args() {
                                act = Action::Replace(Box::new(Progress::new(self.root.clone(), &format!("Abort {}", self.op.label()), vec![a])));
                            }
                        }
                        if style::default_button(ui, "Cancel").clicked() {
                            self.confirm_abort = false;
                        }
                    });
                });
            }
            if !matches!(act, Action::None) {
                return act;
            }
        }
        let (ok, cancel) = ok_cancel_help(ui, "fa_b", "OK", self.list.n_checked() > 0 && self.confirm_markers.is_none());
        if cancel {
            return Action::Close;
        }
        egui::CentralPanel::default().frame(egui::Frame::none()).show_inside(ui, |ui| {
            ui.label(match self.action {
                FileAction::Add => "Select the files you want to add:",
                FileAction::Revert => "Revert the following items to their state in HEAD (your local changes will be lost):",
                FileAction::Resolve => "Mark the following conflicted files as resolved:",
            });
            let h = ui.available_height() - 30.0;
            if self.action == FileAction::Resolve {
                ui.label(RichText::new("Double-click a file to edit its conflicts (Theirs / Mine / Merged).").color(egui::Color32::DARK_GRAY));
            }
            let h = if self.action == FileAction::Resolve { h - 50.0 } else { h };
            ui.allocate_ui(egui::vec2(ui.available_width(), h), |ui| {
                match self.list.ui(ui, "fa_list") {
                    // "Resolved" from the context menu of this very dialog
                    Some(crate::filelist::ListCmd::Resolve(ps)) if self.action == FileAction::Resolve => {
                        act = self.try_resolve(ps);
                    }
                    Some(c) => {
                        if crate::filelist::handle(ui, &self.root, c) {
                            self.refresh();
                        }
                    }
                    None => {}
                }
            });
            if self.action == FileAction::Resolve {
                let checked: Vec<String> = self.list.checked_entries().iter().map(|e| e.path.clone()).collect();
                ui.horizontal(|ui| {
                    let selected: Vec<String> = self.list.entries.iter().zip(&self.list.selected).filter(|(_, s)| **s).map(|(e, _)| e.path.clone()).collect();
                    let target = selected.first().cloned().or_else(|| checked.first().cloned());
                    if style::button_enabled(ui, target.is_some(), "Edit conflicts").clicked() {
                        if let Some(t) = target {
                            act = Action::Spawn(vec!["conflicteditor".into(), self.root.join(t).to_string_lossy().to_string()]);
                        }
                    }
                    if style::button_enabled(ui, !checked.is_empty(), "Use theirs for checked").on_hover_text("Resolve conflict using 'theirs'").clicked() {
                        act = Action::Replace(Box::new(super::conflict::resolve_progress(&self.root, &checked, false)));
                    }
                    if style::button_enabled(ui, !checked.is_empty(), "Use mine for checked").on_hover_text("Resolve conflict using 'mine'").clicked() {
                        act = Action::Replace(Box::new(super::conflict::resolve_progress(&self.root, &checked, true)));
                    }
                    if self.op != git::Operation::None {
                        ui.separator();
                        if style::button(ui, &format!("Abort {}...", self.op.label())).clicked() {
                            self.confirm_abort = true;
                        }
                    }
                });
                if self.list.entries.is_empty() {
                    ui.label(RichText::new("No conflicted files left.").color(crate::style::TEXT_SUCCESS));
                }
            }
            ui.horizontal(|ui| {
                if crate::style::checkbox(ui, &mut self.all, "Select / deselect all").changed() {
                    let v = self.all;
                    self.list.checked.iter_mut().for_each(|c| *c = v);
                }
                if self.action == FileAction::Add && crate::style::checkbox(ui, &mut self.include_ignored, "Include ignored files").changed() {
                    self.refresh();
                }
            });
        });
        if ok {
            let entries: Vec<_> = self.list.checked_entries().into_iter().cloned().collect();
            let paths: Vec<String> = entries.iter().map(|e| e.path.clone()).collect();
            let mut steps = vec![];
            match self.action {
                FileAction::Add => {
                    let mut a = sv(&["add", "-f", "--"]);
                    a.extend(paths);
                    steps.push(a);
                }
                FileAction::Resolve => {
                    return self.try_resolve(paths);
                }
                FileAction::Revert => {
                    let has_head = git::has_head(&self.root);
                    let mut all_paths = vec![];
                    for e in &entries {
                        all_paths.push(e.path.clone());
                        if let Some(o) = &e.old_path {
                            all_paths.push(o.clone());
                        }
                    }
                    if has_head {
                        let mut r = sv(&["reset", "-q", "--"]);
                        r.extend(all_paths.clone());
                        steps.push(r);
                        // restore everything that existed in HEAD; added files stay on disk as unversioned
                        let restorable: Vec<String> = entries
                            .iter()
                            .filter(|e| e.status != FileStatus::Added)
                            .flat_map(|e| std::iter::once(e.old_path.clone().unwrap_or_else(|| e.path.clone())))
                            .collect();
                        if !restorable.is_empty() {
                            let mut c = sv(&["checkout", "HEAD", "--"]);
                            c.extend(restorable);
                            steps.push(c);
                        }
                    } else {
                        let mut r = sv(&["rm", "--cached", "-q", "-r", "--"]);
                        r.extend(all_paths);
                        steps.push(r);
                    }
                }
            }
            return Action::Replace(Box::new(Progress::new(self.root.clone(), self.title().split(" - ").nth(1).unwrap_or("Git"), steps)));
        }
        act
    }
}

// ================================================================== Remove

pub struct RemoveDlg {
    root: PathBuf,
    paths: Vec<String>,
    keep_local: bool,
}

impl RemoveDlg {
    pub fn new(root: PathBuf, paths: Vec<String>) -> Self {
        RemoveDlg { root, paths, keep_local: false }
    }
}

impl Dialog for RemoveDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Delete")
    }
    fn size(&self) -> [f32; 2] {
        [520.0, 260.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let (ok, cancel) = ok_cancel_help(ui, "rm_b", "Delete", !self.paths.is_empty());
        if cancel {
            return Action::Close;
        }
        super::form_body(ui, |ui| {
            ui.label("Do you really want to delete these items from version control?");
            style::list_frame().show(ui, |ui| {
                ui.set_min_height(110.0);
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
                    for p in &self.paths {
                        ui.label(p);
                    }
                });
            });
            crate::style::checkbox(ui, &mut self.keep_local, "Keep local copies (only remove from the repository)");
        });
        if ok {
            let mut a = sv(&["rm", "-r"]);
            if self.keep_local {
                a.push("--cached".into());
            }
            a.push("--".into());
            a.extend(self.paths.clone());
            return Action::Replace(Box::new(Progress::new(self.root.clone(), "Delete", vec![a]).with_follow_up("Commit...", super::args("commit", &self.root, &[]))));
        }
        Action::None
    }
}

// ================================================================== Rename

pub struct RenameDlg {
    root: PathBuf,
    from: String,
    to: String,
}

impl RenameDlg {
    pub fn new(root: PathBuf, from: String) -> Self {
        let to = std::path::Path::new(&from).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        RenameDlg { root, from, to }
    }
}

impl Dialog for RenameDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Rename")
    }
    fn size(&self) -> [f32; 2] {
        [480.0, 150.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let (ok, cancel) = ok_cancel_help(ui, "rn_b", "OK", !self.to.trim().is_empty() && !self.from.is_empty());
        if cancel {
            return Action::Close;
        }
        super::form_body(ui, |ui| {
            ui.label(format!("Rename {}", self.from));
            ui.horizontal(|ui| {
                ui.label("New name:");
                let r = ui.add(TextEdit::singleline(&mut self.to).desired_width(360.0));
                r.request_focus();
            });
        });
        if ok || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let parent = std::path::Path::new(&self.from).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            let dest = if parent.is_empty() || self.to.contains('/') { self.to.trim().to_string() } else { format!("{}/{}", parent, self.to.trim()) };
            return Action::Replace(Box::new(Progress::new(self.root.clone(), "Rename", vec![sv(&["mv", "--", &self.from, &dest])])));
        }
        Action::None
    }
}

// ================================================================== Ignore

#[derive(PartialEq, Clone, Copy)]
enum IgnoreType {
    Name,
    Extension,
}
#[derive(PartialEq, Clone, Copy)]
enum IgnoreFile {
    Root,
    Containing,
    Exclude,
}

pub struct IgnoreDlg {
    root: PathBuf,
    paths: Vec<String>,
    kind: IgnoreType,
    file: IgnoreFile,
    recursive: bool,
    delete_from_index: bool,
}

impl IgnoreDlg {
    pub fn new(root: PathBuf, paths: Vec<String>) -> Self {
        IgnoreDlg { root, paths, kind: IgnoreType::Name, file: IgnoreFile::Root, recursive: false, delete_from_index: false }
    }
}

impl Dialog for IgnoreDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Ignore")
    }
    fn size(&self) -> [f32; 2] {
        [500.0, 320.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let (ok, cancel) = ok_cancel_help(ui, "ig_b", "OK", !self.paths.is_empty());
        if cancel {
            return Action::Close;
        }
        super::form_body(ui, |ui| {
            style::group_box(ui, "Ignore Type", |ui| {
                crate::style::radio_value(ui, &mut self.kind, IgnoreType::Name, "Ignore item(s) by name");
                crate::style::radio_value(ui, &mut self.kind, IgnoreType::Extension, "Ignore by extension (*.ext)");
                crate::style::checkbox(ui, &mut self.recursive, "Match recursively (in all subfolders)");
            });
            style::group_box(ui, "Ignore File", |ui| {
                crate::style::radio_value(ui, &mut self.file, IgnoreFile::Root, ".gitignore in the repository root");
                crate::style::radio_value(ui, &mut self.file, IgnoreFile::Containing, ".gitignore in containing directories of items");
                crate::style::radio_value(ui, &mut self.file, IgnoreFile::Exclude, ".git/info/exclude");
            });
            crate::style::checkbox(ui, &mut self.delete_from_index, "Delete from index (git rm --cached) if versioned");
        });
        if ok {
            for p in &self.paths {
                let path = std::path::Path::new(p);
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let dir = path.parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default();
                let mut pattern = match self.kind {
                    IgnoreType::Name => name.clone(),
                    IgnoreType::Extension => path.extension().map(|e| format!("*.{}", e.to_string_lossy())).unwrap_or(name.clone()),
                };
                let (file, prefix) = match self.file {
                    IgnoreFile::Root => (self.root.join(".gitignore"), dir.clone()),
                    IgnoreFile::Containing => (self.root.join(&dir).join(".gitignore"), String::new()),
                    IgnoreFile::Exclude => (self.root.join(".git/info/exclude"), dir.clone()),
                };
                if !self.recursive {
                    pattern = if prefix.is_empty() { format!("/{pattern}") } else { format!("/{prefix}/{pattern}") };
                }
                let mut content = std::fs::read_to_string(&file).unwrap_or_default();
                if !content.lines().any(|l| l.trim() == pattern) {
                    if !content.is_empty() && !content.ends_with('\n') {
                        content.push('\n');
                    }
                    content.push_str(&pattern);
                    content.push('\n');
                    if let Some(d) = file.parent() {
                        let _ = std::fs::create_dir_all(d);
                    }
                    let _ = std::fs::write(&file, content);
                }
                if self.delete_from_index {
                    let _ = git::run(&self.root, &["rm", "-r", "--cached", "-q", "--ignore-unmatch", "--", p]);
                }
            }
            return Action::Close;
        }
        Action::None
    }
}

// ================================================================== Clean up

pub struct CleanupDlg {
    root: PathBuf,
    untracked: bool,
    ignored: bool,
    dirs: bool,
    dry_run: bool,
    gc: bool,
    prune: bool,
}

impl CleanupDlg {
    pub fn new(root: PathBuf) -> Self {
        CleanupDlg { root, untracked: true, ignored: false, dirs: true, dry_run: true, gc: false, prune: false }
    }
}

impl Dialog for CleanupDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Clean up")
    }
    fn size(&self) -> [f32; 2] {
        [480.0, 330.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let (ok, cancel) = ok_cancel_help(ui, "cl_b", "OK", true);
        if cancel {
            return Action::Close;
        }
        super::form_body(ui, |ui| {
            style::group_box(ui, "Clean Type", |ui| {
                if crate::style::radio(ui, self.untracked && !self.ignored, "Remove untracked files, keep ignored ones").clicked() {
                    self.untracked = true;
                    self.ignored = false;
                }
                if crate::style::radio(ui, !self.untracked && self.ignored, "Remove ignored files only").clicked() {
                    self.untracked = false;
                    self.ignored = true;
                }
                if crate::style::radio(ui, self.untracked && self.ignored, "Remove untracked and ignored files").clicked() {
                    self.untracked = true;
                    self.ignored = true;
                }
                crate::style::checkbox(ui, &mut self.dirs, "Remove untracked directories");
                crate::style::checkbox(ui, &mut self.dry_run, "Dry run (only list what would be removed)");
            });
            style::group_box(ui, "Repository maintenance", |ui| {
                crate::style::checkbox(ui, &mut self.gc, "Run git gc (compress the repository)");
                crate::style::checkbox(ui, &mut self.prune, "Prune remote-tracking branches (git remote prune)");
            });
        });
        if ok {
            let mut steps = vec![];
            let mut a = sv(&["clean"]);
            a.push(if self.dry_run { "-n".into() } else { "-f".into() });
            if self.dirs {
                a.push("-d".into());
            }
            match (self.untracked, self.ignored) {
                (true, true) => a.push("-x".into()),
                (false, true) => a.push("-X".into()),
                _ => {}
            }
            steps.push(a);
            if self.gc {
                steps.push(sv(&["gc"]));
            }
            if self.prune {
                for r in git::remotes(&self.root) {
                    steps.push(sv(&["remote", "prune", &r]));
                }
            }
            return Action::Replace(Box::new(Progress::new(self.root.clone(), "Clean up", steps)));
        }
        Action::None
    }
}

// ================================================================== Create repository

pub struct InitDlg {
    dir: PathBuf,
    bare: bool,
    branch: String,
}

impl InitDlg {
    pub fn new(dir: PathBuf) -> Self {
        let branch = git::config_get(None, "--global", "init.defaultBranch");
        InitDlg { dir, bare: false, branch: if branch.is_empty() { "main".into() } else { branch } }
    }
}

impl Dialog for InitDlg {
    fn title(&self) -> String {
        format!("Git Create repository here - {}", crate::APP_NAME)
    }
    fn size(&self) -> [f32; 2] {
        [500.0, 210.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let (ok, cancel) = ok_cancel_help(ui, "in_b", "OK", true);
        if cancel {
            return Action::Close;
        }
        super::form_body(ui, |ui| {
            ui.label(format!("Create a new repository in\n{}", self.dir.display()));
            ui.add_space(6.0);
            crate::style::checkbox(ui, &mut self.bare, "Make it Bare (No working directories)");
            ui.horizontal(|ui| {
                ui.label("Initial branch:");
                ui.add(TextEdit::singleline(&mut self.branch).desired_width(160.0));
            });
        });
        if ok {
            let mut a = sv(&["init"]);
            if self.bare {
                a.push("--bare".into());
            }
            if !self.branch.trim().is_empty() {
                a.push(format!("--initial-branch={}", self.branch.trim()));
            }
            a.push(".".into());
            return Action::Replace(Box::new(Progress::new(self.dir.clone(), "Create repository", vec![a]).with_follow_up("Commit...", super::args("commit", &self.dir, &[]))));
        }
        Action::None
    }
}

// ================================================================== About

pub struct About {
    git_version: String,
}

impl About {
    pub fn new() -> Self {
        About { git_version: git::version() }
    }
}

impl Dialog for About {
    fn title(&self) -> String {
        format!("About {}", crate::APP_NAME)
    }
    fn size(&self) -> [f32; 2] {
        [500.0, 320.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        super::bottom_bar(ui, "ab_b", |ui| {
            if style::default_button(ui, "OK").clicked() {
                act = Action::Close;
            }
            if style::button(ui, "Settings").clicked() {
                act = Action::SpawnAndClose(vec!["settings".into()]);
            }
        });
        super::form_body(ui, |ui| {
            ui.horizontal(|ui| {
                crate::dialogs::launcher::paint_logo(ui, 64.0);
                ui.vertical(|ui| {
                    ui.label(style::title(crate::APP_NAME, 20.0));
                    ui.label(format!("Version {} (macOS, {})", crate::VERSION, std::env::consts::ARCH));
                    ui.label(&self.git_version);
                });
            });
            ui.add_space(10.0);
            style::group_box(ui, "", |ui| {
                ui.label("A TortoiseGit-style Git client for macOS, written in Rust.");
                ui.label("Its dialogs follow the layout of TortoiseGit for Windows, so the TortoiseGit manual applies.");
                ui.add_space(4.0);
                ui.label(RichText::new("TortoiseGit is a separate project by the TortoiseGit team. TerrapinGit is not affiliated with it.").small().color(egui::Color32::DARK_GRAY));
                ui.add_space(4.0);
                ui.hyperlink_to("TortoiseGit manual", crate::HELP_URL);
            });
        });
        act
    }
}

// ================================================================== AskPass

/// Shown when git or ssh need a username, password, token or passphrase.
/// Prints the answer to stdout (that is how GIT_ASKPASS / SSH_ASKPASS work).
pub struct AskPass {
    prompt: String,
    value: String,
    secret: bool,
    yes_no: bool,
}

impl AskPass {
    pub fn new(prompt: String) -> Self {
        let lower = prompt.to_lowercase();
        let secret = lower.contains("password") || lower.contains("passphrase") || lower.contains("token") || lower.contains("pin");
        let yes_no = lower.contains("(yes/no");
        super::set_exit_code(1);
        AskPass { prompt, value: String::new(), secret, yes_no }
    }
    fn answer(&self, v: &str) -> Action {
        println!("{v}");
        super::set_exit_code(0);
        Action::Close
    }
}

impl Dialog for AskPass {
    fn title(&self) -> String {
        format!("{} - Password prompt", crate::APP_NAME)
    }
    fn size(&self) -> [f32; 2] {
        [520.0, 190.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        if self.yes_no {
            let mut act = Action::None;
            super::bottom_bar(ui, "ap_b", |ui| {
                if style::default_button(ui, "Yes").clicked() {
                    act = self.answer("yes");
                }
                if style::button(ui, "No").clicked() {
                    act = self.answer("no");
                }
            });
            super::form_body(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| ui.add(egui::Label::new(&self.prompt).wrap()));
            });
            return act;
        }
        let (ok, cancel) = ok_cancel_help(ui, "ap_b", "OK", true);
        if cancel {
            return Action::Close;
        }
        let mut enter = false;
        super::form_body(ui, |ui| {
            ui.add(egui::Label::new(self.prompt.trim()).wrap());
            ui.add_space(6.0);
            let r = ui.add(TextEdit::singleline(&mut self.value).password(self.secret).desired_width(f32::INFINITY));
            if !r.has_focus() && !r.lost_focus() {
                r.request_focus();
            }
            enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if self.secret {
                ui.label(RichText::new("Tip: git's osxkeychain credential helper can remember this for you.").small().color(egui::Color32::DARK_GRAY));
            }
        });
        if ok || enter {
            let v = self.value.clone();
            return self.answer(&v);
        }
        Action::None
    }
}
