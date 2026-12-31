//! Clone, Pull, Fetch, Push and Sync dialogs.

use super::progress::Progress;
use super::{args, ok_cancel_help, title_for, Action, Dialog};
use crate::git::{self, Commit};
use crate::settings::Settings;
use crate::style;
use egui::{RichText, TextEdit};
use std::path::PathBuf;

fn sv(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// Editable combo: text field + drop-down list of suggestions.
fn edit_combo(ui: &mut egui::Ui, id: &str, value: &mut String, items: &[String], width: f32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add(TextEdit::singleline(value).desired_width(width - 22.0));
        let resp = ui.add(egui::Button::new("▾").min_size(egui::vec2(22.0, 22.0)));
        let popup_id = ui.make_persistent_id(id);
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup_id));
        }
        egui::popup::popup_below_widget(ui, popup_id, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(width);
            egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                for it in items {
                    if ui.selectable_label(value == it, it).clicked() {
                        *value = it.clone();
                    }
                }
            });
        });
    });
}

fn combo(ui: &mut egui::Ui, id: &str, value: &mut String, items: &[String], width: f32) {
    egui::ComboBox::from_id_salt(id).selected_text(value.clone()).width(width).show_ui(ui, |ui| {
        for it in items {
            ui.selectable_value(value, it.clone(), it);
        }
    });
}

// ================================================================== Clone

pub struct CloneDlg {
    base_dir: PathBuf,
    url: String,
    dir: String,
    dir_edited: bool,
    depth_on: bool,
    depth: String,
    recursive: bool,
    bare: bool,
    no_checkout: bool,
    branch_on: bool,
    branch: String,
    origin_on: bool,
    origin: String,
    lfs: bool,
    recent: Vec<String>,
}

impl CloneDlg {
    pub fn new(base_dir: PathBuf, url: &str) -> Self {
        let s = Settings::load();
        let mut d = CloneDlg {
            dir: base_dir.to_string_lossy().to_string(),
            base_dir,
            url: url.to_string(),
            dir_edited: false,
            depth_on: false,
            depth: "1".into(),
            recursive: false,
            bare: false,
            no_checkout: false,
            branch_on: false,
            branch: String::new(),
            origin_on: false,
            origin: "origin".into(),
            lfs: false,
            recent: s.recent_urls,
        };
        d.update_dir();
        d
    }
    fn update_dir(&mut self) {
        if self.dir_edited {
            return;
        }
        let name = self.url.trim().trim_end_matches('/').rsplit(['/', ':']).next().unwrap_or("").trim_end_matches(".git").to_string();
        self.dir = if name.is_empty() { self.base_dir.to_string_lossy().to_string() } else { self.base_dir.join(name).to_string_lossy().to_string() };
    }
}

