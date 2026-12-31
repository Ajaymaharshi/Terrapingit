//! TerrapinMerge: a two-pane side-by-side diff viewer modelled on TortoiseGitMerge.

use super::{Action, Dialog};
use crate::git;
use crate::settings::Settings;
use egui::{Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use similar::{ChangeTag, DiffOp, TextDiff};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq)]
enum RowKind {
    Equal,
    Removed,
    Added,
    Changed,
}

struct Row {
    left: Option<(usize, String)>,
    right: Option<(usize, String)>,
    kind: RowKind,
}

pub struct DiffDlg {
    root: PathBuf,
    path: String,
    left_title: String,
    right_title: String,
    left_text: String,
    right_text: String,
    rows: Vec<Row>,
    blocks: Vec<usize>,
    current_block: Option<usize>,
    scroll_to: Option<usize>,
    ignore_ws: bool,
    binary: bool,
    added: usize,
    removed: usize,
    show_inline: bool,
    in_repo: bool,
}

const LEFT_BG_REMOVED: Color32 = Color32::from_rgb(255, 200, 200);
const LEFT_BG_REMOVED_WORD: Color32 = Color32::from_rgb(255, 140, 140);
const RIGHT_BG_ADDED: Color32 = Color32::from_rgb(255, 255, 160);
const RIGHT_BG_ADDED_WORD: Color32 = Color32::from_rgb(240, 220, 60);
const EMPTY_BG: Color32 = Color32::from_rgb(236, 238, 241);
const GUTTER_BG: Color32 = Color32::from_rgb(246, 247, 249);

impl DiffDlg {
    /// rev1 = base revision (default HEAD), rev2 = other revision (default: working tree).
    pub fn open(root: PathBuf, path: String, rev1: Option<String>, rev2: Option<String>) -> Box<dyn Dialog> {
        let rev1 = rev1.unwrap_or_else(|| "HEAD".into());
        let left = git::show_file(&root, &rev1, &path).unwrap_or_default();
        let (right, right_title) = match &rev2 {
            Some(r) => (git::show_file(&root, r, &path).unwrap_or_default(), format!("{} ({})", path, git::short(r))),
            None => (std::fs::read(root.join(&path)).unwrap_or_default(), format!("{} (Working Tree)", path)),
        };
        let left_title = format!("{} ({})", path, if rev1 == "HEAD" { "Base".to_string() } else { git::short(&rev1).to_string() });

        // External diff tool configured in Settings > Diff Viewer?
        let ext = Settings::load().external_diff;
        if !ext.trim().is_empty() {
            let dir = std::env::temp_dir().join(format!("terrapin-diff-{}", std::process::id()));
            let _ = std::fs::create_dir_all(&dir);
            let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
            let base = dir.join(format!("{}-base", name));
            let _ = std::fs::write(&base, &left);
            let mine = match &rev2 {
                Some(_) => {
                    let m = dir.join(format!("{}-other", name));
                    let _ = std::fs::write(&m, &right);
                    m
                }
                None => root.join(&path),
            };
            let line = ext
                .replace("%base", &shell_quote(&base.to_string_lossy()))
                .replace("%mine", &shell_quote(&mine.to_string_lossy()))
                .replace("%bname", &shell_quote(&left_title))
                .replace("%yname", &shell_quote(&right_title));
            let _ = std::process::Command::new("/bin/sh").arg("-c").arg(line).spawn();
            return Box::new(super::MessageBox::info("TerrapinMerge", &format!("Opened {} in the external diff tool.", path)));
        }

        let binary = left.contains(&0) || right.contains(&0);
        let mut d = DiffDlg {
            root,
            path,
            left_title,
            right_title,
            left_text: String::from_utf8_lossy(&left).replace("\r\n", "\n"),
            right_text: String::from_utf8_lossy(&right).replace("\r\n", "\n"),
            rows: vec![],
            blocks: vec![],
            current_block: None,
            scroll_to: None,
            ignore_ws: false,
            binary,
            added: 0,
            removed: 0,
            show_inline: true,
            in_repo: true,
        };
        d.compute();
        Box::new(d)
    }

