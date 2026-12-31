//! Settings dialog with TortoiseGit's tree-of-pages layout.

use super::{Action, Dialog};
use crate::git;
use crate::settings::Settings;
use crate::style;
use egui::{RichText, TextEdit};
use std::path::PathBuf;

#[derive(PartialEq, Clone, Copy)]
enum Page {
    General,
    Dialogs1,
    Colors,
    Git,
    Remote,
    Credential,
    DiffViewer,
    Finder,
    Advanced,
}

const PAGES: &[(Page, &str, usize)] = &[
    (Page::General, "General", 0),
    (Page::Dialogs1, "Dialogs 1", 1),
    (Page::Colors, "Colors", 1),
    (Page::Finder, "Finder Integration", 1),
    (Page::Git, "Git", 0),
    (Page::Remote, "Remote", 1),
    (Page::Credential, "Credential", 1),
    (Page::DiffViewer, "Diff Viewer", 0),
    (Page::Advanced, "Advanced", 0),
];

#[derive(Clone, PartialEq)]
struct GitCfg {
    name: String,
    email: String,
    signingkey: String,
    autocrlf: String,
    safecrlf: String,
    helper: String,
}

pub struct SettingsDlg {
    root: Option<PathBuf>,
    page: Page,
    s: Settings,
    scope_local: bool,
    cfg: GitCfg,
    cfg_orig: GitCfg,
    remotes: Vec<String>,
    remote_sel: Option<usize>,
    r_name: String,
    r_url: String,
    r_push: String,
    r_prune: bool,
    r_tags: String,
    use_external: bool,
    status: String,
    finder_state: Option<(bool, bool, bool)>,
}

impl SettingsDlg {
    pub fn new(root: Option<PathBuf>) -> Self {
        let s = Settings::load();
        let use_external = !s.external_diff.is_empty();
        let mut d = SettingsDlg {
            root,
            page: Page::General,
            s,
            scope_local: false,
            cfg: GitCfg { name: String::new(), email: String::new(), signingkey: String::new(), autocrlf: String::new(), safecrlf: String::new(), helper: String::new() },
            cfg_orig: GitCfg { name: String::new(), email: String::new(), signingkey: String::new(), autocrlf: String::new(), safecrlf: String::new(), helper: String::new() },
            remotes: vec![],
            remote_sel: None,
            r_name: String::new(),
            r_url: String::new(),
            r_push: String::new(),
            r_prune: false,
            r_tags: "Reachable".into(),
            use_external,
            status: String::new(),
            finder_state: None,
        };
        d.load_git();
        d.load_remotes();
        if !d.remotes.is_empty() {
            d.select_remote(0);
        }
        d
    }

    pub fn with_page(mut self, page: &str) -> Self {
        self.page = match page.to_lowercase().as_str() {
            "remote" => Page::Remote,
            "git" => Page::Git,
            "diff" => Page::DiffViewer,
            "credential" => Page::Credential,
            "finder" => Page::Finder,
            _ => Page::General,
        };
        self
    }