impl Dialog for CloneDlg {
    fn title(&self) -> String {
        format!("Git clone - {}", crate::APP_NAME)
    }
    fn size(&self) -> [f32; 2] {
        [640.0, 330.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        let ok_en = !self.url.trim().is_empty() && !self.dir.trim().is_empty();
        let (ok, cancel) = ok_cancel_help(ui, "clone_b", "OK", ok_en);
        if cancel {
            return Action::Close;
        }
        super::form_body(ui, |ui| {
            let w = ui.available_width() - 190.0;
            egui::Grid::new("clone_grid").num_columns(3).spacing([8.0, 8.0]).show(ui, |ui| {
                ui.label("URL:");
                let before = self.url.clone();
                edit_combo(ui, "clone_url", &mut self.url, &self.recent.clone(), w);
                if self.url != before {
                    self.update_dir();
                }
                if style::button(ui, "Browse...").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        self.url = p.to_string_lossy().to_string();
                        self.update_dir();
                    }
                }
                ui.end_row();
                ui.label("Directory:");
                if ui.add(TextEdit::singleline(&mut self.dir).desired_width(w)).changed() {
                    self.dir_edited = true;
                }
                if style::button(ui, "Browse...").clicked() {
                    if let Some(p) = rfd::FileDialog::new().set_directory(&self.base_dir).pick_folder() {
                        self.base_dir = p;
                        self.update_dir();
                    }
                }
                ui.end_row();
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                crate::style::checkbox(ui, &mut self.depth_on, "Depth");
                ui.add_enabled(self.depth_on, TextEdit::singleline(&mut self.depth).desired_width(50.0));
                ui.add_space(20.0);
                crate::style::checkbox(ui, &mut self.recursive, "Recursive");
                crate::style::checkbox(ui, &mut self.bare, "Clone into Bare Repo");
                crate::style::checkbox(ui, &mut self.no_checkout, "No Checkout");
            });
            ui.horizontal(|ui| {
                crate::style::checkbox(ui, &mut self.branch_on, "Branch");
                ui.add_enabled(self.branch_on, TextEdit::singleline(&mut self.branch).desired_width(140.0));
                ui.add_space(20.0);
                crate::style::checkbox(ui, &mut self.origin_on, "Origin Name");
                ui.add_enabled(self.origin_on, TextEdit::singleline(&mut self.origin).desired_width(110.0));
                ui.add_space(20.0);
                crate::style::checkbox(ui, &mut self.lfs, "LFS");
            });
            ui.add_space(6.0);
            style::group_box(ui, "Authentication", |ui| {
                ui.add(egui::Label::new(RichText::new("SSH keys are taken from ~/.ssh and the ssh-agent / macOS Keychain. HTTPS passwords and tokens are requested in a prompt window and can be stored by git's osxkeychain credential helper.").small().color(egui::Color32::DARK_GRAY)).wrap());
            });
        });
        if ok {
            let mut s = Settings::load();
            s.push_recent_url(self.url.trim());
            s.save();
            let mut a = sv(&["clone", "--progress", "-v"]);
            if self.depth_on {
                a.push("--depth".into());
                a.push(self.depth.trim().into());
            }
            if self.recursive {
                a.push("--recursive".into());
            }
            if self.bare {
                a.push("--bare".into());
            }
            if self.no_checkout {
                a.push("--no-checkout".into());
            }
            if self.branch_on && !self.branch.trim().is_empty() {
                a.push("--branch".into());
                a.push(self.branch.trim().into());
            }
            if self.origin_on && !self.origin.trim().is_empty() {
                a.push("--origin".into());
                a.push(self.origin.trim().into());
            }
            a.push(self.url.trim().into());
            a.push(self.dir.trim().into());
            let mut steps = vec![a];
            if self.lfs {
                steps.push(sv(&["-C", self.dir.trim(), "lfs", "pull"]));
            }
            let dir = PathBuf::from(self.dir.trim());
            let d = dir.to_string_lossy().to_string();
            let p = Progress::new(self.base_dir.clone(), "Clone", steps).with_follow_up("Show in Finder", sv(&["reveal", &d])).with_follow_up("Show Log", sv(&["log", &d]));
            act = Action::Replace(Box::new(p));
        }
        act
    }
}

// ================================================================== Pull / Fetch

pub struct PullDlg {
    root: PathBuf,
    fetch: bool,
    local_branch: String,
    use_url: bool,
    remote: String,
    url: String,
    remote_branch: String,
    remotes: Vec<String>,
    remote_branches: Vec<String>,
    squash: bool,
    no_commit: bool,
    no_ff: bool,
    ff_only: bool,
    rebase: bool,
    autostash: bool,
    prune: bool,
    tags: String,
    depth_on: bool,
    depth: String,
    signoff: bool,
}

impl PullDlg {
    pub fn new(root: PathBuf, fetch: bool) -> Self {
        let mut remotes = git::remotes(&root);
        if fetch && remotes.len() > 1 {
            remotes.insert(0, "- All -".into());
        }
        let up = git::upstream(&root);
        let remote = up.as_ref().map(|u| u.0.clone()).or_else(|| remotes.iter().find(|r| *r == "origin").cloned()).or_else(|| remotes.first().cloned()).unwrap_or_default();
        let local_branch = git::current_branch(&root);
        let remote_branch = up.map(|u| u.1).unwrap_or_else(|| if fetch { String::new() } else { local_branch.clone() });
        let rb = git::remote_branches(&root);
        PullDlg {
            local_branch,
            use_url: false,
            remote,
            url: String::new(),
            remote_branch,
            remotes,
            remote_branches: rb,
            squash: false,
            no_commit: false,
            no_ff: false,
            ff_only: false,
            rebase: false,
            autostash: false,
            prune: false,
            tags: "Default".into(),
            depth_on: false,
            depth: "1".into(),
            signoff: false,
            fetch,
            root,
        }
    }
}