    /// Compare two files on disk (two files selected in Finder, like
    /// TortoiseSVN's "Diff" on a pair of files). Works outside repositories.
    pub fn open_files(a: PathBuf, b: PathBuf) -> Box<dyn Dialog> {
        let left = std::fs::read(&a).unwrap_or_default();
        let right = std::fs::read(&b).unwrap_or_default();
        let binary = left.contains(&0) || right.contains(&0);
        let root = git::dir_of(&b);
        let mut d = DiffDlg {
            in_repo: git::is_repo(&root),
            path: b.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            root,
            left_title: a.to_string_lossy().to_string(),
            right_title: b.to_string_lossy().to_string(),
            left_text: String::from_utf8_lossy(&left).replace("\r\n", "\n"),
            right_text: String::from_utf8_lossy(&right).replace("\r\n", "\n"),
            rows: vec![],
            blocks: vec![],
            current_block: None,
            scroll_to: None,
            ignore_ws: false,
            binary,
            added: 0,
            removed: 0,
            show_inline: true,
        };
        d.in_repo = false;
        d.compute();
        Box::new(d)
    }

    fn compute(&mut self) {
        let norm = |s: &str| -> String {
            if self.ignore_ws {
                s.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n")
            } else {
                s.to_string()
            }
        };
        let (ln, rn) = (norm(&self.left_text), norm(&self.right_text));
        let l_lines: Vec<&str> = self.left_text.lines().collect();
        let r_lines: Vec<&str> = self.right_text.lines().collect();
        let diff = TextDiff::from_lines(&ln, &rn);
        let mut rows = vec![];
        let mut blocks = vec![];
        let (mut added, mut removed) = (0, 0);
        let get = |v: &Vec<&str>, i: usize| -> String { v.get(i).map(|s| s.replace('\t', "    ")).unwrap_or_default() };
        for op in diff.ops() {
            match *op {
                DiffOp::Equal { old_index, new_index, len } => {
                    for k in 0..len {
                        rows.push(Row { left: Some((old_index + k + 1, get(&l_lines, old_index + k))), right: Some((new_index + k + 1, get(&r_lines, new_index + k))), kind: RowKind::Equal });
                    }
                }
                DiffOp::Delete { old_index, old_len, .. } => {
                    blocks.push(rows.len());
                    removed += old_len;
                    for k in 0..old_len {
                        rows.push(Row { left: Some((old_index + k + 1, get(&l_lines, old_index + k))), right: None, kind: RowKind::Removed });
                    }
                }
                DiffOp::Insert { new_index, new_len, .. } => {
                    blocks.push(rows.len());
                    added += new_len;
                    for k in 0..new_len {
                        rows.push(Row { left: None, right: Some((new_index + k + 1, get(&r_lines, new_index + k))), kind: RowKind::Added });
                    }
                }
                DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                    blocks.push(rows.len());
                    removed += old_len;
                    added += new_len;
                    let n = old_len.max(new_len);
                    for k in 0..n {
                        let l = (k < old_len).then(|| (old_index + k + 1, get(&l_lines, old_index + k)));
                        let r = (k < new_len).then(|| (new_index + k + 1, get(&r_lines, new_index + k)));
                        let kind = match (&l, &r) {
                            (Some(_), Some(_)) => RowKind::Changed,
                            (Some(_), None) => RowKind::Removed,
                            _ => RowKind::Added,
                        };
                        rows.push(Row { left: l, right: r, kind });
                    }
                }
            }
        }
        self.rows = rows;
        self.blocks = blocks;
        self.added = added;
        self.removed = removed;
        self.current_block = None;
    }

    fn goto_block(&mut self, next: bool) {
        if self.blocks.is_empty() {
            return;
        }
        let idx = match (self.current_block, next) {
            (None, true) => 0,
            (None, false) => self.blocks.len() - 1,
            (Some(i), true) => (i + 1).min(self.blocks.len() - 1),
            (Some(i), false) => i.saturating_sub(1),
        };
        self.current_block = Some(idx);
        self.scroll_to = Some(self.blocks[idx].saturating_sub(3));
    }
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Character ranges (in chars) that differ between two lines.
fn word_ranges(a: &str, b: &str) -> (Vec<(usize, usize)>, Vec<(usize, usize)>) {
    let d = TextDiff::from_chars(a, b);
    let (mut ra, mut rb) = (vec![], vec![]);
    let (mut ia, mut ib) = (0usize, 0usize);
    for ch in d.iter_all_changes() {
        let n = ch.value().chars().count();
        match ch.tag() {
            ChangeTag::Equal => {
                ia += n;
                ib += n;
            }
            ChangeTag::Delete => {
                ra.push((ia, ia + n));
                ia += n;
            }
            ChangeTag::Insert => {
                rb.push((ib, ib + n));
                ib += n;
            }
        }
    }
    (ra, rb)
}

