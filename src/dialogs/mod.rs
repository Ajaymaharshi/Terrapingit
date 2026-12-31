pub mod basic;
pub mod blame;
pub mod browser;
pub mod commit;
pub mod conflict;
pub mod diff;
pub mod finder;
pub mod launcher;
pub mod log;
pub mod patch;
pub mod progress;
pub mod refs;
pub mod remote;
pub mod settings_dlg;
pub mod stats;

use crate::{git, style, Cmd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};

static EXIT_CODE: AtomicI32 = AtomicI32::new(0);
pub fn set_exit_code(c: i32) {
    EXIT_CODE.store(c, Ordering::SeqCst);
}
pub fn exit_code() -> i32 {
    EXIT_CODE.load(Ordering::SeqCst)
}

pub enum Action {
    None,
    Close,
    Replace(Box<dyn Dialog>),
    Spawn(Vec<String>),
    SpawnAndClose(Vec<String>),
}

pub trait Dialog {
    fn title(&self) -> String;
    fn size(&self) -> [f32; 2];
    fn min_size(&self) -> [f32; 2] {
        let [w, h] = self.size();
        [w.min(420.0), h.min(220.0)]
    }
    fn resizable(&self) -> bool {
        true
    }
    fn esc_closes(&self) -> bool {
        true
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action;
}

/// Window title in TortoiseGit style: "<repo folder> - <Dialog> - TerrapinGit".
pub fn title_for(root: &Path, what: &str) -> String {
    let name = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if name.is_empty() {
        format!("{what} - {}", crate::APP_NAME)
    } else {
        format!("{name} - {what} - {}", crate::APP_NAME)
    }
}

pub fn args(cmd: &str, path: &Path, extra: &[&str]) -> Vec<String> {
    let mut v = vec![cmd.to_string()];
    v.extend(extra.iter().map(|s| s.to_string()));
    v.push(path.to_string_lossy().to_string());
    v
}

/// Build the dialog for a command.
pub fn make(cmd: &Cmd) -> Box<dyn Dialog> {
    match try_make(cmd) {
        Ok(d) => d,
        Err(e) => Box::new(MessageBox::error(&format!("{e:#}"))),
    }
}

fn need_root(cmd: &Cmd) -> anyhow::Result<PathBuf> {
    git::repo_root(&cmd.path())
}

fn rel_paths(root: &Path, cmd: &Cmd) -> Vec<String> {
    cmd.paths.iter().map(|p| git::rel_path(root, p)).filter(|p| !p.is_empty()).collect()
}

fn try_make(cmd: &Cmd) -> anyhow::Result<Box<dyn Dialog>> {
    Ok(match cmd.name.as_str() {
        "menu" | "launcher" => Box::new(launcher::Launcher::new(cmd.path())),
        "askpass" => Box::new(basic::AskPass::new(cmd.rest.first().cloned().unwrap_or_else(|| "Password:".into()))),
        "about" => Box::new(basic::About::new()),
        "settings" => Box::new(settings_dlg::SettingsDlg::new(git::repo_root(&cmd.path()).ok()).with_page(cmd.opt("page").unwrap_or(""))),
        "clone" => Box::new(remote::CloneDlg::new(git::dir_of(&cmd.path()), cmd.opt("url").unwrap_or(""))),
        "init" | "repocreate" => Box::new(basic::InitDlg::new(git::dir_of(&cmd.path()))),
        "commit" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd);
            Box::new(commit::CommitDlg::new(root, f))
        }
        "repostatus" | "checkmods" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd);
            Box::new(commit::CheckModsDlg::new(root, f))
        }
        "log" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd).into_iter().next().unwrap_or_default();
            Box::new(log::LogDlg::new_with(root, f, cmd.opts.contains_key("all")))
        }
        "diff" | "showcompare" if cmd.paths.len() == 2 && cmd.paths.iter().all(|p| p.is_file()) => diff::DiffDlg::open_files(cmd.paths[0].clone(), cmd.paths[1].clone()),
        "diff" | "showcompare" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd).into_iter().next().unwrap_or_default();
            if f.is_empty() || cmd.path().is_dir() {
                // diffing a folder: show the modifications list, like TortoiseGit does
                Box::new(commit::CheckModsDlg::new(root, vec![f]))
            } else {
                diff::DiffDlg::open(root, f, cmd.opt("rev1").map(String::from), cmd.opt("rev2").map(String::from))
            }
        }
        "pull" => Box::new(remote::PullDlg::new(need_root(cmd)?, false)),
        "fetch" => Box::new(remote::PullDlg::new(need_root(cmd)?, true)),
        "push" => Box::new(remote::PushDlg::new(need_root(cmd)?)),
        "sync" => Box::new(remote::SyncDlg::new(need_root(cmd)?)),
        "add" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd);
            Box::new(basic::FileActionDlg::new(root, f, basic::FileAction::Add))
        }
        "revert" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd);
            Box::new(basic::FileActionDlg::new(root, f, basic::FileAction::Revert))
        }
        "resolve" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd);
            Box::new(basic::FileActionDlg::new(root, f, basic::FileAction::Resolve))
        }
        "prevdiff" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd).into_iter().next().unwrap_or_default();
            let parent = git::last_change(&root, &f).and_then(|c| git::run(&root, &["rev-parse", "-q", "--verify", &format!("{c}^")]).ok().map(|p| (p.trim().to_string(), c)));
            match parent {
                Some((p, c)) if !cmd.path().is_dir() => diff::DiffDlg::open(root, f, Some(p), Some(c)),
                _ => Box::new(MessageBox::info(&title_for(&root, "Diff with previous version"), "This item has no previous version to compare with.")),
            }
        }
        "udiff" => {
            let root = git::repo_root(&cmd.path()).unwrap_or_else(|_| git::dir_of(&cmd.path()));
            let f = if cmd.path().is_dir() { String::new() } else { rel_paths(&root, cmd).into_iter().next().unwrap_or_default() };
            let o = |k: &str| cmd.opt(k).map(String::from);
            Box::new(patch::UDiffDlg::new(root, f, o("commit"), o("rev1"), o("rev2"), o("text")))
        }
        "blame" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd).into_iter().next().unwrap_or_default();
            if f.is_empty() || cmd.path().is_dir() {
                anyhow::bail!("Blame needs a file, not a folder.");
            }
            Box::new(blame::BlameDlg::new(root, f, cmd.opt("rev").map(String::from)))
        }
        "repobrowser" | "browse" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd).into_iter().next().unwrap_or_default();
            Box::new(browser::BrowserDlg::new(root, cmd.opt("rev").map(String::from), f))
        }
        "export" => {
            let root = need_root(cmd)?;
            let sub = cmd.opt("subdir").map(String::from).unwrap_or_else(|| rel_paths(&root, cmd).into_iter().next().unwrap_or_default());
            Box::new(patch::ExportDlg::new(root, cmd.opt("rev").map(String::from), sub))
        }
        "createpatch" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd);
            Box::new(patch::CreatePatchDlg::new(root, f))
        }
        "applypatch" => {
            let root = need_root(cmd)?;
            let file = cmd.opt("patchfile").map(String::from).or_else(|| cmd.paths.iter().find(|p| p.is_file()).map(|p| p.to_string_lossy().to_string()));
            Box::new(patch::ApplyPatchDlg::new(root, file))
        }
        "statistics" | "stats" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd).into_iter().next().unwrap_or_default();
            Box::new(stats::StatsDlg::new(root, f, cmd.opts.contains_key("all")))
        }
        "subupdate" => {
            let root = need_root(cmd)?;
            Box::new(progress::Progress::new(root, "Submodule Update", vec![vec!["submodule".into(), "update".into(), "--init".into(), "--recursive".into()]]))
        }
        "conflicteditor" | "editconflicts" | "conflicts" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd).into_iter().next().unwrap_or_default();
            conflict::ConflictDlg::open(root, f)
        }
        "resolvemine" | "resolvetheirs" => {
            let root = need_root(cmd)?;
            let conflicts = git::conflicted_paths(&root);
            let f: Vec<String> = rel_paths(&root, cmd);
            // a folder means every conflicted file inside it
            let targets: Vec<String> = conflicts
                .into_iter()
                .filter(|c| f.is_empty() || f.iter().any(|p| c == p || c.starts_with(&format!("{}/", p.trim_end_matches('/')))))
                .collect();
            if targets.is_empty() {
                Box::new(MessageBox::info(&title_for(&root, "Resolve"), "None of the selected items are in conflict."))
            } else {
                Box::new(conflict::resolve_progress(&root, &targets, cmd.name == "resolvemine"))
            }
        }
        "branch" => Box::new(refs::BranchDlg::new(need_root(cmd)?, cmd.opt("rev").map(String::from))),
        "tag" => Box::new(refs::TagDlg::new(need_root(cmd)?, cmd.opt("rev").map(String::from))),
        "switch" | "checkout" => Box::new(refs::SwitchDlg::new(need_root(cmd)?, cmd.opt("rev").map(String::from))),
        "merge" => Box::new(refs::MergeDlg::new(need_root(cmd)?)),
        "stashsave" => Box::new(refs::StashSaveDlg::new(need_root(cmd)?)),
        "stashpop" | "stashapply" | "stashlist" => Box::new(refs::StashListDlg::new(need_root(cmd)?, cmd.name != "stashapply")),
        "remove" | "delete" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd);
            Box::new(basic::RemoveDlg::new(root, f))
        }
        "rename" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd).into_iter().next().unwrap_or_default();
            Box::new(basic::RenameDlg::new(root, f))
        }
        "ignore" => {
            let root = need_root(cmd)?;
            let f = rel_paths(&root, cmd);
            Box::new(basic::IgnoreDlg::new(root, f))
        }
        "cleanup" => Box::new(basic::CleanupDlg::new(need_root(cmd)?)),
        "exec" => {
            let root = git::repo_root(&cmd.path()).unwrap_or_else(|_| git::dir_of(&cmd.path()));
            let title = cmd.opt("title").unwrap_or("Git Command Progress").to_string();
            Box::new(progress::Progress::new(root, &title, vec![cmd.rest.clone()]))
        }
        other => anyhow::bail!("Unknown command \"{other}\".\nRun `terrapingit help` for the list of commands."),
    })
}