    fn scope(&self) -> &'static str {
        if self.scope_local && self.root.is_some() {
            "--local"
        } else {
            "--global"
        }
    }

    fn load_git(&mut self) {
        let r = self.root.as_deref();
        let sc = self.scope();
        self.cfg = GitCfg {
            name: git::config_get(r, sc, "user.name"),
            email: git::config_get(r, sc, "user.email"),
            signingkey: git::config_get(r, sc, "user.signingkey"),
            autocrlf: git::config_get(r, sc, "core.autocrlf"),
            safecrlf: git::config_get(r, sc, "core.safecrlf"),
            helper: git::config_get(r, sc, "credential.helper"),
        };
        self.cfg_orig = self.cfg.clone();
    }

    fn save_git(&mut self) {
        if self.cfg == self.cfg_orig {
            return;
        }
        let r = self.root.clone();
        let sc = self.scope();
        let c = self.cfg.clone();
        for (k, v) in [
            ("user.name", &c.name),
            ("user.email", &c.email),
            ("user.signingkey", &c.signingkey),
            ("core.autocrlf", &c.autocrlf),
            ("core.safecrlf", &c.safecrlf),
            ("credential.helper", &c.helper),
        ] {
            if let Err(e) = git::config_set(r.as_deref(), sc, k, v) {
                self.status = e.to_string();
            }
        }
        self.cfg_orig = c;
    }

    fn load_remotes(&mut self) {
        if let Some(r) = &self.root {
            self.remotes = git::remotes(r);
        }
    }

    fn select_remote(&mut self, i: usize) {
        self.remote_sel = Some(i);
        if let (Some(root), Some(name)) = (&self.root, self.remotes.get(i)) {
            self.r_name = name.clone();
            self.r_url = git::remote_url(root, name);
            self.r_push = git::config_get(Some(root), "--local", &format!("remote.{name}.pushurl"));
            self.r_prune = git::config_get(Some(root), "--local", &format!("remote.{name}.prune")) == "true";
            self.r_tags = match git::config_get(Some(root), "--local", &format!("remote.{name}.tagopt")).as_str() {
                "--no-tags" => "None".into(),
                "--tags" => "All".into(),
                _ => "Reachable".into(),
            };
        }
    }

    fn save_remote(&mut self) {
        let Some(root) = self.root.clone() else { return };
        let name = self.r_name.trim().to_string();
        if name.is_empty() || self.r_url.trim().is_empty() {
            self.status = "Remote name and URL are required.".into();
            return;
        }
        let existing = self.remote_sel.and_then(|i| self.remotes.get(i).cloned());
        let res = match existing {
            Some(old) if old != name => git::run(&root, &["remote", "rename", &old, &name]).and_then(|_| git::run(&root, &["remote", "set-url", &name, self.r_url.trim()])),
            Some(_) => git::run(&root, &["remote", "set-url", &name, self.r_url.trim()]),
            None => git::run(&root, &["remote", "add", &name, self.r_url.trim()]),
        };
        if let Err(e) = res {
            self.status = e.to_string();
            return;
        }
        let _ = git::config_set(Some(&root), "--local", &format!("remote.{name}.pushurl"), self.r_push.trim());
        let _ = git::config_set(Some(&root), "--local", &format!("remote.{name}.prune"), if self.r_prune { "true" } else { "" });
        let tagopt = match self.r_tags.as_str() {
            "None" => "--no-tags",
            "All" => "--tags",
            _ => "",
        };
        let _ = git::config_set(Some(&root), "--local", &format!("remote.{name}.tagopt"), tagopt);
        self.status = format!("Saved remote \"{name}\".");
        self.load_remotes();
        if let Some(i) = self.remotes.iter().position(|r| *r == name) {
            self.select_remote(i);
        }
    }

    fn apply(&mut self) {
        if !self.use_external {
            self.s.external_diff.clear();
        }
        self.s.save();
        self.save_git();
        if self.status.is_empty() {
            self.status = "Settings saved.".into();
        }
    }

    fn page_ui(&mut self, ui: &mut egui::Ui) {
        match self.page {
            Page::General => {
                ui.label(style::title("General", 20.0));
                ui.add_space(6.0);
                style::group_box(ui, "Git", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Git executable path:");
                        ui.add(TextEdit::singleline(&mut self.s.git_path).desired_width(300.0).hint_text("auto-detect (Homebrew / Xcode)"));
                    });
                    ui.label(RichText::new(git::version()).small().color(egui::Color32::DARK_GRAY));
                });
                style::group_box(ui, "Appearance", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Font size:");
                        ui.add(egui::DragValue::new(&mut self.s.font_size).range(10.0..=20.0).speed(0.25));
                        ui.label(RichText::new("(applies to new windows)").small());
                    });
                    ui.horizontal(|ui| {
                        ui.label("UI font file:");
                        ui.add(TextEdit::singleline(&mut self.s.ui_font).desired_width(300.0).hint_text("default: the system font (SF). Any .ttf / .otf path overrides it"));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Language:");
                        egui::ComboBox::from_id_salt("lang").selected_text("English").show_ui(ui, |ui| {
                            let _ = ui.selectable_label(true, "English");
                        });
                    });
                });
            }
            Page::Dialogs1 => {
                ui.label(style::title("Dialogs 1", 20.0));
                ui.add_space(6.0);
                style::group_box(ui, "Log Dialog", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Default number of log messages:");
                        ui.add(egui::DragValue::new(&mut self.s.log_limit).range(10..=100000));
                    });
                });
                style::group_box(ui, "Commit Dialog", |ui| {
                    crate::style::checkbox(ui, &mut self.s.show_unversioned, "Show unversioned files by default");
                    ui.horizontal(|ui| {
                        ui.label("Border for commit message (characters):");
                        ui.add(egui::DragValue::new(&mut self.s.commit_message_width).range(40..=200));
                    });
                });
                style::group_box(ui, "Progress Dialog", |ui| {
                    crate::style::checkbox(ui, &mut self.s.auto_close_progress, "Auto-close if no errors");
                });
                ui.horizontal(|ui| {
                    if style::button(ui, "Clear recent URLs").clicked() {
                        self.s.recent_urls.clear();
                    }
                    if style::button(ui, "Clear recent messages").clicked() {
                        self.s.recent_messages.clear();
                    }
                });
            }
            Page::Colors => {
                ui.label(style::title("Colors", 20.0));
                ui.add_space(6.0);
                style::group_box(ui, "File status colors (lists)", |ui| {
                    for st in [git::FileStatus::Modified, git::FileStatus::Added, git::FileStatus::Deleted, git::FileStatus::Renamed, git::FileStatus::Conflicted, git::FileStatus::Unversioned] {
                        ui.horizontal(|ui| {
                            style::status_icon(ui, Some(st));
                            ui.label(RichText::new(st.label()).color(style::status_color(st)));
                        });
                    }
                });
                style::group_box(ui, "Log labels", |ui| {
                    ui.horizontal(|ui| {
                        for (n, k) in [("current branch", git::RefKind::Head), ("local branch", git::RefKind::Local), ("remote branch", git::RefKind::Remote), ("tag", git::RefKind::Tag)] {
                            style::ref_label(ui, &git::RefLabel { name: n.into(), kind: k });
                        }
                    });
                });
            }
            Page::Finder => {
                ui.label(style::title("Finder Integration", 20.0));
                ui.add_space(6.0);
                let (bundled, enabled, agent) = *self.finder_state.get_or_insert_with(|| {
                    let b = super::finder::extension_bundled();
                    (b, b && super::finder::extension_enabled(), crate::agent::is_running())
                });
                style::group_box(ui, "Status", |ui| {
                    let row = |ui: &mut egui::Ui, ok: bool, text: &str| {
                        ui.horizontal(|ui| {
                            style::status_icon(ui, if ok { None } else { Some(git::FileStatus::Modified) });
                            ui.label(text);
                        });
                    };
                    row(ui, bundled, if bundled { "Finder Sync extension is bundled" } else { "Finder Sync extension not bundled (Quick Actions are used instead)" });
                    if bundled {
                        row(ui, enabled, if enabled { "Finder extension is enabled" } else { "Finder extension is not enabled yet" });
                    }
                    row(ui, agent, &if agent { format!("Status agent running on 127.0.0.1:{}", crate::agent::port()) } else { "Status agent is not running".to_string() });
                });
                ui.add(egui::Label::new("The Finder extension adds status icons to files and folders and a top-level Git menu to Finder's right-click menu, like TortoiseGit in Explorer.").wrap());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if style::button(ui, "Install / Repair").clicked() {
                        self.status = match super::finder::install(false, false) {
                            Ok(m) => m,
                            Err(e) => e.to_string(),
                        };
                        self.finder_state = None;
                    }
                    if style::button(ui, "Uninstall").clicked() {
                        self.status = match super::finder::install(true, false) {
                            Ok(m) => m,
                            Err(e) => e.to_string(),
                        };
                        self.finder_state = None;
                    }
                    if bundled && style::button(ui, "Open Extensions Settings").clicked() {
                        super::finder::open_extension_settings();
                    }
                    if style::button(ui, "Restart Finder").clicked() {
                        let _ = std::process::Command::new("/usr/bin/killall").arg("Finder").status();
                    }
                });
                ui.add_space(6.0);
                style::group_box(ui, "Quick Actions (fallback)", |ui| {
                    ui.horizontal(|ui| {
                        if style::button(ui, "Add Quick Actions").clicked() {
                            self.status = super::finder::install_quick_actions(false).map_err(|e| e.to_string()).unwrap_or_else(|e| e);
                        }
                        if style::button(ui, "Remove Quick Actions").clicked() {
                            self.status = super::finder::install_quick_actions(true).map_err(|e| e.to_string()).unwrap_or_else(|e| e);
                        }
                    });
                    ui.label(RichText::new("Automator actions in Finder's Quick Actions submenu. Useful if the extension can't be enabled on this Mac.").small().color(egui::Color32::DARK_GRAY));
                });
            }
            Page::Git => {
                ui.label(style::title("Git", 20.0));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Config source:");
                    let before = self.scope_local;
                    ui.add_enabled_ui(self.root.is_some(), |ui| {
                        crate::style::radio_value(ui, &mut self.scope_local, true, "Local");
                    });
                    crate::style::radio_value(ui, &mut self.scope_local, false, "Global");
                    if before != self.scope_local {
                        self.save_git();
                        self.load_git();
                    }
                });
                style::group_box(ui, "User Info", |ui| {
                    egui::Grid::new("gitcfg").num_columns(2).spacing([8.0, 8.0]).show(ui, |ui| {
                        ui.label("Name");
                        ui.add(TextEdit::singleline(&mut self.cfg.name).desired_width(320.0));
                        ui.end_row();
                        ui.label("Email");
                        ui.add(TextEdit::singleline(&mut self.cfg.email).desired_width(320.0));
                        ui.end_row();
                        ui.label("Signing key ID");
                        ui.add(TextEdit::singleline(&mut self.cfg.signingkey).desired_width(320.0));
                        ui.end_row();
                    });
                });
                style::group_box(ui, "Line endings", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("AutoCrlf");
                        egui::ComboBox::from_id_salt("acrlf").selected_text(if self.cfg.autocrlf.is_empty() { "(unset)".to_string() } else { self.cfg.autocrlf.clone() }).show_ui(ui, |ui| {
                            for v in ["", "true", "input", "false"] {
                                ui.selectable_value(&mut self.cfg.autocrlf, v.to_string(), if v.is_empty() { "(unset)" } else { v });
                            }
                        });
                        ui.label("SafeCrlf");
                        egui::ComboBox::from_id_salt("scrlf").selected_text(if self.cfg.safecrlf.is_empty() { "(unset)".to_string() } else { self.cfg.safecrlf.clone() }).show_ui(ui, |ui| {
                            for v in ["", "false", "true", "warn"] {
                                ui.selectable_value(&mut self.cfg.safecrlf, v.to_string(), if v.is_empty() { "(unset)" } else { v });
                            }
                        });
                    });
                });
                ui.horizontal(|ui| {
                    if style::button(ui, "Edit global .gitconfig").clicked() {
                        let f = dirs::home_dir().unwrap_or_default().join(".gitconfig");
                        let _ = std::process::Command::new("open").arg("-t").arg(f).spawn();
                    }
                    if let Some(r) = &self.root {
                        if style::button(ui, "Edit local .git/config").clicked() {
                            let _ = std::process::Command::new("open").arg("-t").arg(r.join(".git/config")).spawn();
                        }
                    }
                });
            }
            Page::Remote => {
                ui.label(style::title("Remote", 20.0));
                ui.add_space(6.0);
                if self.root.is_none() {
                    ui.label("Open Settings from inside a repository to manage its remotes.");
                    return;
                }
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Remote:");
                        style::list_frame().show(ui, |ui| {
                            ui.set_min_size(egui::vec2(150.0, 200.0));
                            for (i, r) in self.remotes.clone().iter().enumerate() {
                                if ui.add(egui::SelectableLabel::new(self.remote_sel == Some(i), r)).clicked() {
                                    self.select_remote(i);
                                }
                            }
                        });
                    });
                    ui.vertical(|ui| {
                        egui::Grid::new("rem").num_columns(2).spacing([8.0, 8.0]).show(ui, |ui| {
                            ui.label("Remote");
                            ui.add(TextEdit::singleline(&mut self.r_name).desired_width(260.0));
                            ui.end_row();
                            ui.label("URL");
                            ui.add(TextEdit::singleline(&mut self.r_url).desired_width(260.0));
                            ui.end_row();
                            ui.label("Push URL");
                            ui.add(TextEdit::singleline(&mut self.r_push).desired_width(260.0));
                            ui.end_row();
                            ui.label("Tags");
                            egui::ComboBox::from_id_salt("rtags").selected_text(self.r_tags.clone()).show_ui(ui, |ui| {
                                for v in ["Reachable", "None", "All"] {
                                    ui.selectable_value(&mut self.r_tags, v.to_string(), v);
                                }
                            });
                            ui.end_row();
                            ui.label("");
                            crate::style::checkbox(ui, &mut self.r_prune, "Prune");
                            ui.end_row();
                        });
                        ui.horizontal(|ui| {
                            if style::button(ui, "Add New/Save").clicked() {
                                self.save_remote();
                            }
                            if style::button(ui, "New").clicked() {
                                self.remote_sel = None;
                                self.r_name.clear();
                                self.r_url.clear();
                                self.r_push.clear();
                            }
                            if style::button_enabled(ui, self.remote_sel.is_some(), "Remove").clicked() {
                                if let (Some(root), Some(n)) = (&self.root, self.remote_sel.and_then(|i| self.remotes.get(i))) {
                                    let n = n.clone();
                                    match git::run(root, &["remote", "remove", &n]) {
                                        Ok(_) => self.status = format!("Removed remote \"{n}\"."),
                                        Err(e) => self.status = e.to_string(),
                                    }
                                }
                                self.remote_sel = None;
                                self.load_remotes();
                            }
                        });
                    });
                });
            }
            Page::Credential => {
                ui.label(style::title("Credential", 20.0));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Credential helper:");
                    egui::ComboBox::from_id_salt("cred").selected_text(if self.cfg.helper.is_empty() { "None".to_string() } else { self.cfg.helper.clone() }).width(240.0).show_ui(ui, |ui| {
                        for (v, l) in [("", "None"), ("osxkeychain", "osxkeychain (macOS Keychain)"), ("manager", "manager (Git Credential Manager)"), ("store", "store (plain-text file)"), ("cache", "cache (in memory)")] {
                            ui.selectable_value(&mut self.cfg.helper, v.to_string(), l);
                        }
                    });
                });
                ui.label(RichText::new(format!("Saved to the {} configuration.", if self.scope() == "--local" { "local" } else { "global" })).small());
            }
            Page::DiffViewer => {
                ui.label(style::title("Diff Viewer", 20.0));
                ui.add_space(6.0);
                style::group_box(ui, "Configure the program used for comparing different revisions of files", |ui| {
                    crate::style::radio_value(ui, &mut self.use_external, false, "TerrapinMerge (built in)");
                    crate::style::radio_value(ui, &mut self.use_external, true, "External");
                    ui.add_enabled(self.use_external, TextEdit::singleline(&mut self.s.external_diff).desired_width(f32::INFINITY).hint_text("e.g. opendiff %base %mine"));
                    ui.add_enabled_ui(self.use_external, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Presets:");
                            for (l, c) in [
                                ("FileMerge", "opendiff %base %mine"),
                                ("VS Code", "code --wait --diff %base %mine"),
                                ("Beyond Compare", "bcomp %base %mine"),
                                ("Kaleidoscope", "ksdiff %base %mine"),
                                ("Meld", "meld %base %mine"),
                            ] {
                                if style::link(ui, l).clicked() {
                                    self.s.external_diff = c.to_string();
                                }
                            }
                        });
                    });
                    ui.label(RichText::new("Placeholders: %base %mine %bname %yname").small().color(egui::Color32::DARK_GRAY));
                });
            }
            Page::Advanced => {
                ui.label(style::title("Advanced", 20.0));
                ui.add_space(6.0);
                ui.label(format!("Settings file: {}", Settings::file().display()));
                if style::button(ui, "Open settings file").clicked() {
                    let _ = std::process::Command::new("open").arg("-t").arg(Settings::file()).spawn();
                }
                ui.add_space(8.0);
                if style::button(ui, "Restore defaults").clicked() {
                    self.s = Settings::default();
                    self.use_external = false;
                }
            }
        }
    }
}

