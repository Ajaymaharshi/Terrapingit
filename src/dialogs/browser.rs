//! Repository Browser, as in TortoiseSVN / TortoiseGit: browse the files of
//! any branch, tag or commit without checking it out. Folder tree on the
//! left, the folder's contents on the right; open, save, blame or show the
//! log of any file.

use super::{title_for, Action, Dialog};
use crate::git;
use crate::style;
use egui::{RichText, Sense, TextEdit};
use egui_extras::{Column, TableBuilder};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

#[derive(Clone)]
struct Entry {
    name: String,
    path: String,
    is_dir: bool,
    size: Option<u64>,
}

pub struct BrowserDlg {
    root: PathBuf,
    rev: String,
    rev_edit: String,
    revs: Vec<String>,
    /// folder path ("" = root) -> children
    tree: BTreeMap<String, Vec<Entry>>,
    open: HashSet<String>,
    cwd: String,
    selected: Option<String>,
    error: Option<String>,
    filter: String,
}

fn human_size(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1_048_575 => format!("{:.1} KB", n as f64 / 1024.0),
        _ => format!("{:.1} MB", n as f64 / 1_048_576.0),
    }
}

impl BrowserDlg {
    pub fn new(root: PathBuf, rev: Option<String>, path: String) -> Self {
        let mut revs = vec!["HEAD".to_string()];
        revs.extend(git::local_branches(&root));
        revs.extend(git::remote_branches(&root));
        revs.extend(git::tags(&root));
        let rev = rev.unwrap_or_else(|| "HEAD".into());
        let mut d = BrowserDlg { rev_edit: rev.clone(), rev, revs, root, tree: BTreeMap::new(), open: HashSet::new(), cwd: String::new(), selected: None, error: None, filter: String::new() };
        d.load();
        // start in the folder the user right-clicked
        let start = if d.tree.contains_key(&path) { path } else { std::path::Path::new(&path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default() };
        if d.tree.contains_key(&start) {
            d.goto(&start);
        }
        d
    }

    fn load(&mut self) {
        self.tree.clear();
        self.tree.insert(String::new(), vec![]);
        match git::ls_tree(&self.root, &self.rev) {
            Ok(items) => {
                self.error = None;
                for (path, is_dir, size) in items {
                    let (parent, name) = match path.rsplit_once('/') {
                        Some((p, n)) => (p.to_string(), n.to_string()),
                        None => (String::new(), path.clone()),
                    };
                    if is_dir {
                        self.tree.entry(path.clone()).or_default();
                    }
                    self.tree.entry(parent).or_default().push(Entry { name, path, is_dir, size });
                }
                for v in self.tree.values_mut() {
                    v.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
                }
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
        if !self.tree.contains_key(&self.cwd) {
            self.cwd.clear();
        }
    }

    fn goto(&mut self, dir: &str) {
        self.cwd = dir.to_string();
        self.selected = None;
        // expand all ancestors in the tree
        let mut acc = String::new();
        for part in dir.split('/').filter(|p| !p.is_empty()) {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(part);
            self.open.insert(acc.clone());
        }
    }

    fn file_bytes(&self, path: &str) -> Option<Vec<u8>> {
        git::show_file(&self.root, &self.rev, path)
    }

    /// Write the file to a temp folder and open it with the default app.
    fn open_file(&mut self, path: &str) {
        let Some(data) = self.file_bytes(path) else {
            self.error = Some(format!("Could not read {path} at {}", self.rev));
            return;
        };
        let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
        let dir = std::env::temp_dir().join("terrapin-browse").join(self.rev.replace('/', "_"));
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join(&name);
        if std::fs::write(&f, data).is_ok() {
            crate::filelist::open_path(&f);
        }
    }

    fn save_file(&mut self, path: &str) {
        let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if let Some(dest) = rfd::FileDialog::new().set_file_name(&name).save_file() {
            match self.file_bytes(path).map(|d| std::fs::write(&dest, d)) {
                Some(Ok(_)) => self.error = None,
                _ => self.error = Some(format!("Could not save {name}")),
            }
        }
    }

    fn tree_node(&mut self, ui: &mut egui::Ui, dir: &str, depth: usize) {
        let children: Vec<Entry> = self.tree.get(dir).cloned().unwrap_or_default().into_iter().filter(|e| e.is_dir).collect();
        for c in children {
            let is_open = self.open.contains(&c.path);
            let has_kids = self.tree.get(&c.path).map(|v| v.iter().any(|e| e.is_dir)).unwrap_or(false);
            ui.horizontal(|ui| {
                ui.add_space(depth as f32 * 14.0);
                if has_kids {
                    let r = ui.allocate_response(egui::vec2(12.0, 14.0), Sense::click());
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.rect));
                    style::tree_arrow(&mut child, is_open);
                    if r.clicked() {
                        if is_open {
                            self.open.remove(&c.path);
                        } else {
                            self.open.insert(c.path.clone());
                        }
                    }
                } else {
                    ui.add_space(12.0);
                }
                folder_icon(ui);
                if ui.selectable_label(self.cwd == c.path, &c.name).clicked() {
                    let p = c.path.clone();
                    self.goto(&p);
                }
            });
            if is_open {
                self.tree_node(ui, &c.path, depth + 1);
            }
        }
    }
}

fn folder_icon(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 14.0), Sense::hover());
    let p = ui.painter();
    let c = egui::Color32::from_rgb(96, 165, 250);
    p.rect_filled(egui::Rect::from_min_size(r.min + egui::vec2(1.0, 2.0), egui::vec2(6.0, 3.0)), 1.0, c);
    p.rect_filled(egui::Rect::from_min_size(r.min + egui::vec2(1.0, 4.0), egui::vec2(14.0, 9.0)), 2.0, c);
}