// ------------------------------------------------------------------ MessageBox

pub struct MessageBox {
    title: String,
    text: String,
    error: bool,
}

impl MessageBox {
    pub fn error(text: &str) -> Self {
        set_exit_code(1);
        MessageBox { title: crate::APP_NAME.into(), text: text.into(), error: true }
    }
    pub fn info(title: &str, text: &str) -> Self {
        MessageBox { title: title.into(), text: text.into(), error: false }
    }
}

impl Dialog for MessageBox {
    fn title(&self) -> String {
        self.title.clone()
    }
    fn size(&self) -> [f32; 2] {
        [460.0, 170.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        egui::TopBottomPanel::bottom("mb_btn")
            .frame(egui::Frame::none().fill(style::DIALOG_BG).inner_margin(egui::Margin::symmetric(12.0, 10.0)))
            .show_inside(ui, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if style::default_button(ui, "OK").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        act = Action::Close;
                    }
                });
            });
        egui::CentralPanel::default().frame(egui::Frame::none().fill(egui::Color32::WHITE).inner_margin(egui::Margin::same(16.0))).show_inside(ui, |ui| {
            ui.horizontal_top(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
                let p = ui.painter();
                if self.error {
                    p.circle_filled(r.center(), 15.0, egui::Color32::from_rgb(220, 38, 38));
                    let s = egui::Stroke::new(3.0_f32, egui::Color32::WHITE);
                    p.line_segment([r.center() + egui::vec2(-6.0, -6.0), r.center() + egui::vec2(6.0, 6.0)], s);
                    p.line_segment([r.center() + egui::vec2(-6.0, 6.0), r.center() + egui::vec2(6.0, -6.0)], s);
                } else {
                    p.circle_filled(r.center(), 15.0, style::ACCENT);
                    let g = p.layout_no_wrap("i".into(), egui::FontId::proportional(22.0), egui::Color32::WHITE);
                    let sz = g.size();
                    p.galley(r.center() - sz / 2.0, g, egui::Color32::WHITE);
                }
                ui.add_space(8.0);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add(egui::Label::new(&self.text).wrap());
                });
            });
        });
        act
    }
}