impl Dialog for PullDlg {
    fn title(&self) -> String {
        title_for(&self.root, if self.fetch { "Fetch" } else { "Pull" })
    }
    fn size(&self) -> [f32; 2] {
        [560.0, if self.fetch { 330.0 } else { 390.0 }]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        let (ok, cancel) = ok_cancel_help(ui, "pull_b", "OK", true);
        if cancel {
            return Action::Close;
        }
        super::form_body(ui, |ui| {
            if !self.fetch {
                ui.horizontal(|ui| {
                    ui.label("Local Branch:");
                    ui.label(RichText::new(&self.local_branch).strong());
                });
            }
            style::group_box(ui, "Remote", |ui| {
                egui::Grid::new("pull_g").num_columns(3).spacing([8.0, 8.0]).show(ui, |ui| {
                    crate::style::radio_value(ui, &mut self.use_url, false, "Remote");
                    ui.add_enabled_ui(!self.use_url, |ui| combo(ui, "pull_remote", &mut self.remote, &self.remotes, 260.0));
                    if style::button(ui, "Manage").clicked() {
                        act = Action::Spawn(vec!["settings".into(), "--page".into(), "remote".into(), self.root.to_string_lossy().to_string()]);
                    }
                    ui.end_row();
                    crate::style::radio_value(ui, &mut self.use_url, true, "Arbitrary URL");
                    ui.add_enabled(self.use_url, TextEdit::singleline(&mut self.url).desired_width(260.0));
                    ui.end_row();
                    ui.label("Remote Branch:");
                    let mut list: Vec<String> = self.remote_branches.iter().filter(|b| b.starts_with(&format!("{}/", self.remote))).map(|b| b.splitn(2, '/').nth(1).unwrap_or("").to_string()).collect();
                    list.dedup();
                    edit_combo(ui, "pull_rb", &mut self.remote_branch, &list, 260.0);
                    ui.end_row();
                });
            });
            style::group_box(ui, "Options", |ui| {
                egui::Grid::new("pull_opts").num_columns(3).spacing([24.0, 6.0]).show(ui, |ui| {
                    if !self.fetch {
                        crate::style::checkbox(ui, &mut self.squash, "Squash");
                        crate::style::checkbox(ui, &mut self.no_commit, "No Commit");
                        crate::style::checkbox(ui, &mut self.no_ff, "No Fast Forward");
                        ui.end_row();
                        crate::style::checkbox(ui, &mut self.ff_only, "Fast Forward Only");
                        crate::style::checkbox(ui, &mut self.rebase, "Launch Rebase");
                        crate::style::checkbox(ui, &mut self.autostash, "AutoStash");
                        ui.end_row();
                    }
                    crate::style::checkbox(ui, &mut self.prune, "Prune");
                    ui.horizontal(|ui| {
                        crate::style::checkbox(ui, &mut self.depth_on, "Depth");
                        ui.add_enabled(self.depth_on, TextEdit::singleline(&mut self.depth).desired_width(40.0));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Tags:");
                        combo(ui, "pull_tags", &mut self.tags, &sv(&["Default", "No tags", "All tags"]), 90.0);
                    });
                    ui.end_row();
                    if !self.fetch {
                        crate::style::checkbox(ui, &mut self.signoff, "Add Signed-off-by");
                        ui.end_row();
                    }
                });
            });
        });
        if ok {
            let mut a = sv(&[if self.fetch { "fetch" } else { "pull" }, "--progress", "-v"]);
            if !self.fetch {
                if self.squash {
                    a.push("--squash".into());
                }
                if self.no_commit {
                    a.push("--no-commit".into());
                }
                if self.no_ff {
                    a.push("--no-ff".into());
                }
                if self.ff_only {
                    a.push("--ff-only".into());
                }
                a.push(if self.rebase { "--rebase".into() } else { "--no-rebase".into() });
                if self.autostash {
                    a.push("--autostash".into());
                }
                if self.signoff {
                    a.push("--signoff".into());
                }
            }
            if self.prune {
                a.push("--prune".into());
            }
            if self.depth_on {
                a.push(format!("--depth={}", self.depth.trim()));
            }
            match self.tags.as_str() {
                "No tags" => a.push("--no-tags".into()),
                "All tags" => a.push("--tags".into()),
                _ => {}
            }
            let target = if self.use_url { self.url.trim().to_string() } else { self.remote.clone() };
            if target == "- All -" {
                a.push("--all".into());
            } else {
                a.push(target);
                if !self.remote_branch.trim().is_empty() {
                    a.push(self.remote_branch.trim().into());
                }
            }
            let mut p = Progress::new(self.root.clone(), if self.fetch { "Fetch" } else { "Pull" }, vec![a]);
            if self.fetch {
                p = p.with_follow_up("Merge...", args("merge", &self.root, &[]));
            } else {
                p = p.with_follow_up("Push...", args("push", &self.root, &[]));
            }
            act = Action::Replace(Box::new(p));
        }
        act
    }
}

