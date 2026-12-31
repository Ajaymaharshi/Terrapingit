//! Statistics, like TortoiseSVN's log statistics: totals, commits per author
//! and commits per week.

use super::{title_for, Action, Dialog};
use crate::git;
use crate::style;
use egui::{Color32, RichText, Sense};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(PartialEq, Clone, Copy)]
enum View {
    Summary,
    Authors,
    Weeks,
}

pub struct StatsDlg {
    root: PathBuf,
    path: String,
    all: bool,
    view: View,
    /// (author, time)
    commits: Vec<(String, i64)>,
}

impl StatsDlg {
    pub fn new(root: PathBuf, path: String, all: bool) -> Self {
        let mut d = StatsDlg { root, path, all, view: View::Summary, commits: vec![] };
        d.load();
        d
    }
    fn load(&mut self) {
        let mut a = vec!["log", "--format=%an%x1f%at"];
        if self.all {
            a.push("--all");
        }
        if !self.path.is_empty() {
            a.push("--");
            a.push(&self.path);
        }
        self.commits = git::run(&self.root, &a)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('\x1f').map(|(n, t)| (n.to_string(), t.parse().unwrap_or(0))))
            .collect();
    }
    fn by_author(&self) -> Vec<(String, usize)> {
        let mut m: BTreeMap<String, usize> = BTreeMap::new();
        for (a, _) in &self.commits {
            *m.entry(a.clone()).or_default() += 1;
        }
        let mut v: Vec<_> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }
    fn by_week(&self) -> Vec<(i64, usize)> {
        let week = 7 * 86400;
        let mut m: BTreeMap<i64, usize> = BTreeMap::new();
        for (_, t) in &self.commits {
            *m.entry(t / week).or_default() += 1;
        }
        let (Some(first), Some(last)) = (m.keys().next().copied(), m.keys().last().copied()) else { return vec![] };
        (first..=last).map(|w| (w * week, m.get(&w).copied().unwrap_or(0))).collect()
    }
}

fn bar(ui: &mut egui::Ui, label: &str, value: usize, max: usize, label_w: f32) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(label_w, 18.0), Sense::hover());
        ui.painter().with_clip_rect(r).text(r.left_center(), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(13.0), style::TEXT);
        let w = (ui.available_width() - 60.0).max(50.0);
        let (r, _) = ui.allocate_exact_size(egui::vec2(w, 14.0), Sense::hover());
        ui.painter().rect_filled(r, 3.0, Color32::from_rgb(0xe2, 0xe2, 0xe2));
        let f = value as f32 / max.max(1) as f32;
        ui.painter().rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(r.width() * f, r.height())), 3.0, style::CHART);
        ui.label(RichText::new(value.to_string()).color(style::MUTED));
    });
}

