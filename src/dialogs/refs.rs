//! Create Branch, Create Tag, Switch/Checkout, Merge and Stash dialogs.

use super::progress::Progress;
use super::{ok_cancel_help, title_for, Action, Dialog};
use crate::git;
use crate::style;
use egui::TextEdit;
use std::path::PathBuf;

fn sv(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[derive(PartialEq, Clone, Copy)]
enum BaseKind {
    Head,
    Branch,
    Tag,
    Commit,
}

/// The "Base On" / "Switch To" / "From" group shared by several dialogs.
pub struct RefPicker {
    kind: BaseKind,
    branch: String,
    tag: String,
    commit: String,
    branches: Vec<String>,
    tags: Vec<String>,
    allow_head: bool,
}

impl RefPicker {
    pub fn new(root: &PathBuf, allow_head: bool, rev: Option<String>) -> Self {
        let mut branches = git::local_branches(root);
        branches.extend(git::remote_branches(root).into_iter().map(|b| format!("remotes/{b}")));
        let tags = git::tags(root);
        let cur = git::current_branch(root);
        let mut p = RefPicker {
            kind: if allow_head { BaseKind::Head } else { BaseKind::Branch },
            branch: branches.iter().find(|b| **b != cur).cloned().or_else(|| branches.first().cloned()).unwrap_or_default(),
            tag: tags.first().cloned().unwrap_or_default(),
            commit: String::new(),
            branches,
            tags,
            allow_head,
        };
        if let Some(r) = rev {
            p.kind = BaseKind::Commit;
            p.commit = r;
        }
        p
    }
    pub fn value(&self) -> String {
        match self.kind {
            BaseKind::Head => "HEAD".into(),
            BaseKind::Branch => self.branch.trim_start_matches("remotes/").to_string(),
            BaseKind::Tag => self.tag.clone(),
            BaseKind::Commit => self.commit.trim().to_string(),
        }
    }
    fn is_remote_branch(&self) -> bool {
        self.kind == BaseKind::Branch && self.branch.starts_with("remotes/")
    }
    pub fn ui(&mut self, ui: &mut egui::Ui, title: &str) {
        style::group_box(ui, title, |ui| {
            egui::Grid::new(title).num_columns(2).spacing([8.0, 8.0]).show(ui, |ui| {
                if self.allow_head {
                    crate::style::radio_value(ui, &mut self.kind, BaseKind::Head, "HEAD");
                    ui.label("");
                    ui.end_row();
                }
                crate::style::radio_value(ui, &mut self.kind, BaseKind::Branch, "Branch");
                ui.add_enabled_ui(self.kind == BaseKind::Branch, |ui| {
                    egui::ComboBox::from_id_salt(format!("{title}_b")).selected_text(self.branch.clone()).width(300.0).show_ui(ui, |ui| {
                        for b in &self.branches {
                            ui.selectable_value(&mut self.branch, b.clone(), b);
                        }
                    });
                });
                ui.end_row();
                crate::style::radio_value(ui, &mut self.kind, BaseKind::Tag, "Tag");
                ui.add_enabled_ui(self.kind == BaseKind::Tag, |ui| {
                    egui::ComboBox::from_id_salt(format!("{title}_t")).selected_text(self.tag.clone()).width(300.0).show_ui(ui, |ui| {
                        for t in &self.tags {
                            ui.selectable_value(&mut self.tag, t.clone(), t);
                        }
                    });
                });
                ui.end_row();
                crate::style::radio_value(ui, &mut self.kind, BaseKind::Commit, "Commit");
                ui.add_enabled(self.kind == BaseKind::Commit, TextEdit::singleline(&mut self.commit).desired_width(300.0).hint_text("SHA-1 or any revision"));
                ui.end_row();
            });
        });
    }
}

// ================================================================== Create Branch

pub struct BranchDlg {
    root: PathBuf,
    name: String,
    base: RefPicker,
    track: bool,
    force: bool,
    switch: bool,
    description: String,
}

impl BranchDlg {
    pub fn new(root: PathBuf, rev: Option<String>) -> Self {
        BranchDlg { base: RefPicker::new(&root, true, rev), root, name: String::new(), track: false, force: false, switch: true, description: String::new() }
    }
}

impl Dialog for BranchDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Create Branch")
    }
    fn size(&self) -> [f32; 2] {
        [520.0, 430.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let (ok, cancel) = ok_cancel_help(ui, "br_b", "OK", !self.name.trim().is_empty());
        if cancel {
            return Action::Close;
        }
        super::form_body(ui, |ui| {
            style::group_box(ui, "Branch", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Branch");
                    ui.add(TextEdit::singleline(&mut self.name).desired_width(380.0));
                });
            });
            self.base.ui(ui, "Base On");
            style::group_box(ui, "Options", |ui| {
                ui.horizontal(|ui| {
                    crate::style::checkbox(ui, &mut self.track, "Track");
                    crate::style::checkbox(ui, &mut self.force, "Force");
                    crate::style::checkbox(ui, &mut self.switch, "Switch to new branch");
                });
            });
            style::group_box(ui, "Description", |ui| {
                ui.add(TextEdit::multiline(&mut self.description).desired_rows(2).desired_width(f32::INFINITY));
            });
        });
        if ok {
            let name = self.name.trim().to_string();
            let mut a = sv(&["branch"]);
            if self.track || self.base.is_remote_branch() {
                a.push("--track".into());
            }
            if self.force {
                a.push("-f".into());
            }
            a.push(name.clone());
            a.push(self.base.value());
            let mut steps = vec![a];
            if !self.description.trim().is_empty() {
                steps.push(sv(&["config", &format!("branch.{name}.description"), self.description.trim()]));
            }
            if self.switch {
                steps.push(sv(&["checkout", &name]));
            }
            return Action::Replace(Box::new(Progress::new(self.root.clone(), "Create Branch", steps)));
        }
        Action::None
    }
}