// ================================================================== Push

pub struct PushDlg {
    root: PathBuf,
    local: String,
    remote_branch: String,
    use_url: bool,
    remote: String,
    url: String,
    remotes: Vec<String>,
    locals: Vec<String>,
    force: bool,
    force_lease: bool,
    tags: bool,
    set_upstream: bool,
    all_branches: bool,
    all_remotes: bool,
    recurse: String,
}

impl PushDlg {
    pub fn new(root: PathBuf) -> Self {
        let local = git::current_branch(&root);
        let remotes = git::remotes(&root);
        let up = git::upstream(&root);
        let remote = up.as_ref().map(|u| u.0.clone()).or_else(|| remotes.iter().find(|r| *r == "origin").cloned()).or_else(|| remotes.first().cloned()).unwrap_or_default();
        let remote_branch = up.as_ref().map(|u| u.1.clone()).unwrap_or_else(|| local.clone());
        PushDlg {
            locals: git::local_branches(&root),
            set_upstream: up.is_none(),
            local,
            remote_branch,
            use_url: false,
            remote,
            url: String::new(),
            remotes,
            force: false,
            force_lease: true,
            tags: false,
            all_branches: false,
            all_remotes: false,
            recurse: "None".into(),
            root,
        }
    }
}

impl Dialog for PushDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Push")
    }
    fn size(&self) -> [f32; 2] {
        [560.0, 400.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        let (ok, cancel) = ok_cancel_help(ui, "push_b", "OK", self.all_branches || !self.local.is_empty());
        if cancel {
            return Action::Close;
        }
        super::form_body(ui, |ui| {
            style::group_box(ui, "Ref", |ui| {
                egui::Grid::new("push_ref").num_columns(2).spacing([8.0, 8.0]).show(ui, |ui| {
                    ui.label("Local:");
                    ui.add_enabled_ui(!self.all_branches, |ui| {
                        let before = self.local.clone();
                        combo(ui, "push_local", &mut self.local, &self.locals, 300.0);
                        if before != self.local {
                            self.remote_branch = self.local.clone();
                        }
                    });
                    ui.end_row();
                    ui.label("Remote:");
                    ui.add_enabled(!self.all_branches, TextEdit::singleline(&mut self.remote_branch).desired_width(300.0));
                    ui.end_row();
                });
            });
            style::group_box(ui, "Destination", |ui| {
                egui::Grid::new("push_dest").num_columns(3).spacing([8.0, 8.0]).show(ui, |ui| {
                    crate::style::radio_value(ui, &mut self.use_url, false, "Remote:");
                    ui.add_enabled_ui(!self.use_url, |ui| combo(ui, "push_remote", &mut self.remote, &self.remotes, 260.0));
                    if style::button(ui, "Manage").clicked() {
                        act = Action::Spawn(vec!["settings".into(), "--page".into(), "remote".into(), self.root.to_string_lossy().to_string()]);
                    }
                    ui.end_row();
                    crate::style::radio_value(ui, &mut self.use_url, true, "Arbitrary URL:");
                    ui.add_enabled(self.use_url, TextEdit::singleline(&mut self.url).desired_width(260.0));
                    ui.end_row();
                });
            });
            style::group_box(ui, "Options", |ui| {
                ui.horizontal(|ui| {
                    crate::style::checkbox(ui, &mut self.force, "Force: May discard");
                    ui.add_enabled_ui(self.force, |ui| {
                        crate::style::checkbox(ui, &mut self.force_lease, "known changes");
                    });
                });
                ui.horizontal(|ui| {
                    crate::style::checkbox(ui, &mut self.tags, "Include Tags");
                    crate::style::checkbox(ui, &mut self.set_upstream, "Set upstream/track remote branch");
                });
                ui.horizontal(|ui| {
                    crate::style::checkbox(ui, &mut self.all_branches, "Push all branches");
                    crate::style::checkbox(ui, &mut self.all_remotes, "Push to all remotes");
                });
                ui.horizontal(|ui| {
                    ui.label("Recurse submodule:");
                    combo(ui, "push_rec", &mut self.recurse, &sv(&["None", "Check", "On-demand", "Only"]), 110.0);
                });
            });
        });
        if ok {
            let targets: Vec<String> = if self.use_url {
                vec![self.url.trim().to_string()]
            } else if self.all_remotes {
                self.remotes.clone()
            } else {
                vec![self.remote.clone()]
            };
            let mut steps = vec![];
            for t in targets {
                let mut a = sv(&["push", "--progress", "-v"]);
                if self.force {
                    a.push(if self.force_lease { "--force-with-lease".into() } else { "--force".into() });
                }
                if self.tags {
                    a.push("--tags".into());
                }
                if self.set_upstream {
                    a.push("--set-upstream".into());
                }
                match self.recurse.as_str() {
                    "Check" => a.push("--recurse-submodules=check".into()),
                    "On-demand" => a.push("--recurse-submodules=on-demand".into()),
                    "Only" => a.push("--recurse-submodules=only".into()),
                    _ => {}
                }
                if self.all_branches {
                    a.push("--all".into());
                    a.push(t);
                } else {
                    a.push(t);
                    let rb = if self.remote_branch.trim().is_empty() { self.local.clone() } else { self.remote_branch.trim().to_string() };
                    a.push(format!("refs/heads/{}:refs/heads/{}", self.local, rb));
                }
                steps.push(a);
            }
            act = Action::Replace(Box::new(Progress::new(self.root.clone(), "Push", steps)));
        }
        act
    }
}

