//! Launcher window: TortoiseGit's Explorer context menu, shown as a window.
//! Used when the app is opened from the Dock / Launchpad without a command.

use super::{Action, Dialog};
use crate::git;
use crate::settings::Settings;
use crate::style;
use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::path::PathBuf;

pub struct Launcher {
    path: String,
    is_repo: bool,
    root: Option<PathBuf>,
    branch: String,
    recent: Vec<String>,
}

enum Item {
    Cmd(&'static str, &'static str, &'static str),
    Sep,
}

const REPO_TOP: &[Item] = &[Item::Cmd("⟳", "Git Sync...", "sync"), Item::Cmd("✔", "Git Commit -> \"{branch}\"...", "commit")];
const REPO_SUB: &[Item] = &[
    Item::Cmd("◧", "Diff", "diff"),
    Item::Cmd("≡", "Unified diff", "udiff"),
    Item::Sep,
    Item::Cmd("☰", "Show log", "log"),
    Item::Cmd("🔍", "Check for modifications", "repostatus"),
    Item::Cmd("📂", "Repo-browser", "repobrowser"),
    Item::Cmd("📊", "Statistics", "statistics"),
    Item::Sep,
    Item::Cmd("⬇", "Pull...", "pull"),
    Item::Cmd("⇩", "Fetch...", "fetch"),
    Item::Cmd("⬆", "Push...", "push"),
    Item::Sep,
    Item::Cmd("⎇", "Switch/Checkout...", "switch"),
    Item::Cmd("🔀", "Merge...", "merge"),
    Item::Cmd("✚", "Create Branch...", "branch"),
    Item::Cmd("🏷", "Create Tag...", "tag"),
    Item::Sep,
    Item::Cmd("⚠", "Edit conflicts", "conflicteditor"),
    Item::Cmd("⚠", "Resolve...", "resolve"),
    Item::Cmd("↩", "Revert...", "revert"),
    Item::Cmd("🗑", "Clean up...", "cleanup"),
    Item::Sep,
    Item::Cmd("📦", "Export...", "export"),
    Item::Cmd("📝", "Create patch...", "createpatch"),
    Item::Cmd("📄", "Apply patch...", "applypatch"),
    Item::Cmd("⟳", "Submodule Update", "subupdate"),
    Item::Sep,
    Item::Cmd("📥", "Stash Save", "stashsave"),
    Item::Cmd("📤", "Stash Pop", "stashpop"),
    Item::Cmd("📋", "Stash List", "stashapply"),
    Item::Sep,
    Item::Cmd("➕", "Add...", "add"),
    Item::Sep,
    Item::Cmd("⚙", "Settings", "settings"),
    Item::Cmd("❓", "Help", "help"),
    Item::Cmd("ℹ", "About", "about"),
];
const NOREPO_TOP: &[Item] = &[Item::Cmd("⬇", "Git Clone...", "clone"), Item::Cmd("✚", "Git Create repository here...", "init")];
const NOREPO_SUB: &[Item] = &[Item::Cmd("⚙", "Settings", "settings"), Item::Cmd("❓", "Help", "help"), Item::Cmd("ℹ", "About", "about")];

impl Launcher {
    pub fn new(path: PathBuf) -> Self {
        let s = Settings::load();
        let start = if path.as_os_str() == "/" || !path.exists() {
            s.recent_repos.first().map(PathBuf::from).unwrap_or_else(|| dirs::home_dir().unwrap_or_default())
        } else {
            path
        };
        let mut l = Launcher { path: start.to_string_lossy().to_string(), is_repo: false, root: None, branch: String::new(), recent: s.recent_repos };
        l.check();
        l
    }

    fn check(&mut self) {
        let p = PathBuf::from(self.path.trim());
        self.root = git::repo_root(&p).ok();
        self.is_repo = self.root.is_some();
        self.branch = self.root.as_ref().map(|r| git::current_branch(r)).unwrap_or_default();
        if let Some(r) = &self.root {
            let mut s = Settings::load();
            s.push_recent_repo(&r.to_string_lossy());
            s.save();
            self.recent = s.recent_repos;
        }
    }

    fn menu(&self, ui: &mut egui::Ui, items: &[Item], width: f32, act: &mut Action) {
        let frame = egui::Frame::none().fill(Color32::WHITE).stroke(Stroke::new(1.0_f32, style::BORDER)).rounding(6.0).inner_margin(egui::Margin::same(4.0));
        frame.show(ui, |ui| {
          ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            for it in items {
                match it {
                    Item::Sep => {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(width, 7.0), Sense::hover());
                        ui.painter().line_segment([Pos2::new(r.left() + 30.0, r.center().y), Pos2::new(r.right() - 2.0, r.center().y)], Stroke::new(1.0_f32, style::ETCH));
                    }
                    Item::Cmd(icon, label, cmd) => {
                        let label = label.replace("{branch}", &self.branch);
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
                        let p = ui.painter();
                        if resp.hovered() {
                            p.rect(r.shrink(1.0), 4.0, style::SEL_BG, Stroke::NONE);
                        }
                        // icon gutter, as in Windows menus
                        p.text(Pos2::new(r.left() + 13.0, r.center().y), egui::Align2::CENTER_CENTER, *icon, egui::FontId::proportional(14.0), Color32::from_rgb(40, 110, 40));
                        p.text(Pos2::new(r.left() + 36.0, r.center().y), egui::Align2::LEFT_CENTER, &label, egui::FontId::proportional(13.0), Color32::BLACK);
                        if resp.clicked() {
                            *act = self.run(cmd);
                        }
                    }
                }
            }
          });
        });
    }

    fn run(&self, cmd: &str) -> Action {
        if cmd == "help" {
            let _ = std::process::Command::new("open").arg(crate::HELP_URL).spawn();
            return Action::None;
        }
        let target = self.root.clone().unwrap_or_else(|| PathBuf::from(self.path.trim()));
        Action::Spawn(vec![cmd.to_string(), target.to_string_lossy().to_string()])
    }
}