// ================================================================== Create Tag

pub struct TagDlg {
    root: PathBuf,
    name: String,
    base: RefPicker,
    force: bool,
    sign: bool,
    message: String,
}

impl TagDlg {
    pub fn new(root: PathBuf, rev: Option<String>) -> Self {
        TagDlg { base: RefPicker::new(&root, true, rev), root, name: String::new(), force: false, sign: false, message: String::new() }
    }
}

impl Dialog for TagDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Create Tag")
    }
    fn size(&self) -> [f32; 2] {
        [520.0, 520.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let (ok, cancel) = ok_cancel_help(ui, "tag_b", "OK", !self.name.trim().is_empty());
        if cancel {
            return Action::Close;
        }
        super::form_body(ui, |ui| {
            style::group_box(ui, "Tag", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Tag");
                    ui.add(TextEdit::singleline(&mut self.name).desired_width(380.0));
                });
            });
            self.base.ui(ui, "Base On");
            style::group_box(ui, "Options", |ui| {
                ui.horizontal(|ui| {
                    crate::style::checkbox(ui, &mut self.force, "Force");
                    crate::style::checkbox(ui, &mut self.sign, "Sign");
                });
            });
            style::group_box(ui, "Message", |ui| {
                ui.add(TextEdit::multiline(&mut self.message).desired_rows(4).desired_width(f32::INFINITY));
            });
        });
        if ok {
            let mut a = sv(&["tag"]);
            if self.force {
                a.push("-f".into());
            }
            if self.sign {
                a.push("-s".into());
            }
            if !self.message.trim().is_empty() || self.sign {
                a.push("-m".into());
                a.push(self.message.trim().into());
            }
            a.push(self.name.trim().into());
            a.push(self.base.value());
            return Action::Replace(Box::new(Progress::new(self.root.clone(), "Create Tag", vec![a]).with_follow_up("Push...", super::args("push", &self.root, &[]))));
        }
        Action::None
    }
}

// ================================================================== Switch / Checkout

pub struct SwitchDlg {
    root: PathBuf,
    target: RefPicker,
    create: bool,
    new_name: String,
    force: bool,
    track: bool,
    override_existing: bool,
    merge: bool,
}

impl SwitchDlg {
    pub fn new(root: PathBuf, rev: Option<String>) -> Self {
        SwitchDlg { target: RefPicker::new(&root, false, rev), root, create: false, new_name: String::new(), force: false, track: false, override_existing: false, merge: false }
    }
}