impl Dialog for StatsDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Statistics")
    }
    fn size(&self) -> [f32; 2] {
        [720.0, 520.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        super::bottom_bar(ui, "st_b", |ui| {
            if style::default_button(ui, "OK").clicked() {
                act = Action::Close;
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if crate::style::checkbox(ui, &mut self.all, "All branches").changed() {
                    self.load();
                }
            });
        });
        egui::TopBottomPanel::top("st_tabs").frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 0.0, bottom: 8.0 })).show_separator_line(false).show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.view, View::Summary, "Statistics");
                ui.selectable_value(&mut self.view, View::Authors, "Commits by author");
                ui.selectable_value(&mut self.view, View::Weeks, "Commits by week");
                if !self.path.is_empty() {
                    ui.label(RichText::new(format!("for {}", self.path)).color(style::MUTED));
                }
            });
        });
        egui::CentralPanel::default().frame(style::list_frame().inner_margin(egui::Margin::same(12.0))).show_inside(ui, |ui| {
            ui.set_min_size(ui.available_size());
            if self.commits.is_empty() {
                ui.label(RichText::new("No commits.").color(style::MUTED));
                return;
            }
            match self.view {
                View::Summary => {
                    let authors = self.by_author();
                    let weeks = self.by_week();
                    let first = self.commits.iter().map(|c| c.1).min().unwrap_or(0);
                    let last = self.commits.iter().map(|c| c.1).max().unwrap_or(0);
                    let active = weeks.iter().filter(|w| w.1 > 0).count();
                    let maxw = weeks.iter().map(|w| w.1).max().unwrap_or(0);
                    egui::Grid::new("st_grid").num_columns(2).spacing([40.0, 10.0]).show(ui, |ui| {
                        let mut row = |k: &str, v: String| {
                            ui.label(RichText::new(k).color(style::MUTED));
                            ui.label(RichText::new(v).strong());
                            ui.end_row();
                        };
                        row("Number of commits", self.commits.len().to_string());
                        row("Number of authors", authors.len().to_string());
                        row("First commit", style::fmt_time(first));
                        row("Last commit", style::fmt_time(last));
                        row("Number of weeks", weeks.len().to_string());
                        row("Weeks with commits", active.to_string());
                        row("Average commits per week", format!("{:.1}", self.commits.len() as f32 / weeks.len().max(1) as f32));
                        row("Most commits in a week", maxw.to_string());
                        if let Some((a, n)) = authors.first() {
                            row("Most active author", format!("{a} ({n} commits, {:.0}%)", *n as f32 * 100.0 / self.commits.len() as f32));
                        }
                    });
                }
                View::Authors => {
                    let v = self.by_author();
                    let max = v.first().map(|x| x.1).unwrap_or(1);
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for (a, n) in v {
                            bar(ui, &a, n, max, 190.0);
                        }
                    });
                }
                View::Weeks => {
                    let v = self.by_week();
                    let max = v.iter().map(|x| x.1).max().unwrap_or(1).max(1);
                    let r = ui.available_rect_before_wrap();
                    let chart = egui::Rect::from_min_max(r.min + egui::vec2(30.0, 10.0), r.max - egui::vec2(10.0, 30.0));
                    let p = ui.painter();
                    for k in 0..=4 {
                        let y = chart.bottom() - chart.height() * k as f32 / 4.0;
                        p.line_segment([egui::pos2(chart.left(), y), egui::pos2(chart.right(), y)], egui::Stroke::new(1.0_f32, style::ETCH));
                        p.text(egui::pos2(chart.left() - 6.0, y), egui::Align2::RIGHT_CENTER, format!("{}", max * k / 4), egui::FontId::proportional(11.0), style::MUTED);
                    }
                    let n = v.len().max(1);
                    let bw = chart.width() / n as f32;
                    for (i, (t, c)) in v.iter().enumerate() {
                        let h = chart.height() * *c as f32 / max as f32;
                        let x = chart.left() + i as f32 * bw;
                        let br = egui::Rect::from_min_max(egui::pos2(x + bw * 0.15, chart.bottom() - h), egui::pos2(x + bw * 0.85, chart.bottom()));
                        p.rect_filled(br, 2.0, style::CHART);
                        let resp = ui.interact(egui::Rect::from_min_max(egui::pos2(x, chart.top()), egui::pos2(x + bw, chart.bottom())), ui.id().with(("wk", i)), Sense::hover());
                        resp.on_hover_text(format!("Week of {}: {c} commit(s)", style::fmt_time(*t).chars().take(10).collect::<String>()));
                    }
                    if let (Some(f), Some(l)) = (v.first(), v.last()) {
                        p.text(egui::pos2(chart.left(), chart.bottom() + 14.0), egui::Align2::LEFT_CENTER, style::fmt_time(f.0).chars().take(10).collect::<String>(), egui::FontId::proportional(11.0), style::MUTED);
                        p.text(egui::pos2(chart.right(), chart.bottom() + 14.0), egui::Align2::RIGHT_CENTER, style::fmt_time(l.0).chars().take(10).collect::<String>(), egui::FontId::proportional(11.0), style::MUTED);
                    }
                }
            }
        });
        act
    }
}