impl Dialog for DiffDlg {
    fn title(&self) -> String {
        format!("{} - TerrapinMerge", std::path::Path::new(&self.path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())
    }
    fn size(&self) -> [f32; 2] {
        [1180.0, 760.0]
    }
    fn min_size(&self) -> [f32; 2] {
        [600.0, 400.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        // ---------------- toolbar
        egui::TopBottomPanel::top("diff_tb").frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 0.0, bottom: 6.0 })).show_separator_line(false).show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new("⬆ Previous Difference")).on_hover_text("Shift+F7 / ⌘↑").clicked() || ui.input(|i| (i.key_pressed(egui::Key::F7) && i.modifiers.shift) || (i.key_pressed(egui::Key::ArrowUp) && i.modifiers.command)) {
                    self.goto_block(false);
                }
                if ui.add(egui::Button::new("⬇ Next Difference")).on_hover_text("F7 / ⌘↓").clicked() || ui.input(|i| (i.key_pressed(egui::Key::F7) && !i.modifiers.shift) || (i.key_pressed(egui::Key::ArrowDown) && i.modifiers.command)) {
                    self.goto_block(true);
                }
                ui.separator();
                if ui.toggle_value(&mut self.ignore_ws, "Ignore whitespace").changed() {
                    self.compute();
                }
                ui.toggle_value(&mut self.show_inline, "Inline word diff");
                ui.separator();
                if ui.button("Open file").clicked() {
                    crate::filelist::open_path(&self.root.join(&self.path));
                }
                if self.in_repo && ui.button("Unified diff").clicked() {
                    act = Action::Spawn(vec!["udiff".into(), self.root.join(&self.path).to_string_lossy().to_string()]);
                }
                if self.in_repo && ui.button("Show log").clicked() {
                    act = Action::Spawn(vec!["log".into(), self.root.join(&self.path).to_string_lossy().to_string()]);
                }
            });
        });
        // ---------------- status bar
        egui::TopBottomPanel::bottom("diff_sb").frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 4.0, bottom: 0.0 })).show_separator_line(false).show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("Left View: {} lines", self.left_text.lines().count()));
                ui.separator();
                ui.label(format!("Right View: {} lines", self.right_text.lines().count()));
                ui.separator();
                ui.label(format!("{} differences   +{} / -{}", self.blocks.len(), self.added, self.removed));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(if self.ignore_ws { "Ignoring whitespace" } else { "Comparing whitespace" });
                });
            });
        });

        egui::CentralPanel::default().frame(egui::Frame::none()).show_inside(ui, |ui| {
            if self.binary {
                ui.centered_and_justified(|ui| ui.label("Binary files differ — they cannot be displayed as text."));
                return;
            }
            let font = FontId::monospace(ui.text_style_height(&egui::TextStyle::Monospace) - 1.0);
            let row_h = font.size + 4.0;
            let char_w = ui.fonts(|f| f.glyph_width(&font, '0'));
            let full = ui.available_rect_before_wrap();
            let locator_w = 14.0;
            let header_h = 22.0;
            let pane_w = (full.width() - locator_w - 4.0) / 2.0;
            let digits = (self.rows.len().max(1) as f32).log10().floor() as usize + 1;
            let gutter_w = char_w * (digits.max(3) as f32) + 10.0;

            // headers
            let p = ui.painter().clone();
            for (k, title) in [&self.left_title, &self.right_title].iter().enumerate() {
                let x0 = full.left() + locator_w + 4.0 + k as f32 * pane_w;
                let hr = Rect::from_min_size(Pos2::new(x0, full.top()), Vec2::new(pane_w - 2.0, header_h));
                p.rect(hr, 4.0, crate::style::HEADER_BG, Stroke::new(1.0_f32, crate::style::BORDER));
                p.text(hr.left_center() + Vec2::new(8.0, 0.0), egui::Align2::LEFT_CENTER, if k == 0 { format!("Base: {title}") } else { format!("Mine: {title}") }, FontId::proportional(12.5), crate::style::TEXT);
            }

            // locator bar: whole-file overview of changes
            let loc = Rect::from_min_size(Pos2::new(full.left(), full.top() + header_h), Vec2::new(locator_w, full.height() - header_h));
            p.rect(loc, 3.0, Color32::WHITE, Stroke::new(1.0_f32, crate::style::BORDER));
            let n = self.rows.len().max(1) as f32;
            for (i, r) in self.rows.iter().enumerate() {
                if r.kind == RowKind::Equal {
                    continue;
                }
                let y = loc.top() + loc.height() * i as f32 / n;
                let c = match r.kind {
                    RowKind::Removed => LEFT_BG_REMOVED_WORD,
                    RowKind::Added => RIGHT_BG_ADDED_WORD,
                    _ => Color32::from_rgb(255, 170, 60),
                };
                p.rect_filled(Rect::from_min_size(Pos2::new(loc.left() + 2.0, y), Vec2::new(locator_w - 4.0, (loc.height() / n).max(2.0))), 0.0, c);
            }

            let body = Rect::from_min_max(Pos2::new(full.left() + locator_w + 4.0, full.top() + header_h + 2.0), full.max);
            let loc_resp = ui.interact(loc, ui.id().with("locator"), Sense::click_and_drag());
            if let Some(pos) = loc_resp.interact_pointer_pos() {
                let frac = ((pos.y - loc.top()) / loc.height()).clamp(0.0, 1.0);
                self.scroll_to = Some(((frac * n) as usize).saturating_sub(10));
            }

            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
            let mut sa = egui::ScrollArea::vertical().auto_shrink([false, false]);
            if let Some(r) = self.scroll_to.take() {
                sa = sa.vertical_scroll_offset(r as f32 * row_h);
            }
            let show_inline = self.show_inline;
            sa.show_rows(&mut child, row_h, self.rows.len(), |ui, range| {
                let w = ui.available_width();
                let pw = w / 2.0;
                for i in range {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::hover());
                    let row = &self.rows[i];
                    let (lw, rw) = if show_inline && row.kind == RowKind::Changed {
                        word_ranges(&row.left.as_ref().unwrap().1, &row.right.as_ref().unwrap().1)
                    } else {
                        (vec![], vec![])
                    };
                    for side in 0..2 {
                        let x0 = rect.left() + side as f32 * pw;
                        let pane = Rect::from_min_size(Pos2::new(x0, rect.top()), Vec2::new(pw - 2.0, row_h));
                        let painter = ui.painter().with_clip_rect(pane);
                        let cell = if side == 0 { &row.left } else { &row.right };
                        let gutter = Rect::from_min_size(pane.min, Vec2::new(gutter_w, row_h));
                        painter.rect_filled(gutter, 0.0, GUTTER_BG);
                        let text_rect = Rect::from_min_max(Pos2::new(gutter.right(), pane.top()), pane.max);
                        match cell {
                            None => {
                                painter.rect_filled(text_rect, 0.0, EMPTY_BG);
                            }
                            Some((no, text)) => {
                                let bg = match (row.kind, side) {
                                    (RowKind::Equal, _) => Color32::WHITE,
                                    (RowKind::Removed, _) | (RowKind::Changed, 0) => LEFT_BG_REMOVED,
                                    _ => RIGHT_BG_ADDED,
                                };
                                painter.rect_filled(text_rect, 0.0, bg);
                                let ranges = if side == 0 { &lw } else { &rw };
                                let galley = painter.layout_no_wrap(text.clone(), font.clone(), Color32::BLACK);
                                let origin = Pos2::new(text_rect.left() + 4.0, text_rect.center().y - galley.size().y / 2.0);
                                for (a, b) in ranges {
                                    let xa = galley.pos_from_ccursor(egui::text::CCursor::new(*a)).min.x;
                                    let xb = galley.pos_from_ccursor(egui::text::CCursor::new(*b)).min.x;
                                    let rr = Rect::from_min_max(Pos2::new(origin.x + xa, text_rect.top()), Pos2::new(origin.x + xb, text_rect.bottom()));
                                    painter.rect_filled(rr, 0.0, if side == 0 { LEFT_BG_REMOVED_WORD } else { RIGHT_BG_ADDED_WORD });
                                }
                                painter.text(gutter.right_center() - Vec2::new(5.0, 0.0), egui::Align2::RIGHT_CENTER, no.to_string(), font.clone(), Color32::from_rgb(110, 110, 110));
                                painter.galley(origin, galley, Color32::BLACK);
                            }
                        }
                        painter.line_segment([gutter.right_top(), gutter.right_bottom()], Stroke::new(1.0_f32, Color32::from_rgb(200, 200, 200)));
                    }
                    // highlight current block marker
                    if let Some(cb) = self.current_block {
                        if self.blocks.get(cb) == Some(&i) {
                            ui.painter().line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.5_f32, Color32::from_rgb(0, 120, 215)));
                        }
                    }
                }
            });
        });
        act
    }
}