// ================================================================== Sync

#[derive(PartialEq, Clone, Copy)]
enum SyncTab {
    Out,
    In,
}

pub struct SyncDlg {
    root: PathBuf,
    local: String,
    remote: String,
    remote_branch: String,
    remotes: Vec<String>,
    locals: Vec<String>,
    url: String,
    out_commits: Vec<Commit>,
    in_commits: Vec<Commit>,
    tab: SyncTab,
}

impl SyncDlg {
    pub fn new(root: PathBuf) -> Self {
        let local = git::current_branch(&root);
        let remotes = git::remotes(&root);
        let up = git::upstream(&root);
        let remote = up.as_ref().map(|u| u.0.clone()).or_else(|| remotes.first().cloned()).unwrap_or_default();
        let remote_branch = up.map(|u| u.1).unwrap_or_else(|| local.clone());
        let mut d = SyncDlg { locals: git::local_branches(&root), url: git::remote_url(&root, &remote), local, remote, remote_branch, remotes, out_commits: vec![], in_commits: vec![], tab: SyncTab::Out, root };
        d.compare();
        d
    }
    fn compare(&mut self) {
        let (o, i) = git::ahead_behind(&self.root, &self.local, &format!("{}/{}", self.remote, self.remote_branch));
        self.out_commits = o;
        self.in_commits = i;
        self.url = git::remote_url(&self.root, &self.remote);
    }
    fn run(&self, what: &str, a: Vec<String>) -> Action {
        Action::Spawn({
            let mut v = vec!["exec".to_string(), self.root.to_string_lossy().to_string(), "--title".into(), what.into(), "--".into()];
            v.extend(a);
            v
        })
    }
}

