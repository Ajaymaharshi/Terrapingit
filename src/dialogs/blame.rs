//! TerrapinBlame: the blame viewer, modelled on TortoiseBlame.
//!
//! Every line shows the commit, author and date that last changed it. Lines
//! from the same commit are grouped, newer changes are tinted warmer, and the
//! selected commit's message appears at the bottom. From a line you can blame
//! the revision before it, show the change as a diff, or open the log.

use super::{Action, Dialog};
use crate::git::{self, BlameCommit, BlameLine};
use crate::style;
use egui::{Color32, RichText, Sense, Stroke, TextEdit};
use std::collections::HashMap;
use std::path::PathBuf;

pub struct BlameDlg {
    root: PathBuf,
    path: String,
    /// revision being blamed ("" = working tree)
    rev: String,
    /// earlier revisions we came from, for "Back"
    history: Vec<(String, String)>,
    lines: Vec<BlameLine>,
    commits: HashMap<String, BlameCommit>,
    error: Option<String>,
    selected: Option<String>,
    find: String,
    color_by_age: bool,
    ignore_ws: bool,
    follow_moves: bool,
    min_t: i64,
    max_t: i64,
    scroll_to: Option<usize>,
}

impl BlameDlg {
    pub fn new(root: PathBuf, path: String, rev: Option<String>) -> Self {
        let mut d = BlameDlg {
            root,
            path,
            rev: rev.unwrap_or_default(),
            history: vec![],
            lines: vec![],
            commits: HashMap::new(),
            error: None,
            selected: None,
            find: String::new(),
            color_by_age: true,
            ignore_ws: false,
            follow_moves: false,
            min_t: 0,
            max_t: 0,
            scroll_to: None,
        };
        d.load();
        d
    }

    fn load(&mut self) {
        match git::blame(&self.root, &self.rev, &self.path, self.ignore_ws, self.follow_moves) {
            Ok((l, c)) => {
                self.lines = l;
                self.commits = c;
                self.error = None;
            }
            Err(e) => {
                self.lines.clear();
                self.commits.clear();
                self.error = Some(format!("{e:#}"));
            }
        }
        let times: Vec<i64> = self.commits.values().map(|c| c.time).filter(|t| *t > 0).collect();
        self.min_t = times.iter().copied().min().unwrap_or(0);
        self.max_t = times.iter().copied().max().unwrap_or(0);
    }

    fn is_uncommitted(hash: &str) -> bool {
        hash.chars().all(|c| c == '0')
    }

    /// Background for a line: warmer = more recent, like TortoiseBlame.
    fn age_color(&self, hash: &str) -> Color32 {
        if Self::is_uncommitted(hash) {
            return Color32::from_rgb(232, 245, 233);
        }
        let t = self.commits.get(hash).map(|c| c.time).unwrap_or(self.min_t);
        let span = (self.max_t - self.min_t).max(1) as f32;
        let f = ((t - self.min_t) as f32 / span).clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * f) as u8;
        Color32::from_rgb(lerp(255, 255), lerp(255, 233), lerp(255, 204))
    }

    /// Blame the file as it was just before `hash` changed it.
    fn blame_previous(&mut self, hash: &str) {
        let Some(c) = self.commits.get(hash) else { return };
        let (prev, file) = match &c.previous {
            Some(p) => (p.clone(), c.filename.clone()),
            None => {
                self.error = Some(format!("{} is where this file was created; there is no earlier revision.", git::short(hash)));
                return;
            }
        };
        self.history.push((self.rev.clone(), self.path.clone()));
        self.rev = prev;
        self.path = file;
        self.selected = None;
        self.load();
    }

    fn find_next(&mut self) {
        let f = self.find.to_lowercase();
        if f.is_empty() {
            return;
        }
        let start = self.scroll_to.map(|s| s + 1).unwrap_or(0);
        let n = self.lines.len();
        for k in 0..n {
            let i = (start + k) % n;
            let l = &self.lines[i];
            let author = self.commits.get(&l.hash).map(|c| c.author.to_lowercase()).unwrap_or_default();
            if l.text.to_lowercase().contains(&f) || author.contains(&f) || l.hash.starts_with(&f) {
                self.scroll_to = Some(i);
                self.selected = Some(l.hash.clone());
                return;
            }
        }
    }
}

