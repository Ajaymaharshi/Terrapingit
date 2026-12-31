//! "Log Messages" dialog: commit graph, message pane and changed-files list.

use super::progress::Progress;
use super::{title_for, Action, Dialog};
use crate::git::{self, ChangedFile, Commit};
use crate::settings::Settings;
use crate::style;
use egui::{Color32, Pos2, RichText, Sense, Stroke, Vec2};
use egui_extras::{Column, TableBuilder};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// macOS system colours, one per graph lane.
const LANE_COLORS: [Color32; 8] = [
    Color32::from_rgb(0x00, 0x7a, 0xff), // systemBlue
    Color32::from_rgb(0x28, 0xcd, 0x41), // systemGreen
    Color32::from_rgb(0xff, 0x95, 0x00), // systemOrange
    Color32::from_rgb(0xaf, 0x52, 0xde), // systemPurple
    Color32::from_rgb(0x30, 0xb0, 0xc7), // systemTeal
    Color32::from_rgb(0xff, 0x2d, 0x55), // systemPink
    Color32::from_rgb(0x58, 0x56, 0xd6), // systemIndigo
    Color32::from_rgb(0xa2, 0x84, 0x5e), // systemBrown
];

#[derive(Clone, Default)]
struct GraphRow {
    lane: usize,
    top: Vec<(usize, usize)>,
    bottom: Vec<(usize, usize)>,
    width: usize,
}

fn build_graph(commits: &[Commit]) -> Vec<GraphRow> {
    let mut lanes: Vec<Option<String>> = vec![];
    let mut out = Vec::with_capacity(commits.len());
    for c in commits {
        let col = match lanes.iter().position(|l| l.as_deref() == Some(c.hash.as_str())) {
            Some(i) => i,
            None => match lanes.iter().position(|l| l.is_none()) {
                Some(i) => i,
                None => {
                    lanes.push(None);
                    lanes.len() - 1
                }
            },
        };
        let mut row = GraphRow { lane: col, ..Default::default() };
        for (j, l) in lanes.iter().enumerate() {
            if let Some(h) = l {
                row.top.push(if *h == c.hash { (j, col) } else { (j, j) });
            }
        }
        for l in lanes.iter_mut() {
            if l.as_deref() == Some(c.hash.as_str()) {
                *l = None;
            }
        }
        if lanes.len() <= col {
            lanes.resize(col + 1, None);
        }
        let mut new_targets = vec![];
        for (pi, p) in c.parents.iter().enumerate() {
            if let Some(k) = lanes.iter().position(|l| l.as_deref() == Some(p.as_str())) {
                new_targets.push(k);
                continue;
            }
            let k = if pi == 0 {
                col
            } else {
                match lanes.iter().enumerate().position(|(j, l)| l.is_none() && j > col) {
                    Some(k) => k,
                    None => {
                        lanes.push(None);
                        lanes.len() - 1
                    }
                }
            };
            if lanes[k].is_none() {
                lanes[k] = Some(p.clone());
            }
            new_targets.push(k);
        }
        for k in &new_targets {
            row.bottom.push((col, *k));
        }
        for (j, l) in lanes.iter().enumerate() {
            if l.is_some() && !new_targets.contains(&j) {
                row.bottom.push((j, j));
            }
        }
        while lanes.last().map(|l| l.is_none()).unwrap_or(false) {
            lanes.pop();
        }
        row.width = row.top.iter().chain(row.bottom.iter()).map(|(a, b)| a.max(b) + 1).max().unwrap_or(1).max(col + 1);
        out.push(row);
    }
    out
}

#[cfg(test)]
pub fn graph_width_for_test(c: &[Commit]) -> usize {
    build_graph(c).iter().map(|g| g.width).max().unwrap_or(0)
}