impl Dialog for SyncDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Git Synchronization")
    }
    fn size(&self) -> [f32; 2] {
        [820.0, 560.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        super::bottom_bar(ui, "sync_b", |ui| {
            if style::default_button(ui, "Close").clicked() {
                act = Action::Close;
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let (r, rb, l) = (self.remote.clone(), self.remote_branch.clone(), self.local.clone());
                ui.menu_button("Pull ▾", |ui| {
                    if ui.button("Pull").clicked() {
                        act = self.run("Pull", sv(&["pull", "--progress", "-v", "--no-rebase", &r, &rb]));
                        ui.close_menu();
                    }
                    if ui.button("Fetch").clicked() {
                        act = self.run("Fetch", sv(&["fetch", "--progress", "-v", &r]));
                        ui.close_menu();
                    }
                    if ui.button("Fetch && Rebase").clicked() {
                        act = self.run("Pull --rebase", sv(&["pull", "--progress", "-v", "--rebase", &r, &rb]));
                        ui.close_menu();
                    }
                    if ui.button("Remote Update").clicked() {
                        act = self.run("Remote Update", sv(&["remote", "update"]));
                        ui.close_menu();
                    }
                });
                ui.menu_button("Push ▾", |ui| {
                    if ui.button("Push").clicked() {
                        act = self.run("Push", sv(&["push", "--progress", "-v", &r, &format!("refs/heads/{l}:refs/heads/{rb}")]));
                        ui.close_menu();
                    }
                    if ui.button("Push tags").clicked() {
                        act = self.run("Push tags", sv(&["push", "--progress", "-v", "--tags", &r]));
                        ui.close_menu();
                    }
                });
                if style::button(ui, "Compare").clicked() {
                    self.compare();
                }
                if style::button(ui, "Commit...").clicked() {
                    act = Action::Spawn(args("commit", &self.root, &[]));
                }
            });
        });
        egui::TopBottomPanel::top("sync_top").frame(egui::Frame::none()).show_separator_line(false).show_inside(ui, |ui| {
            egui::Grid::new("sync_g").num_columns(4).spacing([8.0, 8.0]).show(ui, |ui| {
                ui.label("Local Branch:");
                combo(ui, "sync_l", &mut self.local, &self.locals, 220.0);
                ui.label("Remote Branch:");
                ui.add(TextEdit::singleline(&mut self.remote_branch).desired_width(220.0));
                ui.end_row();
                ui.label("Remote URL:");
                let before = self.remote.clone();
                combo(ui, "sync_r", &mut self.remote, &self.remotes, 220.0);
                if before != self.remote {
                    self.compare();
                }
                ui.label(RichText::new(&self.url).color(egui::Color32::DARK_GRAY));
                if style::button(ui, "Manage").clicked() {
                    act = Action::Spawn(vec!["settings".into(), "--page".into(), "remote".into(), self.root.to_string_lossy().to_string()]);
                }
                ui.end_row();
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, SyncTab::Out, format!("Out Commits ({})", self.out_commits.len()));
                ui.selectable_value(&mut self.tab, SyncTab::In, format!("In Commits ({})", self.in_commits.len()));
            });
        });
        egui::CentralPanel::default().frame(style::list_frame()).show_inside(ui, |ui| {
            let list = if self.tab == SyncTab::Out { &self.out_commits } else { &self.in_commits };
            let row_h = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
            let w_sha = style::col_w(ui, "SHA-1", &["00000000"]);
            let w_author = style::col_w(ui, "Author", &["Firstname Lastname"]);
            let w_date = style::col_w(ui, "Date", &["2026-12-30 14:18:57"]);
            ui.spacing_mut().item_spacing.x = 6.0;
            egui_extras::TableBuilder::new(ui)
                .auto_shrink([false, false])
                .resizable(true)
                .column(egui_extras::Column::exact(w_sha))
                .column(egui_extras::Column::remainder().at_least(160.0).clip(true))
                .column(egui_extras::Column::exact(w_author).clip(true))
                .column(egui_extras::Column::exact(w_date).clip(true))
                .header(row_h, |mut h| {
                    for t in ["SHA-1", "Message", "Author", "Date"] {
                        h.col(|ui| {
                            crate::style::header_cell(ui, t);
                        });
                    }
                })
                .body(|b| {
                    b.rows(row_h, list.len(), |mut row| {
                        let c = &list[row.index()];
                        row.col(|ui| {
                            ui.monospace(git::short(&c.hash));
                        });
                        row.col(|ui| {
                            ui.label(&c.subject);
                        });
                        row.col(|ui| {
                            ui.label(&c.author);
                        });
                        row.col(|ui| {
                            ui.label(style::fmt_time(c.time));
                        });
                    });
                });
        });
        act
    }
}