impl Dialog for BlameDlg {
    fn title(&self) -> String {
        let name = std::path::Path::new(&self.path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        format!("{} - Blame - TerrapinGit", name)
    }
    fn size(&self) -> [f32; 2] {
        [1180.0, 780.0]
    }
    fn min_size(&self) -> [f32; 2] {
        [640.0, 420.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        let root_s = self.root.to_string_lossy().to_string();
        let abs = self.root.join(&self.path).to_string_lossy().to_string();

        // ---------------- toolbar
        egui::TopBottomPanel::top("bl_tb").frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 0.0, bottom: 8.0 })).show_separator_line(false).show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&self.path).strong());
                let rev_txt = if self.rev.is_empty() { "working tree".to_string() } else { format!("at {}", git::short(&self.rev)) };
                ui.label(RichText::new(rev_txt).color(style::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let r = ui.add(TextEdit::singleline(&mut self.find).desired_width(220.0).hint_text("Find text, author or SHA-1  (Enter)"));
                    if (r.lost_focus() && enter) || ui.input(|i| i.key_pressed(egui::Key::F3)) {
                        self.find_next();
                        r.request_focus();
                    }
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.history.is_empty(), egui::Button::new("⬅ Back")).clicked() {
                    if let Some((r, p)) = self.history.pop() {
                        self.rev = r;
                        self.path = p;
                        self.load();
                    }
                }
                let sel = self.selected.clone().filter(|h| !Self::is_uncommitted(h));
                if ui.add_enabled(sel.is_some(), egui::Button::new("Blame previous revision")).on_hover_text("Blame the file as it was before the selected commit").clicked() {
                    if let Some(h) = &sel {
                        self.blame_previous(h);
                    }
                }
                if ui.add_enabled(sel.is_some(), egui::Button::new("Show changes")).on_hover_text("Diff of the selected commit for this file").clicked() {
                    if let Some(h) = &sel {
                        let file = self.commits.get(h).map(|c| c.filename.clone()).unwrap_or(self.path.clone());
                        act = Action::Spawn(vec!["diff".into(), self.root.join(&file).to_string_lossy().to_string(), "--rev1".into(), format!("{h}^"), "--rev2".into(), h.clone()]);
                    }
                }
                if ui.button("Show log").clicked() {
                    act = Action::Spawn(vec!["log".into(), abs.clone()]);
                }
                ui.separator();
                ui.toggle_value(&mut self.color_by_age, "Color by age");
                if ui.toggle_value(&mut self.ignore_ws, "Ignore whitespace").changed() {
                    self.load();
                }
                if ui.toggle_value(&mut self.follow_moves, "Detect moved lines").on_hover_text("git blame -M -C").changed() {
                    self.load();
                }
            });
        });

        // ---------------- commit info (bottom)
        egui::TopBottomPanel::bottom("bl_info").resizable(true).default_height(110.0).min_height(60.0).frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 8.0, bottom: 0.0 })).show_inside(ui, |ui| {
            style::list_frame().inner_margin(egui::Margin::same(8.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(ui.available_height());
                match self.selected.as_ref() {
                    Some(h) if Self::is_uncommitted(h) => {
                        ui.label(RichText::new("Not committed yet — local change in the working tree.").color(style::MUTED));
                    }
                    Some(h) => {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.add(egui::Label::new(RichText::new(git::full_message(&self.root, h)).monospace()).wrap());
                        });
                    }
                    None => {
                        ui.label(RichText::new("Click a line to see the commit that last changed it. Double-click to see that change.").color(style::MUTED));
                    }
                }
            });
        });

        // ---------------- lines
        egui::CentralPanel::default().frame(egui::Frame::none()).show_inside(ui, |ui| {
            if let Some(e) = &self.error {
                ui.colored_label(Color32::from_rgb(200, 0, 0), e);
                if self.lines.is_empty() {
                    return;
                }
            }
            let font = egui::FontId::monospace(ui.text_style_height(&egui::TextStyle::Monospace) - 1.0);
            let row_h = font.size + 6.0;
            let char_w = ui.fonts(|f| f.glyph_width(&font, '0'));
            let digits = (self.lines.len().max(1) as f32).log10().floor() as usize + 1;
            let w_line = char_w * digits.max(3) as f32 + 12.0;
            let w_rev = char_w * 8.0 + 14.0;
            let w_date = char_w * 10.0 + 14.0;
            let w_author = 150.0;
            let gutter = w_rev + w_author + w_date + w_line;
            let selected = self.selected.clone();
            let scroll_to = self.scroll_to;
            style::list_frame().inner_margin(egui::Margin::same(0.0)).show(ui, |ui| {
                let mut sa = egui::ScrollArea::both().auto_shrink([false, false]);
                if let Some(r) = scroll_to {
                    if ui.ctx().input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::F3)) {
                        sa = sa.vertical_scroll_offset((r.saturating_sub(5)) as f32 * row_h);
                    }
                }
                let mut clicked: Option<(String, bool)> = None;
                sa.show_rows(ui, row_h, self.lines.len(), |ui, range| {
                    let width = ui.available_width().max(gutter + 400.0);
                    for i in range {
                        let l = &self.lines[i];
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, row_h), Sense::click());
                        let p = ui.painter();
                        let first_of_block = i == 0 || self.lines[i - 1].hash != l.hash;
                        let is_sel = selected.as_deref() == Some(l.hash.as_str());
                        let info_bg = if is_sel { style::SEL_BG } else if self.color_by_age { self.age_color(&l.hash) } else { Color32::WHITE };
                        let info_rect = egui::Rect::from_min_size(rect.min, egui::vec2(gutter - w_line, row_h));
                        p.rect_filled(info_rect, 0.0, info_bg);
                        let code_bg = if is_sel { Color32::from_rgb(240, 246, 255) } else if scroll_to == Some(i) { Color32::from_rgb(255, 250, 205) } else { Color32::WHITE };
                        p.rect_filled(egui::Rect::from_min_max(egui::pos2(rect.left() + gutter, rect.top()), rect.max), 0.0, code_bg);
                        if first_of_block && i > 0 {
                            p.line_segment([rect.left_top(), egui::pos2(rect.left() + gutter - w_line, rect.top())], Stroke::new(1.0_f32, style::ETCH));
                        }
                        let y = rect.center().y;
                        if first_of_block {
                            let (rev, author, date) = if Self::is_uncommitted(&l.hash) {
                                ("—".to_string(), "Not committed".to_string(), String::new())
                            } else {
                                let c = self.commits.get(&l.hash);
                                (
                                    git::short(&l.hash).to_string(),
                                    c.map(|c| c.author.clone()).unwrap_or_default(),
                                    c.map(|c| style::fmt_time(c.time).chars().take(10).collect()).unwrap_or_default(),
                                )
                            };
                            let clip = |x0: f32, w: f32| p.with_clip_rect(egui::Rect::from_min_size(egui::pos2(x0, rect.top()), egui::vec2(w - 6.0, row_h)));
                            clip(rect.left() + 6.0, w_rev).text(egui::pos2(rect.left() + 6.0, y), egui::Align2::LEFT_CENTER, rev, font.clone(), style::ACCENT);
                            clip(rect.left() + w_rev, w_author).text(egui::pos2(rect.left() + w_rev, y), egui::Align2::LEFT_CENTER, author, egui::FontId::proportional(font.size), style::TEXT);
                            clip(rect.left() + w_rev + w_author, w_date).text(egui::pos2(rect.left() + w_rev + w_author, y), egui::Align2::LEFT_CENTER, date, font.clone(), style::MUTED);
                        }
                        // line number gutter
                        let ln_rect = egui::Rect::from_min_size(egui::pos2(rect.left() + gutter - w_line, rect.top()), egui::vec2(w_line, row_h));
                        p.rect_filled(ln_rect, 0.0, style::HEADER_BG);
                        p.text(egui::pos2(ln_rect.right() - 6.0, y), egui::Align2::RIGHT_CENTER, (i + 1).to_string(), font.clone(), style::MUTED);
                        p.text(egui::pos2(rect.left() + gutter + 8.0, y), egui::Align2::LEFT_CENTER, l.text.replace('\t', "    "), font.clone(), style::TEXT);
                        if resp.clicked() {
                            clicked = Some((l.hash.clone(), false));
                        }
                        if resp.double_clicked() {
                            clicked = Some((l.hash.clone(), true));
                        }
                        let h = l.hash.clone();
                        resp.context_menu(|ui| {
                            if Self::is_uncommitted(&h) {
                                ui.label(RichText::new("Local change, not committed").color(style::MUTED));
                                return;
                            }
                            if ui.button("Blame previous revision").clicked() {
                                clicked = Some((format!("prev:{h}"), false));
                                ui.close_menu();
                            }
                            if ui.button("Show changes (diff)").clicked() {
                                clicked = Some((h.clone(), true));
                                ui.close_menu();
                            }
                            if ui.button("Show log").clicked() {
                                clicked = Some((format!("log:{h}"), false));
                                ui.close_menu();
                            }
                            if ui.button("Copy SHA-1 to clipboard").clicked() {
                                ui.ctx().copy_text(h.clone());
                                ui.close_menu();
                            }
                        });
                    }
                });
                if let Some((h, double)) = clicked {
                    if let Some(p) = h.strip_prefix("prev:") {
                        let p = p.to_string();
                        self.blame_previous(&p);
                    } else if h.starts_with("log:") {
                        act = Action::Spawn(vec!["log".into(), abs.clone()]);
                    } else {
                        self.selected = Some(h.clone());
                        if double && !Self::is_uncommitted(&h) {
                            let file = self.commits.get(&h).map(|c| c.filename.clone()).unwrap_or(self.path.clone());
                            act = Action::Spawn(vec!["diff".into(), self.root.join(&file).to_string_lossy().to_string(), "--rev1".into(), format!("{h}^"), "--rev2".into(), h.clone()]);
                        }
                    }
                }
            });
        });
        let _ = root_s;
        act
    }
}