pub struct LogDlg {
    root: PathBuf,
    path: String,
    commits: Vec<Commit>,
    graph: Vec<GraphRow>,
    actions: HashMap<String, HashSet<char>>,
    selected: Option<usize>,
    message: String,
    files: Vec<ChangedFile>,
    filter: String,
    all_branches: bool,
    whole_project: bool,
    first_parent: bool,
    limit: usize,
    head: String,
    error: Option<String>,
    /// date range filter, YYYY-MM-DD (TortoiseSVN's From / To)
    date_from: String,
    date_to: String,
}

fn parse_day(s: &str, end: bool) -> Option<i64> {
    use chrono::{Local, NaiveDate, TimeZone};
    let d = NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()?;
    let t = if end { d.and_hms_opt(23, 59, 59)? } else { d.and_hms_opt(0, 0, 0)? };
    Local.from_local_datetime(&t).single().map(|x| x.timestamp())
}

impl LogDlg {
    pub fn new_with(root: PathBuf, path: String, all: bool) -> Self {
        let mut d = Self::new(root, path);
        if all {
            d.all_branches = true;
            d.reload();
        }
        d
    }

    pub fn new(root: PathBuf, path: String) -> Self {
        let limit = Settings::load().log_limit.max(10);
        let mut d = LogDlg {
            root,
            path,
            commits: vec![],
            graph: vec![],
            actions: HashMap::new(),
            selected: None,
            message: String::new(),
            files: vec![],
            filter: String::new(),
            all_branches: false,
            whole_project: false,
            first_parent: false,
            limit,
            head: String::new(),
            error: None,
            date_from: String::new(),
            date_to: String::new(),
        };
        d.reload();
        d
    }

