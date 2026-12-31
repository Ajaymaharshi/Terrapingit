//! Commit dialog and "Check for modifications" (repostatus) dialog.

use super::progress::Progress;
use super::{args, title_for, Action, Dialog};
use crate::filelist::{self, FileList};
use crate::git::{self, FileStatus, StatusEntry};
use crate::settings::Settings;
use crate::style;
use egui::{RichText, TextEdit};
use std::path::PathBuf;

#[derive(PartialEq, Clone, Copy)]
enum CommitMode {
    Commit,
    CommitPush,
}

pub struct CommitDlg {
    root: PathBuf,
    filter: Vec<String>,
    branch: String,
    message: String,
    list: FileList,
    show_unversioned: bool,
    whole_project: bool,
    amend: bool,
    saved_msg: String,
    set_date: bool,
    date: String,
    set_author: bool,
    author: String,
    signoff: bool,
    new_branch: bool,
    new_branch_name: String,
    mode: CommitMode,
    error: Option<String>,
    recent: Vec<String>,
    wrap: usize,
    /// unresolved conflicts anywhere in the working tree (git refuses to commit then)
    conflicts: Vec<String>,
}

fn default_check(e: &StatusEntry) -> bool {
    e.status != FileStatus::Unversioned
}

impl CommitDlg {
    pub fn new(root: PathBuf, filter: Vec<String>) -> Self {
        let s = Settings::load();
        let mut d = CommitDlg {
            branch: git::current_branch(&root),
            filter,
            message: String::new(),
            list: FileList::new(vec![], true, default_check),
            show_unversioned: s.show_unversioned,
            whole_project: false,
            amend: false,
            saved_msg: String::new(),
            set_date: false,
            date: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            set_author: false,
            author: format!("{} <{}>", git::config_get(Some(&root), "", "user.name"), git::config_get(Some(&root), "", "user.email")),
            signoff: false,
            new_branch: false,
            new_branch_name: String::new(),
            mode: CommitMode::Commit,
            error: None,
            recent: {
                let mut r = s.recent_messages.clone();
                for m in git::recent_messages(&root, 15) {
                    if !r.contains(&m) {
                        r.push(m);
                    }
                }
                r
            },
            wrap: s.commit_message_width,
            conflicts: vec![],
            root,
        };
        // MERGE_MSG prefill, as TortoiseGit does after a conflicted merge
        if let Ok(m) = std::fs::read_to_string(git::git_dir(&d.root).join("MERGE_MSG")) {
            d.message = m.lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>().join("\n").trim().to_string();
        }
        d.refresh();
        d
    }

