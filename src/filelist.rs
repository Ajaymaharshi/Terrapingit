//! The checkable file list used in Commit / Check for Modifications / Add /
//! Revert dialogs, with TortoiseGit's columns and right-click menu.

use crate::git::{FileStatus, StatusEntry};
use crate::style;
use egui::{RichText, Sense};
use egui_extras::{Column, TableBuilder};
use std::path::{Path, PathBuf};

pub enum ListCmd {
    Diff(String),
    Open(String),
    Reveal(String),
    Log(String),
    Revert(Vec<String>),
    Add(Vec<String>),
    Delete(Vec<String>),
    Ignore(Vec<String>),
    Blame(String),
    CopyPaths(Vec<String>),
    Resolve(Vec<String>),
    EditConflict(String),
    PrevDiff(String),
    UDiff(Vec<String>),
    CreatePatch(Vec<String>),
    ResolveMine(Vec<String>),
    ResolveTheirs(Vec<String>),
}

pub struct FileList {
    pub entries: Vec<StatusEntry>,
    pub checked: Vec<bool>,
    pub selected: Vec<bool>,
    pub checkboxes: bool,
    last_click: Option<usize>,
}

impl FileList {
    pub fn new(entries: Vec<StatusEntry>, checkboxes: bool, check: impl Fn(&StatusEntry) -> bool) -> Self {
        let checked = entries.iter().map(|e| check(e)).collect();
        let selected = vec![false; entries.len()];
        FileList { entries, checked, selected, checkboxes, last_click: None }
    }

    /// Replace the entries, keeping check state for paths that remain.
    pub fn set_entries(&mut self, entries: Vec<StatusEntry>, check: impl Fn(&StatusEntry) -> bool) {
        let old: std::collections::HashMap<String, bool> = self.entries.iter().zip(&self.checked).map(|(e, c)| (e.path.clone(), *c)).collect();
        self.checked = entries.iter().map(|e| old.get(&e.path).copied().unwrap_or_else(|| check(e))).collect();
        self.selected = vec![false; entries.len()];
        self.entries = entries;
    }

    pub fn checked_entries(&self) -> Vec<&StatusEntry> {
        self.entries.iter().zip(&self.checked).filter(|(_, c)| **c).map(|(e, _)| e).collect()
    }

    pub fn n_checked(&self) -> usize {
        self.checked.iter().filter(|c| **c).count()
    }

    fn selection_or(&self, i: usize) -> Vec<String> {
        let sel: Vec<String> = self.entries.iter().zip(&self.selected).filter(|(_, s)| **s).map(|(e, _)| e.path.clone()).collect();
        if sel.is_empty() {
            vec![self.entries[i].path.clone()]
        } else {
            sel
        }
    }