    fn reload(&mut self) {
        let p = if self.whole_project { String::new() } else { self.path.clone() };
        self.head = git::run(&self.root, &["rev-parse", "HEAD"]).map(|s| s.trim().to_string()).unwrap_or_default();
        match git::log(&self.root, &p, self.all_branches, self.limit, self.first_parent) {
            Ok(c) => {
                self.graph = build_graph(&c);
                self.commits = c;
                self.error = None;
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        self.load_actions(&p);
        if self.selected.map(|s| s >= self.commits.len()).unwrap_or(true) {
            self.selected = if self.commits.is_empty() { None } else { Some(0) };
        }
        self.load_selection();
    }

    /// Per-commit action set (M/A/D/R) for the "Actions" column.
    fn load_actions(&mut self, path: &str) {
        self.actions.clear();
        let n = format!("-n{}", self.limit);
        let mut args = vec!["log", "--format=%x1e%H", "--name-status", "-M", n.as_str()];
        if self.all_branches {
            args.push("--all");
        }
        if !path.is_empty() {
            args.push("--");
            args.push(path);
        }
        if let Ok(s) = git::run(&self.root, &args) {
            for rec in s.split('\x1e').filter(|r| !r.trim().is_empty()) {
                let mut lines = rec.lines();
                let hash = lines.next().unwrap_or("").trim().to_string();
                let set: HashSet<char> = lines.filter_map(|l| l.chars().next()).filter(|c| c.is_ascii_uppercase()).collect();
                self.actions.insert(hash, set);
            }
        }
    }

    fn load_selection(&mut self) {
        if let Some(i) = self.selected {
            if let Some(c) = self.commits.get(i) {
                self.message = git::full_message(&self.root, &c.hash);
                self.files = git::commit_files(&self.root, &c.hash);
                return;
            }
        }
        self.message.clear();
        self.files.clear();
    }

    fn visible(&self) -> Vec<usize> {
        let f = self.filter.to_lowercase();
        let (from, to) = (parse_day(&self.date_from, false), parse_day(&self.date_to, true));
        (0..self.commits.len())
            .filter(|i| {
                let c = &self.commits[*i];
                if from.map(|t| c.time < t).unwrap_or(false) || to.map(|t| c.time > t).unwrap_or(false) {
                    return false;
                }
                if f.is_empty() {
                    return true;
                }
                c.subject.to_lowercase().contains(&f) || c.author.to_lowercase().contains(&f) || c.hash.starts_with(&f) || c.refs.iter().any(|r| r.name.to_lowercase().contains(&f))
            })
            .collect()
    }

    fn commit_menu(&mut self, ui: &mut egui::Ui, idx: usize, act: &mut Action) {
        let c = self.commits[idx].clone();
        let root = self.root.to_string_lossy().to_string();
        let rs = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<String>>();
        ui.set_min_width(280.0);
        let target = if self.path.is_empty() || self.whole_project { root.clone() } else { self.root.join(&self.path).to_string_lossy().to_string() };
        if ui.button("Compare with working tree").clicked() {
            *act = Action::Spawn(rs(&["udiff", "--rev1", &c.hash, &target]));
            ui.close_menu();
        }
        if ui.button("Show changes as unified diff").clicked() {
            *act = Action::Spawn(rs(&["udiff", "--commit", &c.hash, &target]));
            ui.close_menu();
        }
        if ui.button("Browse repository").clicked() {
            *act = Action::Spawn(rs(&["repobrowser", "--rev", &c.hash, &root]));
            ui.close_menu();
        }
        ui.separator();
        let branch = git::current_branch(&self.root);
        if ui.button(format!("Switch/Checkout to \"{}\"...", git::short(&c.hash))).clicked() {
            *act = Action::Spawn(rs(&["switch", "--rev", &c.hash, &root]));
            ui.close_menu();
        }
        if ui.button("Create Branch at this version...").clicked() {
            *act = Action::Spawn(rs(&["branch", "--rev", &c.hash, &root]));
            ui.close_menu();
        }
        if ui.button("Create Tag at this version...").clicked() {
            *act = Action::Spawn(rs(&["tag", "--rev", &c.hash, &root]));
            ui.close_menu();
        }
        ui.menu_button(format!("Reset \"{}\" to this...", branch), |ui| {
            for (label, mode) in [("Soft: Leave working tree and index untouched", "--soft"), ("Mixed: Leave working tree untouched, reset index", "--mixed"), ("Hard: Reset working tree and index (discard all local changes)", "--hard")] {
                if ui.button(label).clicked() {
                    *act = Action::Replace(Box::new(Progress::new(self.root.clone(), "Reset", vec![rs(&["reset", mode, &c.hash])])));
                    ui.close_menu();
                }
            }
        });
        ui.separator();
        if ui.button("Revert change by this commit").clicked() {
            *act = Action::Spawn(rs(&["exec", &root, "--title", "Revert", "--", "revert", "--no-edit", &c.hash]));
            ui.close_menu();
        }
        if ui.button("Cherry Pick this commit...").clicked() {
            *act = Action::Spawn(rs(&["exec", &root, "--title", "Cherry Pick", "--", "cherry-pick", &c.hash]));
            ui.close_menu();
        }
        if ui.button("Merge to \"".to_string() + &branch + "\"...").clicked() {
            *act = Action::Spawn(rs(&["exec", &root, "--title", "Merge", "--", "merge", "--no-edit", &c.hash]));
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Export this version...").clicked() {
            *act = Action::Spawn(rs(&["export", "--rev", &c.hash, &root]));
            ui.close_menu();
        }
        if ui.button("Create patch from this commit...").clicked() {
            let name = format!("{}.patch", git::short(&c.hash));
            if let Some(f) = rfd::FileDialog::new().set_file_name(&name).add_filter("Patch", &["patch"]).save_file() {
                match git::run_raw(&self.root, &["format-patch", "-1", "--stdout", &c.hash]) {
                    Ok(d) => {
                        let _ = std::fs::write(&f, d);
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Copy SHA-1 to clipboard").clicked() {
            ui.ctx().copy_text(c.hash.clone());
            ui.close_menu();
        }
        if ui.button("Copy to clipboard").clicked() {
            ui.ctx().copy_text(git::full_message(&self.root, &c.hash));
            ui.close_menu();
        }
    }

    fn paint_graph(&self, ui: &mut egui::Ui, i: usize, row_h: f32) {
        let g = &self.graph[i];
        let lane_w = 12.0;
        let w = (g.width as f32 * lane_w + 8.0).min(ui.available_width());
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::hover());
        // table rows are separated by item_spacing.y; extend lines so they join up
        let gap = ui.spacing().item_spacing.y / 2.0 + 0.5;
        let rect = rect.expand2(Vec2::new(0.0, gap));
        let p = ui.painter().with_clip_rect(rect);
        let x = |l: usize| rect.left() + 8.0 + l as f32 * lane_w;
        let (top, mid, bot) = (rect.top(), rect.center().y, rect.bottom());
        for (a, b) in &g.top {
            p.line_segment([Pos2::new(x(*a), top), Pos2::new(x(*b), mid)], Stroke::new(1.6_f32, LANE_COLORS[b % 8]));
        }
        for (a, b) in &g.bottom {
            p.line_segment([Pos2::new(x(*a), mid), Pos2::new(x(*b), bot)], Stroke::new(1.6_f32, LANE_COLORS[b % 8]));
        }
        let c = Pos2::new(x(g.lane), mid);
        let is_head = self.commits[i].hash == self.head;
        let col = LANE_COLORS[g.lane % 8];
        if is_head {
            p.circle(c, 5.0, Color32::WHITE, Stroke::new(2.0_f32, col));
        } else {
            p.circle_filled(c, 4.0, col);
        }
    }

    fn paint_actions(&self, ui: &mut egui::Ui, hash: &str) {
        if let Some(set) = self.actions.get(hash) {
            for (ch, st) in [('M', git::FileStatus::Modified), ('A', git::FileStatus::Added), ('D', git::FileStatus::Deleted), ('R', git::FileStatus::Renamed)] {
                if set.contains(&ch) {
                    style::status_icon(ui, Some(st));
                    ui.add_space(-4.0);
                }
            }
        }
    }
}

impl Dialog for LogDlg {
    fn title(&self) -> String {
        let what = if self.path.is_empty() { "Log Messages".to_string() } else { format!("Log Messages - {}", self.path) };
        title_for(&self.root, &what)
    }
    fn size(&self) -> [f32; 2] {
        [1100.0, 780.0]
    }
    fn min_size(&self) -> [f32; 2] {
        [700.0, 500.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        let row_h = ui.text_style_height(&egui::TextStyle::Body) + 6.0;

        // ---------------- top filter bar
        egui::TopBottomPanel::top("log_top").frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 0.0, bottom: 6.0 })).show_separator_line(false).show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Branch:");
                ui.label(RichText::new(git::current_branch(&self.root)).color(style::LINK).strong());
                ui.add_space(12.0);
                ui.label("🔍");
                ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Filter by messages, authors, SHA-1, refs").desired_width(360.0));
                if !self.filter.is_empty() && ui.small_button("✖").clicked() {
                    self.filter.clear();
                }
                ui.add_space(12.0);
                ui.label("From:");
                let bad = |s: &str| !s.trim().is_empty() && parse_day(s, false).is_none();
                let df = bad(&self.date_from);
                ui.add(egui::TextEdit::singleline(&mut self.date_from).hint_text("YYYY-MM-DD").desired_width(96.0).text_color_opt(df.then_some(crate::style::TEXT_ERROR)));
                ui.label("To:");
                let dt = bad(&self.date_to);
                ui.add(egui::TextEdit::singleline(&mut self.date_to).hint_text("YYYY-MM-DD").desired_width(96.0).text_color_opt(dt.then_some(crate::style::TEXT_ERROR)));
            });
        });

        // ---------------- bottom bar
        let visible = self.visible();
        let mut reload = false;
        let mut reload_btn = false;
        let mut new_limit = None;
        let info = match (visible.first(), visible.last()) {
            (Some(a), Some(b)) => format!("Showing {} revision(s), from {} to {}", visible.len(), git::short(&self.commits[*b].hash), git::short(&self.commits[*a].hash)),
            _ => "Showing 0 revision(s)".into(),
        };
        let has_path = !self.path.is_empty();
        let (mut all, mut whole, mut fp) = (self.all_branches, self.whole_project, self.first_parent);
        let limit = self.limit;
        let root = self.root.clone();
        super::bottom_two_rows(
            ui,
            "log_bottom",
            |ui| {
                reload |= crate::style::checkbox(ui, &mut all, "All Branches").changed();
                if has_path {
                    reload |= crate::style::checkbox(ui, &mut whole, "Show Whole Project").changed();
                }
                reload |= crate::style::checkbox(ui, &mut fp, "First parent only").changed();
                ui.add_space(12.0);
                ui.label(&info);
            },
            |ui| {
                if style::default_button(ui, "OK").clicked() {
                    act = Action::Close;
                }
                if style::button(ui, "Statistics").clicked() {
                    let mut a = vec!["statistics".to_string()];
                    if self.all_branches {
                        a.push("--all".into());
                    }
                    a.push(if has_path && !self.whole_project { root.join(&self.path).to_string_lossy().to_string() } else { root.to_string_lossy().to_string() });
                    act = Action::Spawn(a);
                }
                if style::button(ui, "Refresh").clicked() || ui.input(|i| i.key_pressed(egui::Key::F5)) {
                    reload_btn = true;
                }
                ui.menu_button(if limit >= 100000 { "Show All ▾".to_string() } else { format!("Show {limit} ▾") }, |ui| {
                    for n in [100usize, 500, 1000, 5000, 100000] {
                        if ui.button(if n >= 100000 { "Show All".to_string() } else { format!("Show {n}") }).clicked() {
                            new_limit = Some(n);
                            ui.close_menu();
                        }
                    }
                });
            },
        );
        reload |= reload_btn;
        self.all_branches = all;
        self.whole_project = whole;
        self.first_parent = fp;
        if let Some(n) = new_limit {
            self.limit = n;
            reload = true;
        }
        if reload {
            self.reload();
        }

        // ---------------- changed files (bottom pane)
        egui::TopBottomPanel::bottom("log_files").resizable(true).default_height(190.0).min_height(80.0).frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 4.0, bottom: 0.0 })).show_inside(ui, |ui| {
            let w_ext = style::col_w(ui, "Extension", &[".json"]);
            let w_status = style::col_w(ui, "Status", &["Type changed"]);
            let w_add = style::col_w(ui, "Lines added", &["99999"]);
            let w_rem = style::col_w(ui, "Lines removed", &["99999"]);
            style::list_frame().show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.spacing_mut().item_spacing.x = 6.0;
                let mut open: Option<ChangedFile> = None;
                let hash = self.selected.and_then(|i| self.commits.get(i)).map(|c| c.hash.clone()).unwrap_or_default();
                TableBuilder::new(ui)
                    .striped(true)
                    .id_salt("log_files_tbl")
                    .resizable(true)
                    .sense(Sense::click())
                    .auto_shrink([false, false])
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::remainder().at_least(160.0).clip(true))
                    .column(Column::exact(w_ext).clip(true))
                    .column(Column::exact(w_status).clip(true))
                    .column(Column::exact(w_add).clip(true))
                    .column(Column::exact(w_rem).clip(true))
                    .header(row_h, |mut h| {
                        for t in ["Path", "Extension", "Status", "Lines added", "Lines removed"] {
                            h.col(|ui| {
                                crate::style::header_cell(ui, t);
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(row_h, self.files.len(), |mut row| {
                            let f = self.files[row.index()].clone();
                            let col = style::action_color(f.action);
                            row.col(|ui| {
                                let st = match f.action {
                                    'A' => git::FileStatus::Added,
                                    'D' => git::FileStatus::Deleted,
                                    'R' => git::FileStatus::Renamed,
                                    _ => git::FileStatus::Modified,
                                };
                                style::status_icon(ui, Some(st));
                                let t = match &f.old_path {
                                    Some(o) => format!("{} (from {})", f.path, o),
                                    None => f.path.clone(),
                                };
                                ui.add(egui::Label::new(RichText::new(t).color(col)).truncate().selectable(false));
                            });
                            row.col(|ui| {
                                ui.label(RichText::new(std::path::Path::new(&f.path).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default()).color(col));
                            });
                            row.col(|ui| {
                                ui.label(RichText::new(style::action_label(f.action)).color(col));
                            });
                            row.col(|ui| {
                                ui.label(f.added.map(|v| v.to_string()).unwrap_or_else(|| "-".into()));
                            });
                            row.col(|ui| {
                                ui.label(f.removed.map(|v| v.to_string()).unwrap_or_else(|| "-".into()));
                            });
                            let r = row.response();
                            if r.double_clicked() {
                                open = Some(f.clone());
                            }
                            r.context_menu(|ui| {
                                if ui.button("Compare with previous revision").clicked() {
                                    open = Some(f.clone());
                                    ui.close_menu();
                                }
                                if ui.button("Compare with working tree").clicked() {
                                    crate::spawn_self(&["diff".into(), self.root.join(&f.path).to_string_lossy().to_string(), "--rev1".into(), hash.clone()]);
                                    ui.close_menu();
                                }
                                if ui.button("Unified diff").clicked() {
                                    crate::spawn_self(&["udiff".into(), "--commit".into(), hash.clone(), self.root.join(&f.path).to_string_lossy().to_string()]);
                                    ui.close_menu();
                                }
                                ui.separator();
                                if f.action != 'D' {
                                    if ui.button("Blame...").clicked() {
                                        crate::spawn_self(&["blame".into(), self.root.join(&f.path).to_string_lossy().to_string(), "--rev".into(), hash.clone()]);
                                        ui.close_menu();
                                    }
                                    if ui.button("Open this revision").clicked() {
                                        if let Some(d) = git::show_file(&self.root, &hash, &f.path) {
                                            let name = std::path::Path::new(&f.path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                            let dir = std::env::temp_dir().join("terrapin-browse").join(git::short(&hash));
                                            let _ = std::fs::create_dir_all(&dir);
                                            if std::fs::write(dir.join(&name), d).is_ok() {
                                                crate::filelist::open_path(&dir.join(&name));
                                            }
                                        }
                                        ui.close_menu();
                                    }
                                    if ui.button("Save revision to...").clicked() {
                                        let name = std::path::Path::new(&f.path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                                        if let (Some(dest), Some(d)) = (rfd::FileDialog::new().set_file_name(&name).save_file(), git::show_file(&self.root, &hash, &f.path)) {
                                            let _ = std::fs::write(dest, d);
                                        }
                                        ui.close_menu();
                                    }
                                    if ui.button("Revert to this revision").on_hover_text("Put this version of the file in the working tree (git checkout <commit> -- file)").clicked() {
                                        crate::spawn_self(&["exec".into(), self.root.to_string_lossy().to_string(), "--title".into(), "Revert to revision".into(), "--".into(), "checkout".into(), hash.clone(), "--".into(), f.path.clone()]);
                                        ui.close_menu();
                                    }
                                }
                                if ui.button("Show log of this file").clicked() {
                                    crate::spawn_self(&["log".into(), self.root.join(&f.path).to_string_lossy().to_string()]);
                                    ui.close_menu();
                                }
                                if ui.button("Copy path").clicked() {
                                    ui.ctx().copy_text(f.path.clone());
                                    ui.close_menu();
                                }
                            });
                        });
                    });
                if let Some(f) = open {
                    act = Action::Spawn(vec![
                        "diff".into(),
                        self.root.join(&f.path).to_string_lossy().to_string(),
                        "--rev1".into(),
                        format!("{}^", hash),
                        "--rev2".into(),
                        hash.clone(),
                    ]);
                }
            });
        });

        // ---------------- message pane (middle)
        egui::TopBottomPanel::bottom("log_msg").resizable(true).default_height(160.0).min_height(60.0).frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 4.0, bottom: 0.0 })).show_inside(ui, |ui| {
            style::list_frame().show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let mut m = self.message.as_str();
                    ui.add(egui::TextEdit::multiline(&mut m).font(egui::TextStyle::Monospace).frame(false).desired_width(f32::INFINITY));
                });
            });
        });

        // ---------------- commit list (top)
        egui::CentralPanel::default().frame(egui::Frame::none()).show_inside(ui, |ui| {
            if let Some(e) = &self.error {
                ui.colored_label(crate::style::TEXT_ERROR, e);
            }
            let mut clicked = None;
            let mut menu_act = Action::None;
            let graph_w = (self.graph.iter().map(|g| g.width).max().unwrap_or(1) as f32 * 12.0 + 12.0).clamp(style::col_w(ui, "Graph", &[]), 220.0);
            let w_actions = style::col_w(ui, "Actions", &[]).max(4.0 * 12.0);
            let w_author = style::col_w(ui, "Author", &["Firstname Lastname"]);
            let w_date = style::col_w(ui, "Date", &["2026-12-30 14:18:57"]);
            let w_sha = style::col_w(ui, "SHA-1", &["00000000"]);
            style::list_frame().show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.spacing_mut().item_spacing.x = 6.0;
                TableBuilder::new(ui)
                    .striped(true)
                    .id_salt("log_tbl")
                    .resizable(true)
                    .sense(Sense::click())
                    .auto_shrink([false, false])
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::exact(graph_w))
                    .column(Column::exact(w_actions).clip(true))
                    .column(Column::remainder().at_least(200.0).clip(true))
                    .column(Column::initial(w_author).at_least(80.0).clip(true))
                    .column(Column::exact(w_date).clip(true))
                    .column(Column::exact(w_sha).clip(true))
                    .header(row_h, |mut h| {
                        for t in ["Graph", "Actions", "Message", "Author", "Date", "SHA-1"] {
                            h.col(|ui| {
                                crate::style::header_cell(ui, t);
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(row_h, visible.len(), |mut row| {
                            let i = visible[row.index()];
                            row.set_selected(self.selected == Some(i));
                            let c = self.commits[i].clone();
                            row.col(|ui| {
                                if self.filter.is_empty() {
                                    self.paint_graph(ui, i, row_h);
                                }
                            });
                            row.col(|ui| self.paint_actions(ui, &c.hash));
                            row.col(|ui| {
                                for r in &c.refs {
                                    style::ref_label(ui, r);
                                }
                                let bold = c.hash == self.head;
                                let t = RichText::new(&c.subject);
                                ui.add(egui::Label::new(if bold { t.strong() } else { t }).truncate().selectable(false));
                            });
                            row.col(|ui| {
                                ui.add(egui::Label::new(&c.author).truncate().selectable(false)).on_hover_text(&c.email);
                            });
                            row.col(|ui| {
                                ui.add(egui::Label::new(style::fmt_time(c.time)).selectable(false));
                            });
                            row.col(|ui| {
                                ui.add(egui::Label::new(RichText::new(git::short(&c.hash)).monospace()).selectable(false));
                            });
                            let r = row.response();
                            if r.clicked() || r.secondary_clicked() {
                                clicked = Some(i);
                            }
                            r.context_menu(|ui| self.commit_menu(ui, i, &mut menu_act));
                        });
                    });
            });
            if let Some(i) = clicked {
                if self.selected != Some(i) {
                    self.selected = Some(i);
                    self.load_selection();
                }
            }
            if !matches!(menu_act, Action::None) {
                act = menu_act;
            }
            // keyboard navigation
            let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
            if (up || down) && !visible.is_empty() {
                let pos = self.selected.and_then(|s| visible.iter().position(|v| *v == s)).unwrap_or(0);
                let np = if up { pos.saturating_sub(1) } else { (pos + 1).min(visible.len() - 1) };
                self.selected = Some(visible[np]);
                self.load_selection();
            }
        });
        act
    }
}