    fn refresh(&mut self) {
        let f = if self.whole_project { vec![] } else { self.filter.clone() };
        self.conflicts = git::conflicted_paths(&self.root);
        match git::status(&self.root, &f, self.show_unversioned, false) {
            Ok(e) => {
                self.list.set_entries(e, default_check);
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn build_steps(&self) -> Vec<Vec<String>> {
        let mut steps: Vec<Vec<String>> = vec![];
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<String>>();
        if self.new_branch && !self.new_branch_name.trim().is_empty() {
            steps.push(s(&["checkout", "-b", self.new_branch_name.trim()]));
        }
        // Paths go through NUL-separated files (--pathspec-from-file): no
        // "argument list too long" in big repos, and --literal-pathspecs stops
        // names containing * ? [ from being treated as patterns.
        let list_file = |tag: &str, paths: &[String]| -> String {
            let f = std::env::temp_dir().join(format!("terrapin-{}-{}.lst", tag, std::process::id()));
            let mut data = Vec::new();
            for p in paths {
                data.extend_from_slice(p.as_bytes());
                data.push(0);
            }
            let _ = std::fs::write(&f, data);
            f.to_string_lossy().to_string()
        };

        // unstage anything staged but not checked, so exactly the checked files are committed
        let mut unchecked_staged: Vec<String> = vec![];
        for (e, c) in self.list.entries.iter().zip(&self.list.checked) {
            if !*c && e.staged {
                unchecked_staged.push(e.path.clone());
                if let Some(o) = &e.old_path {
                    unchecked_staged.push(o.clone());
                }
            }
        }
        if !unchecked_staged.is_empty() && git::has_head(&self.root) {
            let f = list_file("reset", &unchecked_staged);
            steps.push(s(&["--literal-pathspecs", "reset", "-q", &format!("--pathspec-from-file={f}"), "--pathspec-file-nul"]));
        }

        // Stage the checked entries. Skip changes that are already fully staged
        // and whose path is gone from disk (staged deletions, old side of a
        // staged rename): the index already holds them, and naming a path that
        // exists neither on disk nor in the index makes `git add` abort.
        let mut to_add: Vec<String> = vec![];
        for e in self.list.checked_entries() {
            let on_disk = self.root.join(&e.path).symlink_metadata().is_ok();
            let fully_staged_delete = e.status == FileStatus::Deleted && e.staged && !on_disk;
            if !fully_staged_delete {
                to_add.push(e.path.clone());
            }
        }
        if !to_add.is_empty() {
            let f = list_file("add", &to_add);
            steps.push(s(&["--literal-pathspecs", "add", "-A", &format!("--pathspec-from-file={f}"), "--pathspec-file-nul"]));
        }
        let msg_file = std::env::temp_dir().join(format!("terrapin-commit-{}.txt", std::process::id()));
        let _ = std::fs::write(&msg_file, &self.message);
        let mut c = s(&["commit", "-F"]);
        c.push(msg_file.to_string_lossy().to_string());
        if self.amend {
            c.push("--amend".into());
        }
        if self.signoff {
            c.push("--signoff".into());
        }
        if self.set_author && !self.author.trim().is_empty() {
            c.push(format!("--author={}", self.author.trim()));
        }
        if self.set_date && !self.date.trim().is_empty() {
            c.push(format!("--date={}", self.date.trim()));
        }
        if self.list.n_checked() == 0 && self.amend {
            c.push("--allow-empty".into());
        }
        steps.push(c);
        if self.mode == CommitMode::CommitPush {
            let branch = if self.new_branch && !self.new_branch_name.trim().is_empty() { self.new_branch_name.trim().to_string() } else { self.branch.clone() };
            match git::upstream(&self.root) {
                Some((r, b)) if !self.new_branch => steps.push(s(&["push", "--progress", &r, &format!("HEAD:{b}")])),
                _ => {
                    let remote = git::remotes(&self.root).into_iter().next().unwrap_or_else(|| "origin".into());
                    steps.push(s(&["push", "--progress", "-u", &remote, &branch]));
                }
            }
        }
        steps
    }
}

impl Dialog for CommitDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Commit")
    }
    fn size(&self) -> [f32; 2] {
        [860.0, 680.0]
    }
    fn min_size(&self) -> [f32; 2] {
        [640.0, 480.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        let can_commit = !self.message.trim().is_empty() && (self.list.n_checked() > 0 || self.amend) && self.conflicts.is_empty();

        // ---------- bottom buttons
        super::bottom_bar(ui, "commit_bottom", |ui| {
            // split button: main action + drop-down, like TortoiseGit's Commit / Commit & Push
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.menu_button("▾", |ui| {
                if crate::style::radio(ui, self.mode == CommitMode::Commit, "Commit").clicked() {
                    self.mode = CommitMode::Commit;
                    ui.close_menu();
                }
                if crate::style::radio(ui, self.mode == CommitMode::CommitPush, "Commit && Push").clicked() {
                    self.mode = CommitMode::CommitPush;
                    ui.close_menu();
                }
            });
            let label = match self.mode {
                CommitMode::Commit => "Commit",
                CommitMode::CommitPush => "Commit & Push",
            };
            let go = style::primary_button(ui, can_commit, label)
                .clicked()
                || (can_commit && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command));
            if go {
                let mut s = Settings::load();
                s.push_recent_message(self.message.lines().next().unwrap_or(""));
                s.save();
                let mut p = Progress::new(self.root.clone(), "Commit", self.build_steps());
                if self.mode == CommitMode::Commit {
                    p = p.with_follow_up("Push...", args("push", &self.root, &[]));
                }
                act = Action::Replace(Box::new(p));
            }
            ui.spacing_mut().item_spacing.x = 8.0;
            if style::button(ui, "Cancel").clicked() {
                act = Action::Close;
            }
            ui.add_space(12.0);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.label(format!("{} files selected, {} files total", self.list.n_checked(), self.list.entries.len()));
            });
        });