/// Small vector logo: a turtle shell made of git-graph nodes.
pub fn paint_logo(ui: &mut egui::Ui, size: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    let c = r.center();
    let s = size / 64.0;
    // head and legs
    p.circle_filled(c + Vec2::new(22.0, -4.0) * s, 7.0 * s, Color32::from_rgb(120, 170, 90));
    for (dx, dy) in [(-15.0, 16.0), (13.0, 16.0), (-15.0, -12.0), (13.0, -14.0)] {
        p.circle_filled(c + Vec2::new(dx, dy) * s, 5.0 * s, Color32::from_rgb(120, 170, 90));
    }
    // shell
    p.circle_filled(c + Vec2::new(-2.0, 1.0) * s, 20.0 * s, Color32::from_rgb(46, 125, 50));
    p.circle_stroke(c + Vec2::new(-2.0, 1.0) * s, 20.0 * s, Stroke::new(2.0 * s, Color32::from_rgb(27, 80, 30)));
    // git graph on the shell
    let w = Stroke::new(2.5 * s, Color32::from_rgb(255, 180, 60));
    let a = c + Vec2::new(-10.0, 9.0) * s;
    let b = c + Vec2::new(-10.0, -8.0) * s;
    let d = c + Vec2::new(6.0, -2.0) * s;
    p.line_segment([a, b], w);
    p.line_segment([a, d], w);
    for q in [a, b, d] {
        p.circle_filled(q, 3.6 * s, Color32::WHITE);
        p.circle_stroke(q, 3.6 * s, Stroke::new(1.2 * s, Color32::from_rgb(255, 150, 30)));
    }
}

impl Dialog for Launcher {
    fn title(&self) -> String {
        crate::APP_NAME.to_string()
    }
    fn size(&self) -> [f32; 2] {
        [620.0, 720.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        ui.horizontal(|ui| {
            paint_logo(ui, 48.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(crate::APP_NAME).size(20.0).strong());
                ui.label(RichText::new("TortoiseGit-style Git client for macOS").color(Color32::DARK_GRAY));
            });
        });
        ui.add_space(8.0);
        style::group_box(ui, "Folder", |ui| {
            ui.horizontal(|ui| {
                let w = ui.available_width() - 180.0;
                let resp = ui.add(egui::TextEdit::singleline(&mut self.path).desired_width(w));
                if resp.lost_focus() {
                    self.check();
                }
                if style::button(ui, "Browse...").clicked() {
                    if let Some(p) = rfd::FileDialog::new().set_directory(self.path.trim()).pick_folder() {
                        self.path = p.to_string_lossy().to_string();
                        self.check();
                    }
                }
                ui.menu_button("Recent ▾", |ui| {
                    for r in self.recent.clone() {
                        if ui.button(&r).clicked() {
                            self.path = r;
                            self.check();
                            ui.close_menu();
                        }
                    }
                });
            });
            // dropped folder from Finder
            let dropped: Vec<PathBuf> = ui.ctx().input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
            if let Some(p) = dropped.first() {
                self.path = p.to_string_lossy().to_string();
                self.check();
            }
            ui.horizontal(|ui| {
                style::paint_badge(ui.painter(), Rect::from_min_size(ui.cursor().min, Vec2::splat(14.0)), if self.is_repo { None } else { Some(git::FileStatus::Unversioned) });
                ui.add_space(18.0);
                if let Some(r) = &self.root {
                    ui.label(format!("Git working tree: {}   (branch {})", r.display(), self.branch));
                } else {
                    ui.label("Not a git working tree. Drop a folder here or pick one.");
                }
            });
        });
        ui.add_space(8.0);
        ui.horizontal_top(|ui| {
            let (top, sub) = if self.is_repo { (REPO_TOP, REPO_SUB) } else { (NOREPO_TOP, NOREPO_SUB) };
            ui.vertical(|ui| {
                self.menu(ui, top, 250.0, &mut act);
                ui.add_space(4.0);
                ui.label(RichText::new("TerrapinGit ▸").color(Color32::DARK_GRAY));
            });
            self.menu(ui, sub, 300.0, &mut act);
        });
        act
    }
}