impl Dialog for SettingsDlg {
    fn title(&self) -> String {
        format!("Settings - {}", crate::APP_NAME)
    }
    fn size(&self) -> [f32; 2] {
        [780.0, 540.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        super::bottom_bar(ui, "set_b", |ui| {
            if style::default_button(ui, "OK").clicked() {
                self.apply();
                act = Action::Close;
            }
            if style::button(ui, "Cancel").clicked() {
                act = Action::Close;
            }
            if style::button(ui, "Apply").clicked() {
                self.apply();
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.label(RichText::new(&self.status).color(style::MUTED));
            });
        });
        egui::SidePanel::left("set_tree").resizable(false).exact_width(180.0).frame(style::list_frame().inner_margin(egui::Margin::same(4.0))).show_inside(ui, |ui| {
            ui.set_min_height(ui.available_height());
            for (p, label, indent) in PAGES {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.add_space(*indent as f32 * 16.0);
                    if matches!(p, Page::General | Page::Git) {
                        style::tree_arrow(ui, true);
                    } else if *indent == 0 {
                        ui.add_space(16.0);
                    }
                    if ui.add(egui::SelectableLabel::new(self.page == *p, *label)).clicked() {
                        self.page = *p;
                    }
                });
            }
        });
        egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(egui::Margin { left: 12.0, right: 0.0, top: 0.0, bottom: 0.0 })).show_inside(ui, |ui| {
            let avail = ui.available_size();
            let out = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.page_ui(ui));
            super::request_fit(ui.ctx(), out.content_size, avail);
        });
        act
    }
}