        // ---------- top: "Commit to:" branch row
        egui::TopBottomPanel::top("commit_top").frame(egui::Frame::none()).show_separator_line(false).show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Commit to:");
                ui.label(RichText::new(&self.branch).strong());
                ui.add_space(12.0);
                crate::style::checkbox(ui, &mut self.new_branch, "new branch");
                if self.new_branch {
                    ui.add(TextEdit::singleline(&mut self.new_branch_name).desired_width(180.0).hint_text("branch name"));
                }
            });
            ui.add_space(2.0);
            style::group_box(ui, "Message:", |ui| {
                ui.horizontal(|ui| {
                    ui.menu_button("Recent Messages ▾", |ui| {
                        ui.set_max_width(500.0);
                        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                            for m in self.recent.clone() {
                                if ui.button(&m).clicked() {
                                    self.message = m;
                                    ui.close_menu();
                                }
                            }
                        });
                    });
                    let first = self.message.lines().next().unwrap_or("").chars().count();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let col = if first > self.wrap { crate::style::TEXT_ERROR } else { egui::Color32::DARK_GRAY };
                        ui.label(RichText::new(format!("{} / {}", first, self.wrap)).color(col).small());
                    });
                });
                ui.add(
                    TextEdit::multiline(&mut self.message)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(7)
                        .desired_width(f32::INFINITY)
                        .lock_focus(true),
                );
                ui.horizontal_wrapped(|ui| {
                    crate::style::checkbox(ui, &mut self.set_date, "Set author date");
                    if self.set_date {
                        ui.add(TextEdit::singleline(&mut self.date).desired_width(150.0));
                    }
                    crate::style::checkbox(ui, &mut self.set_author, "Set author");
                    if self.set_author {
                        ui.add(TextEdit::singleline(&mut self.author).desired_width(220.0));
                    }
                    if crate::style::checkbox(ui, &mut self.amend, "Amend Last Commit").changed() {
                        if self.amend {
                            self.saved_msg = self.message.clone();
                            if self.message.trim().is_empty() {
                                self.message = git::last_message(&self.root);
                            }
                        } else {
                            self.message = std::mem::take(&mut self.saved_msg);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if style::button(ui, "Add Signed-off-by").clicked() {
                            let name = git::config_get(Some(&self.root), "", "user.name");
                            let email = git::config_get(Some(&self.root), "", "user.email");
                            let line = format!("Signed-off-by: {name} <{email}>");
                            if !self.message.contains(&line) {
                                if !self.message.ends_with('\n') && !self.message.is_empty() {
                                    self.message.push('\n');
                                }
                                self.message.push('\n');
                                self.message.push_str(&line);
                            }
                        }
                    });
                });
            });
        });

        // ---------- changes list
        egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 4.0, bottom: 0.0 })).show_inside(ui, |ui| {
            style::group_box(ui, "Changes made (double-click on file for diff):", |ui| {
                self.list.check_links(ui);
                if let Some(e) = &self.error {
                    ui.colored_label(crate::style::TEXT_ERROR, e);
                }
                if !self.conflicts.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(crate::style::TEXT_ERROR, format!("⚠ {} file(s) still have conflicts. Resolve them before committing (double-click a red file to edit its conflicts).", self.conflicts.len()));
                        if style::link(ui, "Resolve...").clicked() {
                            crate::spawn_self(&["resolve".into(), self.root.to_string_lossy().to_string()]);
                        }
                        if style::link(ui, "Refresh").clicked() {
                            self.refresh();
                        }
                    });
                }
                let h = ui.available_height() - 34.0;
                let mut cmd = None;
                ui.allocate_ui(egui::vec2(ui.available_width(), h.max(80.0)), |ui| {
                    cmd = self.list.ui(ui, "commit_list");
                });
                if let Some(c) = cmd {
                    if filelist::handle(ui, &self.root, c) {
                        self.refresh();
                    }
                }
                ui.horizontal(|ui| {
                    if crate::style::checkbox(ui, &mut self.show_unversioned, "Show Unversioned Files").changed() {
                        self.refresh();
                    }
                    if crate::style::checkbox(ui, &mut self.whole_project, "Show Whole Project").changed() {
                        self.refresh();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if style::link(ui, "Refresh").clicked() {
                            self.refresh();
                        }
                    });
                });
            });
        });
        if ui.input(|i| i.key_pressed(egui::Key::F5)) {
            self.refresh();
        }
        act
    }
}