impl Dialog for SwitchDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Switch/Checkout")
    }
    fn size(&self) -> [f32; 2] {
        [520.0, 420.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        // checking out a remote branch implies creating a local tracking branch, as in TortoiseGit
        if self.target.is_remote_branch() && !self.create {
            self.create = true;
            self.track = true;
            self.new_name = self.target.branch.splitn(3, '/').nth(2).unwrap_or("").to_string();
        }
        let (ok, cancel) = ok_cancel_help(ui, "sw_b", "OK", !self.target.value().is_empty());
        if cancel {
            return Action::Close;
        }
        super::form_body(ui, |ui| {
            ui.label(format!("Current branch: {}", git::current_branch(&self.root)));
            self.target.ui(ui, "Switch To");
            style::group_box(ui, "Option", |ui| {
                ui.horizontal(|ui| {
                    crate::style::checkbox(ui, &mut self.create, "Create New Branch");
                    ui.add_enabled(self.create, TextEdit::singleline(&mut self.new_name).desired_width(240.0));
                });
                ui.horizontal(|ui| {
                    crate::style::checkbox(ui, &mut self.force, "Force");
                    crate::style::checkbox(ui, &mut self.track, "Track");
                    crate::style::checkbox(ui, &mut self.override_existing, "Override branch if exists");
                    crate::style::checkbox(ui, &mut self.merge, "Merge");
                });
            });
        });
        if ok {
            let mut a = sv(&["checkout"]);
            if self.force {
                a.push("-f".into());
            }
            if self.merge {
                a.push("--merge".into());
            }
            if self.create && !self.new_name.trim().is_empty() {
                a.push(if self.override_existing { "-B".into() } else { "-b".into() });
                a.push(self.new_name.trim().into());
                if self.track {
                    a.push("--track".into());
                }
            }
            a.push(self.target.value());
            return Action::Replace(Box::new(Progress::new(self.root.clone(), "Switch/Checkout", vec![a])));
        }
        Action::None
    }
}

// ================================================================== Merge

pub struct MergeDlg {
    root: PathBuf,
    from: RefPicker,
    squash: bool,
    no_ff: bool,
    no_commit: bool,
    log: bool,
    strategy: String,
    message: String,
}

impl MergeDlg {
    pub fn new(root: PathBuf) -> Self {
        let mut from = RefPicker::new(&root, false, None);
        if let Some((r, b)) = git::upstream(&root) {
            from.branch = format!("remotes/{r}/{b}");
        }
        MergeDlg { from, root, squash: false, no_ff: false, no_commit: false, log: false, strategy: "Default".into(), message: String::new() }
    }
}

impl Dialog for MergeDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Merge")
    }
    fn size(&self) -> [f32; 2] {
        [540.0, 520.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let (ok, cancel) = ok_cancel_help(ui, "mg_b", "OK", !self.from.value().is_empty());
        if cancel {
            return Action::Close;
        }
        super::form_body(ui, |ui| {
            ui.label(format!("Merge into: {}", git::current_branch(&self.root)));
            self.from.ui(ui, "From");
            style::group_box(ui, "Option", |ui| {
                ui.horizontal(|ui| {
                    crate::style::checkbox(ui, &mut self.squash, "Squash");
                    crate::style::checkbox(ui, &mut self.no_ff, "No Fast Forward");
                    crate::style::checkbox(ui, &mut self.no_commit, "No Commit");
                    crate::style::checkbox(ui, &mut self.log, "Log Message");
                });
                ui.horizontal(|ui| {
                    ui.label("Merge Strategy");
                    egui::ComboBox::from_id_salt("mg_strat").selected_text(self.strategy.clone()).show_ui(ui, |ui| {
                        for s in ["Default", "ort", "recursive", "resolve", "octopus", "ours", "subtree"] {
                            ui.selectable_value(&mut self.strategy, s.to_string(), s);
                        }
                    });
                });
            });
            style::group_box(ui, "Message", |ui| {
                ui.add(TextEdit::multiline(&mut self.message).desired_rows(4).desired_width(f32::INFINITY).hint_text("Leave empty for the default merge message"));
            });
        });
        if ok {
            let mut a = sv(&["merge", "--no-edit"]);
            if self.squash {
                a.push("--squash".into());
            }
            if self.no_ff {
                a.push("--no-ff".into());
            }
            if self.no_commit {
                a.push("--no-commit".into());
            }
            if self.log {
                a.push("--log".into());
            }
            if self.strategy != "Default" {
                a.push(format!("--strategy={}", self.strategy));
            }
            if !self.message.trim().is_empty() {
                a.push("-m".into());
                a.push(self.message.trim().into());
            }
            a.push(self.from.value());
            return Action::Replace(Box::new(Progress::new(self.root.clone(), "Merge", vec![a]).with_follow_up("Commit...", super::args("commit", &self.root, &[]))));
        }
        Action::None
    }
}