/// Body of a form-style dialog. Content scrolls if it can't fit, and the
/// window is asked to grow so that nothing is cut off (fonts are wider on
/// macOS than the layouts were designed for, and users can change the size).
pub fn form_body(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::CentralPanel::default().frame(egui::Frame::none()).show_inside(ui, |ui| {
        let avail = ui.available_size();
        let out = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            add(ui);
        });
        request_fit(ui.ctx(), out.content_size, avail);
    });
}

/// Ask the app to enlarge the window when `content` is bigger than `avail`.
pub fn request_fit(ctx: &egui::Context, content: egui::Vec2, avail: egui::Vec2) {
    let extra = egui::vec2((content.x - avail.x).max(0.0), (content.y - avail.y).max(0.0));
    if extra.x > 1.0 || extra.y > 1.0 {
        ctx.data_mut(|d| {
            let prev: egui::Vec2 = d.get_temp(egui::Id::new(GROW_ID)).unwrap_or_default();
            d.insert_temp(egui::Id::new(GROW_ID), prev.max(extra));
        });
    }
}

pub const GROW_ID: &str = "terrapin_grow_request";

/// Simple "Help" button handler shared by dialogs.
pub fn open_help(ui: &egui::Ui) {
    ui.ctx().open_url(egui::OpenUrl::new_tab(crate::HELP_URL));
}