    /// "Check: All None Unversioned Versioned Added Deleted Modified Files" link row.
    pub fn check_links(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label("Check:");
            let mut set = |f: &dyn Fn(&StatusEntry) -> bool, add: bool| {
                for (e, c) in self.entries.iter().zip(self.checked.iter_mut()) {
                    if add {
                        if f(e) {
                            *c = true;
                        }
                    } else {
                        *c = f(e);
                    }
                }
            };
            if style::link(ui, "All").clicked() {
                set(&|_| true, false);
            }
            if style::link(ui, "None").clicked() {
                set(&|_| false, false);
            }
            if style::link(ui, "Unversioned").clicked() {
                set(&|e| e.status == FileStatus::Unversioned, true);
            }
            if style::link(ui, "Versioned").clicked() {
                set(&|e| e.status.is_versioned(), true);
            }
            if style::link(ui, "Added").clicked() {
                set(&|e| e.status == FileStatus::Added, true);
            }
            if style::link(ui, "Deleted").clicked() {
                set(&|e| e.status == FileStatus::Deleted, true);
            }
            if style::link(ui, "Modified").clicked() {
                set(&|e| e.status == FileStatus::Modified, true);
            }
            if style::link(ui, "Files").clicked() {
                set(&|e| !e.path.ends_with('/'), true);
            }
        });
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, id: &str) -> Option<ListCmd> {
        let mut cmd = None;
        let row_h = ui.text_style_height(&egui::TextStyle::Body) + 5.0;
        let w_ext = style::col_w(ui, "Extension", &[".json"]);
        let w_status = style::col_w(ui, "Status", &["Unversioned", "Type changed", "Conflicted"]);
        let w_add = style::col_w(ui, "Lines added", &["99999"]);
        let w_rem = style::col_w(ui, "Lines removed", &["99999"]);
        style::list_frame().show(ui, |ui| {
            ui.push_id(id, |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.set_min_height(ui.available_height());
                let n = self.entries.len();
                let table = TableBuilder::new(ui)
                    .striped(true)
                    .resizable(true)
                    .sense(Sense::click())
                    .auto_shrink([false, false])
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::remainder().at_least(160.0).clip(true))
                    .column(Column::exact(w_ext).clip(true))
                    .column(Column::exact(w_status).clip(true))
                    .column(Column::exact(w_add).clip(true))
                    .column(Column::exact(w_rem).clip(true));
                table
                    .header(row_h + 2.0, |mut h| {
                        for t in ["Path", "Extension", "Status", "Lines added", "Lines removed"] {
                            h.col(|ui| {
                                crate::style::header_cell(ui, t);
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(row_h, n, |mut row| {
                            let i = row.index();
                            row.set_selected(self.selected[i]);
                            let e = self.entries[i].clone();
                            let color = style::status_color(e.status);
                            row.col(|ui| {
                                if self.checkboxes {
                                    crate::style::checkbox(ui, &mut self.checked[i], "");
                                    ui.add_space(-6.0);
                                }
                                style::status_icon(ui, Some(e.status));
                                let label = match &e.old_path {
                                    Some(o) => format!("{} (from {})", e.path, o),
                                    None => e.path.clone(),
                                };
                                ui.add(egui::Label::new(RichText::new(label).color(color)).truncate().selectable(false));
                            });
                            row.col(|ui| {
                                ui.add(egui::Label::new(RichText::new(e.extension()).color(color)).selectable(false));
                            });
                            row.col(|ui| {
                                ui.add(egui::Label::new(RichText::new(e.status.label()).color(color)).selectable(false));
                            });
                            row.col(|ui| {
                                ui.add(egui::Label::new(e.added.map(|v| v.to_string()).unwrap_or_default()).selectable(false));
                            });
                            row.col(|ui| {
                                ui.add(egui::Label::new(e.removed.map(|v| v.to_string()).unwrap_or_default()).selectable(false));
                            });
                            let resp = row.response();
                            if resp.clicked() {
                                let m = resp.ctx.input(|i| i.modifiers);
                                if m.command {
                                    self.selected[i] = !self.selected[i];
                                } else if m.shift {
                                    if let Some(a) = self.last_click {
                                        let (lo, hi) = if a < i { (a, i) } else { (i, a) };
                                        for k in lo..=hi {
                                            self.selected[k] = true;
                                        }
                                    }
                                } else {
                                    self.selected.iter_mut().for_each(|s| *s = false);
                                    self.selected[i] = true;
                                }
                                self.last_click = Some(i);
                            }
                            if resp.double_clicked() {
                                cmd = Some(match e.status {
                                    FileStatus::Unversioned => ListCmd::Open(e.path.clone()),
                                    FileStatus::Conflicted => ListCmd::EditConflict(e.path.clone()),
                                    _ => ListCmd::Diff(e.path.clone()),
                                });
                            }
                            if resp.secondary_clicked() && !self.selected[i] {
                                self.selected.iter_mut().for_each(|s| *s = false);
                                self.selected[i] = true;
                            }
                            let sel = self.selection_or(i);
                            resp.context_menu(|ui| {
                                ui.set_min_width(220.0);
                                if e.status == FileStatus::Conflicted {
                                    if ui.button(RichText::new("Edit conflicts").strong()).clicked() {
                                        cmd = Some(ListCmd::EditConflict(e.path.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.button("Resolve conflict using 'theirs'").clicked() {
                                        cmd = Some(ListCmd::ResolveTheirs(sel.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.button("Resolve conflict using 'mine'").clicked() {
                                        cmd = Some(ListCmd::ResolveMine(sel.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.button("Resolved").clicked() {
                                        cmd = Some(ListCmd::Resolve(sel.clone()));
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                }
                                if e.status.is_versioned() && ui.button("Compare with base").clicked() {
                                    cmd = Some(ListCmd::Diff(e.path.clone()));
                                    ui.close_menu();
                                }
                                let has_history = e.status.is_versioned() && e.status != FileStatus::Added;
                                if has_history && ui.button("Diff with previous version").clicked() {
                                    cmd = Some(ListCmd::PrevDiff(e.path.clone()));
                                    ui.close_menu();
                                }
                                if e.status.is_versioned() && ui.button("Show unified diff").clicked() {
                                    cmd = Some(ListCmd::UDiff(sel.clone()));
                                    ui.close_menu();
                                }
                                if e.status.is_versioned() && ui.button("Show log").clicked() {
                                    cmd = Some(ListCmd::Log(e.path.clone()));
                                    ui.close_menu();
                                }
                                if has_history && ui.button("Blame...").clicked() {
                                    cmd = Some(ListCmd::Blame(e.path.clone()));
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Open").clicked() {
                                    cmd = Some(ListCmd::Open(e.path.clone()));
                                    ui.close_menu();
                                }
                                if ui.button("Show in Finder").clicked() {
                                    cmd = Some(ListCmd::Reveal(e.path.clone()));
                                    ui.close_menu();
                                }
                                ui.separator();
                                if e.status.is_versioned() && ui.button("Revert...").clicked() {
                                    cmd = Some(ListCmd::Revert(sel.clone()));
                                    ui.close_menu();
                                }
                                if e.status == FileStatus::Unversioned {
                                    if ui.button("Add").clicked() {
                                        cmd = Some(ListCmd::Add(sel.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.button("Add to ignore list").clicked() {
                                        cmd = Some(ListCmd::Ignore(sel.clone()));
                                        ui.close_menu();
                                    }
                                }
                                if ui.button("Delete (move to Trash)").clicked() {
                                    cmd = Some(ListCmd::Delete(sel.clone()));
                                    ui.close_menu();
                                }
                                if e.status.is_versioned() && e.status != FileStatus::Conflicted && ui.button("Create patch...").clicked() {
                                    cmd = Some(ListCmd::CreatePatch(sel.clone()));
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Copy paths to clipboard").clicked() {
                                    cmd = Some(ListCmd::CopyPaths(sel.clone()));
                                    ui.close_menu();
                                }
                            });
                        });
                    });
            });
        });
        cmd
    }
}

/// Default handling for list commands. Returns true when the list should be refreshed.
pub fn handle(ui: &egui::Ui, root: &Path, cmd: ListCmd) -> bool {
    let abs = |p: &str| -> String { root.join(p).to_string_lossy().to_string() };
    match cmd {
        ListCmd::Diff(p) => crate::spawn_self(&["diff".into(), abs(&p)]),
        ListCmd::Log(p) => crate::spawn_self(&["log".into(), abs(&p)]),
        ListCmd::Blame(p) => crate::spawn_self(&["blame".into(), abs(&p)]),
        ListCmd::PrevDiff(p) => crate::spawn_self(&["prevdiff".into(), abs(&p)]),
        ListCmd::UDiff(ps) => {
            // one file: that file; several: the whole working tree
            let target = if ps.len() == 1 { abs(&ps[0]) } else { root.to_string_lossy().to_string() };
            crate::spawn_self(&["udiff".into(), target]);
        }
        ListCmd::CreatePatch(ps) => {
            let mut a = vec!["createpatch".to_string()];
            a.extend(ps.iter().map(|p| abs(p)));
            crate::spawn_self(&a);
        }
        ListCmd::Open(p) => open_path(&root.join(p)),
        ListCmd::Reveal(p) => {
            let _ = std::process::Command::new("open").arg("-R").arg(root.join(p)).spawn();
        }
        ListCmd::Revert(ps) => {
            let mut a = vec!["revert".to_string()];
            a.extend(ps.iter().map(|p| abs(p)));
            crate::spawn_self(&a);
        }
        ListCmd::Resolve(ps) => {
            // through the Resolve dialog, which warns about leftover conflict markers
            let mut a = vec!["resolve".to_string()];
            a.extend(ps.iter().map(|p| abs(p)));
            crate::spawn_self(&a);
        }
        ListCmd::EditConflict(p) => crate::spawn_self(&["conflicteditor".into(), abs(&p)]),
        ListCmd::ResolveMine(ps) => {
            resolve_side(root, &ps, true);
            return true;
        }
        ListCmd::ResolveTheirs(ps) => {
            resolve_side(root, &ps, false);
            return true;
        }
        ListCmd::Add(ps) => {
            let mut a = vec!["add".to_string(), "--".to_string()];
            a.extend(ps);
            let _ = crate::git::run(root, &a.iter().map(|s| s.as_str()).collect::<Vec<_>>());
            return true;
        }
        ListCmd::Ignore(ps) => {
            let mut a = vec!["ignore".to_string()];
            a.extend(ps.iter().map(|p| abs(p)));
            crate::spawn_self(&a);
        }
        ListCmd::Delete(ps) => {
            for p in ps {
                move_to_trash(&root.join(p));
            }
            return true;
        }
        ListCmd::CopyPaths(ps) => {
            ui.ctx().copy_text(ps.iter().map(|p| abs(p)).collect::<Vec<_>>().join("\n"));
        }
    }
    false
}

/// "Resolve conflict using 'mine' / 'theirs'" for each conflicted path.
fn resolve_side(root: &Path, paths: &[String], mine: bool) {
    let conflicted = crate::git::conflicted_paths(root);
    for p in paths.iter().filter(|p| conflicted.contains(p)) {
        for step in crate::git::resolve_side_steps(root, p, mine) {
            let _ = crate::git::run(root, &step.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        }
    }
}

pub fn open_path(p: &Path) {
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = std::process::Command::new(opener).arg(p).spawn();
}

/// Move a file to the macOS Trash via Finder (recoverable, like the Windows recycle bin).
pub fn move_to_trash(p: &Path) {
    if cfg!(target_os = "macos") {
        let abs: PathBuf = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let script = format!(
            "tell application \"Finder\" to delete POSIX file \"{}\"",
            abs.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"")
        );
        let _ = std::process::Command::new("osascript").arg("-e").arg(script).output();
    } else if p.is_dir() {
        let _ = std::fs::remove_dir_all(p);
    } else {
        let _ = std::fs::remove_file(p);
    }
}