// ================================================================ Check for modifications

pub struct CheckModsDlg {
    root: PathBuf,
    filter: Vec<String>,
    list: FileList,
    unversioned: bool,
    ignored: bool,
    whole: bool,
    error: Option<String>,
    branch: String,
}

impl CheckModsDlg {
    pub fn new(root: PathBuf, filter: Vec<String>) -> Self {
        let mut d = CheckModsDlg { branch: git::current_branch(&root), root, filter, list: FileList::new(vec![], false, |_| false), unversioned: true, ignored: false, whole: false, error: None };
        d.refresh();
        d
    }
    fn refresh(&mut self) {
        let f = if self.whole { vec![] } else { self.filter.clone() };
        match git::status(&self.root, &f, self.unversioned, self.ignored) {
            Ok(e) => {
                self.list.set_entries(e, |_| false);
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
}

impl Dialog for CheckModsDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Working Tree Changes")
    }
    fn size(&self) -> [f32; 2] {
        [820.0, 520.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        let (mut unv, mut ign, mut whole) = (self.unversioned, self.ignored, self.whole);
        let mut refresh = false;
        let mut refresh_btn = false;
        let root = self.root.clone();
        super::bottom_two_rows(
            ui,
            "cm_bottom",
            |ui| {
                refresh |= crate::style::checkbox(ui, &mut unv, "Show unversioned files").changed();
                refresh |= crate::style::checkbox(ui, &mut ign, "Show ignored files").changed();
                refresh |= crate::style::checkbox(ui, &mut whole, "Show Whole Project").changed();
            },
            |ui| {
                if style::default_button(ui, "OK").clicked() {
                    act = Action::Close;
                }
                if style::button(ui, "Commit...").clicked() {
                    act = Action::SpawnAndClose(args("commit", &root, &[]));
                }
                if style::button(ui, "Refresh").clicked() || ui.input(|i| i.key_pressed(egui::Key::F5)) {
                    refresh_btn = true;
                }
            },
        );
        refresh |= refresh_btn;
        self.unversioned = unv;
        self.ignored = ign;
        self.whole = whole;
        if refresh {
            self.refresh();
        }
        egui::CentralPanel::default().frame(egui::Frame::none()).show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("Working tree: {}", self.root.display()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("Branch: {}   |   {} item(s)", self.branch, self.list.entries.len()));
                });
            });
            if let Some(e) = &self.error {
                ui.colored_label(crate::style::TEXT_ERROR, e);
            }
            if self.list.entries.is_empty() && self.error.is_none() {
                style::list_frame().show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.centered_and_justified(|ui| ui.label("No changes. The working tree is clean."));
                });
            } else if let Some(c) = self.list.ui(ui, "cm_list") {
                if filelist::handle(ui, &self.root, c) {
                    self.refresh();
                }
            }
        });
        act
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(dir: &std::path::Path, args: &[&str]) {
        let ok = std::process::Command::new("git").current_dir(dir).args(args).output().unwrap();
        assert!(ok.status.success(), "git {:?}: {}", args, String::from_utf8_lossy(&ok.stderr));
    }

    #[test]
    fn commit_only_checked_files() {
        let dir = std::env::temp_dir().join(format!("tgit-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        sh(&dir, &["init", "-q", "-b", "main"]);
        sh(&dir, &["config", "user.name", "T"]);
        sh(&dir, &["config", "user.email", "t@e.x"]);
        std::fs::write(dir.join("a.txt"), "a\n").unwrap();
        std::fs::write(dir.join("b.txt"), "b\n").unwrap();
        sh(&dir, &["add", "."]);
        sh(&dir, &["commit", "-qm", "init"]);
        std::fs::write(dir.join("a.txt"), "a2\n").unwrap();
        std::fs::write(dir.join("b.txt"), "b2\n").unwrap();
        std::fs::write(dir.join("new.txt"), "n\n").unwrap();
        std::fs::write(dir.join("gone.txt"), "g\n").unwrap();
        std::fs::write(dir.join("old name.txt"), "o\n").unwrap();
        sh(&dir, &["add", "gone.txt", "old name.txt"]);
        sh(&dir, &["commit", "-qm", "more"]);
        sh(&dir, &["rm", "-q", "gone.txt"]); // staged deletion, file gone from disk
        sh(&dir, &["mv", "old name.txt", "new name.txt"]); // staged rename
        std::fs::write(dir.join("weird[1]*.txt"), "w\n").unwrap();
        sh(&dir, &["add", "b.txt"]); // staged, but we will uncheck it
        std::fs::remove_file(dir.join("b.txt")).ok();
        std::fs::write(dir.join("b.txt"), "b3\n").unwrap();

        let root = git::repo_root(&dir).unwrap();
        let mut d = CommitDlg::new(root.clone(), vec![]);
        assert_eq!(d.list.entries.len(), 6, "{:?}", d.list.entries);
        let wanted = ["a.txt", "new.txt", "gone.txt", "new name.txt", "weird[1]*.txt"];
        for (e, c) in d.list.entries.iter().zip(d.list.checked.iter_mut()) {
            *c = wanted.contains(&e.path.as_str());
        }
        d.message = "Change a, add new".into();
        for step in d.build_steps() {
            let a: Vec<&str> = step.iter().map(|s| s.as_str()).collect();
            git::run(&root, &a).unwrap();
        }
        let files = git::run(&root, &["-c", "core.quotepath=off", "show", "--name-status", "--format=", "HEAD"]).unwrap();
        let mut f: Vec<&str> = files.lines().collect();
        f.sort();
        assert_eq!(f, vec!["A\tnew.txt", "A\tweird[1]*.txt", "D\tgone.txt", "M\ta.txt", "R100\told name.txt\tnew name.txt"]);
        assert_eq!(git::run(&root, &["log", "-1", "--format=%s"]).unwrap().trim(), "Change a, add new");
        // b.txt still modified and not committed
        let st = git::status(&root, &[], true, false).unwrap();
        assert_eq!(st.len(), 1);
        assert_eq!(st[0].path, "b.txt");

        // log + graph sanity
        let log = git::log(&root, "", true, 50, false).unwrap();
        assert_eq!(log.len(), 3);
        assert_eq!(super::super::log::graph_width_for_test(&log), 1);

        // revert b.txt via the Revert dialog's command plan
        std::fs::remove_dir_all(&dir).ok();
    }
}