/// Standard bottom bar with right-aligned buttons. The closure adds buttons
/// right-to-left (so add Help first, then Cancel, then OK).
pub fn bottom_bar<R>(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::TopBottomPanel::bottom(egui::Id::new(id))
        .frame(egui::Frame::none().fill(style::DIALOG_BG).inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 8.0, bottom: 0.0 }))
        .show_separator_line(false)
        .show_inside(ui, |ui| {
            // macOS order: round Help button at the far left, the dialog's
            // buttons on the right with the default button rightmost
            ui.horizontal(|ui| {
                if style::help_button(ui).clicked() {
                    open_help(ui);
                }
                ui.add_space(4.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add).inner
            })
            .inner
        })
        .inner
}

/// Two-row bottom area, as in TortoiseSVN's larger dialogs: options and status
/// text on the first row, right-aligned buttons on the second. Nothing overlaps
/// however narrow the window gets.
pub fn bottom_two_rows<R>(ui: &mut egui::Ui, id: &str, options: impl FnOnce(&mut egui::Ui), buttons: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::TopBottomPanel::bottom(egui::Id::new(id))
        .frame(egui::Frame::none().fill(style::DIALOG_BG).inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 6.0, bottom: 0.0 }))
        .show_separator_line(false)
        .show_inside(ui, |ui| {
            ui.horizontal_wrapped(|ui| options(ui));
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                if style::help_button(ui).clicked() {
                    open_help(ui);
                }
                ui.add_space(4.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), buttons).inner
            })
            .inner
        })
        .inner
}

/// OK / Cancel / Help row. Returns (ok, cancel).
pub fn ok_cancel_help(ui: &mut egui::Ui, id: &str, ok_label: &str, ok_enabled: bool) -> (bool, bool) {
    bottom_bar(ui, id, |ui| {
        // right to left: the default button first, so it sits rightmost
        let ok = style::primary_button(ui, ok_enabled, ok_label)
            .clicked()
            || (ok_enabled && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command));
        let cancel = style::button(ui, "Cancel").clicked();
        (ok, cancel)
    })
}