// ================================================================== Stash

pub struct StashSaveDlg {
    root: PathBuf,
    message: String,
    untracked: bool,
    all: bool,
    keep_index: bool,
}

impl StashSaveDlg {
    pub fn new(root: PathBuf) -> Self {
        StashSaveDlg { root, message: String::new(), untracked: false, all: false, keep_index: false }
    }
}

impl Dialog for StashSaveDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Stash")
    }
    fn size(&self) -> [f32; 2] {
        [460.0, 230.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let (ok, cancel) = ok_cancel_help(ui, "st_b", "OK", true);
        if cancel {
            return Action::Close;
        }
        super::form_body(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Message:");
                ui.add(TextEdit::singleline(&mut self.message).desired_width(340.0));
            });
            style::group_box(ui, "Options", |ui| {
                crate::style::checkbox(ui, &mut self.untracked, "Include untracked");
                crate::style::checkbox(ui, &mut self.all, "--all (includes ignored files)");
                crate::style::checkbox(ui, &mut self.keep_index, "Keep index");
            });
        });
        if ok {
            let mut a = sv(&["stash", "push"]);
            if self.untracked {
                a.push("--include-untracked".into());
            }
            if self.all {
                a.push("--all".into());
            }
            if self.keep_index {
                a.push("--keep-index".into());
            }
            if !self.message.trim().is_empty() {
                a.push("-m".into());
                a.push(self.message.trim().into());
            }
            return Action::Replace(Box::new(Progress::new(self.root.clone(), "Stash Save", vec![a])));
        }
        Action::None
    }
}

pub struct StashListDlg {
    root: PathBuf,
    stashes: Vec<String>,
    selected: usize,
    pop: bool,
}

impl StashListDlg {
    pub fn new(root: PathBuf, pop: bool) -> Self {
        StashListDlg { stashes: git::stash_list(&root), root, selected: 0, pop }
    }
}

impl Dialog for StashListDlg {
    fn title(&self) -> String {
        title_for(&self.root, if self.pop { "Stash Pop" } else { "Stash Apply" })
    }
    fn size(&self) -> [f32; 2] {
        [560.0, 340.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        super::bottom_bar(ui, "sl_b", |ui| {
            if style::button(ui, "Cancel").clicked() {
                act = Action::Close;
            }
            let en = !self.stashes.is_empty();
            if style::button_enabled(ui, en, "Drop").clicked() {
                let r = format!("stash@{{{}}}", self.selected);
                act = Action::Replace(Box::new(Progress::new(self.root.clone(), "Stash Drop", vec![sv(&["stash", "drop", &r])])));
            }
            if style::button_enabled(ui, en, "Apply").clicked() {
                let r = format!("stash@{{{}}}", self.selected);
                act = Action::Replace(Box::new(Progress::new(self.root.clone(), "Stash Apply", vec![sv(&["stash", "apply", &r])])));
            }
            if style::button_enabled(ui, en, "Pop").clicked() {
                let r = format!("stash@{{{}}}", self.selected);
                act = Action::Replace(Box::new(Progress::new(self.root.clone(), "Stash Pop", vec![sv(&["stash", "pop", &r])])));
            }
        });
        egui::CentralPanel::default().frame(style::list_frame().inner_margin(egui::Margin::same(4.0))).show_inside(ui, |ui| {
            if self.stashes.is_empty() {
                ui.centered_and_justified(|ui| ui.label("No stashes."));
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (i, s) in self.stashes.iter().enumerate() {
                    if ui.add(egui::SelectableLabel::new(self.selected == i, s)).clicked() {
                        self.selected = i;
                    }
                }
            });
        });
        act
    }
}