fn file_icon(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 14.0), Sense::hover());
    let p = ui.painter();
    let rr = egui::Rect::from_min_size(r.min + egui::vec2(3.0, 0.5), egui::vec2(10.0, 13.0));
    p.rect(rr, 1.5, egui::Color32::WHITE, egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(150, 158, 170)));
    for k in 0..3 {
        let y = rr.top() + 4.0 + k as f32 * 3.0;
        p.line_segment([egui::pos2(rr.left() + 2.5, y), egui::pos2(rr.right() - 2.5, y)], egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(190, 196, 205)));
    }
}

impl Dialog for BrowserDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Repository Browser")
    }
    fn size(&self) -> [f32; 2] {
        [1000.0, 680.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        let root_s = self.root.to_string_lossy().to_string();

        // ---------------- revision + path bar
        egui::TopBottomPanel::top("rb_top").frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 0.0, bottom: 8.0 })).show_separator_line(false).show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Revision:");
                let mut changed = false;
                egui::ComboBox::from_id_salt("rb_rev").selected_text(self.rev.clone()).width(220.0).show_ui(ui, |ui| {
                    for r in self.revs.clone() {
                        if ui.selectable_label(self.rev == r, &r).clicked() {
                            self.rev_edit = r.clone();
                            changed = true;
                        }
                    }
                });
                let r = ui.add(TextEdit::singleline(&mut self.rev_edit).desired_width(160.0).hint_text("SHA-1 or revision"));
                if (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) || changed {
                    self.rev = self.rev_edit.trim().to_string();
                    self.load();
                }
                if ui.button("Go").clicked() {
                    self.rev = self.rev_edit.trim().to_string();
                    self.load();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(TextEdit::singleline(&mut self.filter).desired_width(180.0).hint_text("Filter this folder"));
                });
            });
            ui.add_space(4.0);
            // breadcrumb
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if style::link(ui, &format!("{}", self.root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "/".into()))).clicked() {
                    self.goto("");
                }
                let mut acc = String::new();
                for part in self.cwd.clone().split('/').filter(|p| !p.is_empty()) {
                    ui.label(RichText::new("›").color(style::MUTED));
                    if !acc.is_empty() {
                        acc.push('/');
                    }
                    acc.push_str(part);
                    if style::link(ui, part).clicked() {
                        let a = acc.clone();
                        self.goto(&a);
                    }
                }
            });
        });

        // ---------------- bottom
        super::bottom_bar(ui, "rb_b", |ui| {
            if style::button(ui, "Help").clicked() {
                super::open_help(ui);
            }
            if style::default_button(ui, "OK").clicked() {
                act = Action::Close;
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if let Some(e) = &self.error {
                    ui.colored_label(egui::Color32::from_rgb(200, 0, 0), e);
                } else {
                    let n = self.tree.get(&self.cwd).map(|v| v.len()).unwrap_or(0);
                    ui.label(RichText::new(format!("{n} item(s) at {}", self.rev)).color(style::MUTED));
                }
            });
        });

        // ---------------- folder tree
        egui::SidePanel::left("rb_tree").resizable(true).default_width(260.0).min_width(160.0).frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 8.0, top: 0.0, bottom: 0.0 })).show_inside(ui, |ui| {
            style::list_frame().inner_margin(egui::Margin::same(6.0)).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal(|ui| {
                        folder_icon(ui);
                        let name = self.root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "/".into());
                        if ui.selectable_label(self.cwd.is_empty(), RichText::new(name).strong()).clicked() {
                            self.goto("");
                        }
                    });
                    self.tree_node(ui, "", 1);
                });
            });
        });

        // ---------------- folder contents
        let entries: Vec<Entry> = {
            let f = self.filter.to_lowercase();
            self.tree.get(&self.cwd).cloned().unwrap_or_default().into_iter().filter(|e| f.is_empty() || e.name.to_lowercase().contains(&f)).collect()
        };
        let mut open_dir: Option<String> = None;
        let mut cmd: Option<(&'static str, String)> = None;
        egui::CentralPanel::default().frame(egui::Frame::none()).show_inside(ui, |ui| {
            style::list_frame().show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                let row_h = ui.text_style_height(&egui::TextStyle::Body) + 8.0;
                let up = !self.cwd.is_empty();
                TableBuilder::new(ui)
                    .striped(false)
                    .resizable(true)
                    .sense(Sense::click())
                    .auto_shrink([false, false])
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::remainder().at_least(200.0).clip(true))
                    .column(Column::initial(90.0).clip(true))
                    .column(Column::initial(90.0).clip(true))
                    .header(row_h, |mut h| {
                        for t in ["Name", "Extension", "Size"] {
                            h.col(|ui| style::header_cell(ui, t));
                        }
                    })
                    .body(|body| {
                        body.rows(row_h, entries.len() + up as usize, |mut row| {
                            let i = row.index();
                            if up && i == 0 {
                                row.col(|ui| {
                                    folder_icon(ui);
                                    ui.label("..");
                                });
                                row.col(|_| {});
                                row.col(|_| {});
                                if row.response().double_clicked() {
                                    open_dir = Some(self.cwd.rsplit_once('/').map(|(p, _)| p.to_string()).unwrap_or_default());
                                }
                                return;
                            }
                            let e = &entries[i - up as usize];
                            row.set_selected(self.selected.as_deref() == Some(e.path.as_str()));
                            row.col(|ui| {
                                if e.is_dir {
                                    folder_icon(ui);
                                } else {
                                    file_icon(ui);
                                }
                                ui.add(egui::Label::new(&e.name).selectable(false).truncate());
                            });
                            row.col(|ui| {
                                if !e.is_dir {
                                    let ext = std::path::Path::new(&e.name).extension().map(|x| format!(".{}", x.to_string_lossy())).unwrap_or_default();
                                    ui.label(RichText::new(ext).color(style::MUTED));
                                }
                            });
                            row.col(|ui| {
                                if let Some(s) = e.size.filter(|_| !e.is_dir) {
                                    ui.label(RichText::new(human_size(s)).color(style::MUTED));
                                }
                            });
                            let r = row.response();
                            if r.clicked() || r.secondary_clicked() {
                                self.selected = Some(e.path.clone());
                            }
                            if r.double_clicked() {
                                if e.is_dir {
                                    open_dir = Some(e.path.clone());
                                } else {
                                    cmd = Some(("open", e.path.clone()));
                                }
                            }
                            let p = e.path.clone();
                            let is_dir = e.is_dir;
                            r.context_menu(|ui| {
                                ui.set_min_width(200.0);
                                let mut item = |ui: &mut egui::Ui, label: &str, c: &'static str| {
                                    if ui.button(label).clicked() {
                                        cmd = Some((c, p.clone()));
                                        ui.close_menu();
                                    }
                                };
                                if is_dir {
                                    item(ui, "Open folder", "cd");
                                    item(ui, "Show log", "log");
                                    item(ui, "Export this folder...", "export");
                                } else {
                                    item(ui, "Open", "open");
                                    item(ui, "Save as...", "save");
                                    ui.separator();
                                    item(ui, "Show log", "log");
                                    item(ui, "Blame...", "blame");
                                    item(ui, "Compare with working tree", "diff");
                                }
                                ui.separator();
                                item(ui, "Copy path to clipboard", "copy");
                            });
                        });
                    });
            });
        });
        if let Some(d) = open_dir {
            self.goto(&d);
        }
        if let Some((c, p)) = cmd {
            let abs = self.root.join(&p).to_string_lossy().to_string();
            match c {
                "cd" => self.goto(&p),
                "open" => self.open_file(&p),
                "save" => self.save_file(&p),
                "log" => act = Action::Spawn(vec!["log".into(), abs]),
                "blame" => act = Action::Spawn(vec!["blame".into(), abs, "--rev".into(), self.rev.clone()]),
                "diff" => act = Action::Spawn(vec!["diff".into(), abs, "--rev1".into(), self.rev.clone()]),
                "export" => act = Action::Spawn(vec!["export".into(), "--rev".into(), self.rev.clone(), "--subdir".into(), p.clone(), root_s.clone()]),
                "copy" => ui.ctx().copy_text(p),
                _ => {}
            }
        }
        act
    }
}
