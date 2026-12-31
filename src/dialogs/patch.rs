//! Export, Create Patch, Apply Patch and the unified diff viewer
//! (TortoiseUDiff), the TortoiseSVN commands with the same names.

use super::progress::Progress;
use super::refs::RefPicker;
use super::{ok_cancel_help, title_for, Action, Dialog};
use crate::filelist::FileList;
use crate::git::{self, FileStatus};
use crate::style;
use egui::{Color32, RichText, TextEdit};
use std::path::PathBuf;

fn sv(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

// ================================================================== Export

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Zip,
    TarGz,
    Tar,
}

impl Format {
    fn ext(&self) -> &'static str {
        match self {
            Format::Zip => "zip",
            Format::TarGz => "tar.gz",
            Format::Tar => "tar",
        }
    }
}

/// "Export...": an unversioned copy of a revision (no .git), as an archive.
pub struct ExportDlg {
    root: PathBuf,
    rev: RefPicker,
    subdir: String,
    format: Format,
    dest: String,
    prefix: bool,
}

impl ExportDlg {
    pub fn new(root: PathBuf, rev: Option<String>, subdir: String) -> Self {
        let name = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "export".into());
        let dest = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_default().join(format!("{name}.zip")).to_string_lossy().to_string();
        ExportDlg { rev: RefPicker::new(&root, true, rev), root, subdir, format: Format::Zip, dest, prefix: true }
    }
    fn fix_ext(&mut self) {
        let base = ["zip", "tar.gz", "tar"].iter().find_map(|e| self.dest.strip_suffix(&format!(".{e}")).map(|s| s.to_string())).unwrap_or(self.dest.clone());
        self.dest = format!("{base}.{}", self.format.ext());
    }
}

impl Dialog for ExportDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Export")
    }
    fn size(&self) -> [f32; 2] {
        [600.0, 470.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let (ok, cancel) = ok_cancel_help(ui, "ex_b", "Export", !self.dest.trim().is_empty());
        if cancel {
            return Action::Close;
        }
        super::form_body(ui, |ui| {
            self.rev.ui(ui, "Revision to export");
            style::group_box(ui, "Destination", |ui| {
                ui.horizontal(|ui| {
                    for (f, l) in [(Format::Zip, "Zip archive"), (Format::TarGz, "Tar.gz"), (Format::Tar, "Tar")] {
                        if ui.radio_value(&mut self.format, f, l).changed() {
                            self.fix_ext();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(TextEdit::singleline(&mut self.dest).desired_width(ui.available_width() - 90.0));
                    if ui.button("Browse...").clicked() {
                        let p = std::path::Path::new(&self.dest);
                        let mut d = rfd::FileDialog::new().set_file_name(p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                        if let Some(dir) = p.parent() {
                            d = d.set_directory(dir);
                        }
                        if let Some(f) = d.save_file() {
                            self.dest = f.to_string_lossy().to_string();
                        }
                    }
                });
                ui.checkbox(&mut self.prefix, "Put the files in a top-level folder inside the archive");
                ui.horizontal(|ui| {
                    ui.label("Only this subfolder:");
                    ui.add(TextEdit::singleline(&mut self.subdir).desired_width(260.0).hint_text("whole repository"));
                });
            });
        });
        if ok {
            let name = std::path::Path::new(&self.dest).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let stem = name.trim_end_matches(&format!(".{}", self.format.ext())).to_string();
            let mut a = sv(&["archive", &format!("--format={}", if self.format == Format::Zip { "zip" } else if self.format == Format::TarGz { "tar.gz" } else { "tar" }), "-o", self.dest.trim()]);
            if self.prefix {
                a.push(format!("--prefix={stem}/"));
            }
            a.push(self.rev.value());
            if !self.subdir.trim().is_empty() {
                a.push("--".into());
                a.push(self.subdir.trim().trim_matches('/').to_string());
            }
            let dir = std::path::Path::new(&self.dest).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            return Action::Replace(Box::new(Progress::new(self.root.clone(), "Export", vec![a]).with_follow_up("Show in Finder", vec!["reveal".into(), dir])));
        }
        Action::None
    }
}

// ================================================================== Create Patch

pub struct CreatePatchDlg {
    root: PathBuf,
    list: FileList,
    binary: bool,
    message: Option<(String, bool)>,
}

impl CreatePatchDlg {
    pub fn new(root: PathBuf, filter: Vec<String>) -> Self {
        let entries: Vec<_> = git::status(&root, &filter, false, false).unwrap_or_default().into_iter().filter(|e| e.status.is_versioned() && e.status != FileStatus::Conflicted).collect();
        CreatePatchDlg { list: FileList::new(entries, true, |_| true), root, binary: true, message: None }
    }
    fn patch(&self) -> Result<Vec<u8>, String> {
        let paths: Vec<String> = self.list.checked_entries().iter().flat_map(|e| std::iter::once(e.path.clone()).chain(e.old_path.clone())).collect();
        let base = if git::has_head(&self.root) { "HEAD" } else { "--cached" };
        let mut a = vec!["diff", base, "-M"];
        if self.binary {
            a.push("--binary");
        }
        a.push("--");
        a.extend(paths.iter().map(|s| s.as_str()));
        git::run_raw(&self.root, &a).map_err(|e| e.to_string())
    }
}

impl Dialog for CreatePatchDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Create Patch")
    }
    fn size(&self) -> [f32; 2] {
        [760.0, 500.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        let n = self.list.n_checked();
        super::bottom_bar(ui, "cp_b", |ui| {
            if style::button(ui, "Help").clicked() {
                super::open_help(ui);
            }
            if style::button(ui, "Cancel").clicked() {
                act = Action::Close;
            }
            if style::primary_button(ui, n > 0, "Save patch...").clicked() {
                let name = format!("{}.patch", self.root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "changes".into()));
                if let Some(f) = rfd::FileDialog::new().set_file_name(&name).add_filter("Patch", &["patch", "diff"]).save_file() {
                    self.message = Some(match self.patch().and_then(|d| std::fs::write(&f, d).map_err(|e| e.to_string())) {
                        Ok(_) => (format!("Saved {}", f.display()), true),
                        Err(e) => (e, false),
                    });
                }
            }
            if style::button_enabled(ui, n > 0, "Copy to clipboard").clicked() {
                self.message = Some(match self.patch() {
                    Ok(d) => {
                        ui.ctx().copy_text(String::from_utf8_lossy(&d).to_string());
                        ("Patch copied to the clipboard.".into(), true)
                    }
                    Err(e) => (e, false),
                });
            }
            if style::button_enabled(ui, n > 0, "Preview").clicked() {
                if let Ok(d) = self.patch() {
                    act = Action::Spawn(vec!["udiff".into(), "--text".into(), write_temp("preview.patch", &d), self.root.to_string_lossy().to_string()]);
                }
            }
        });
        egui::CentralPanel::default().frame(egui::Frame::none()).show_inside(ui, |ui| {
            ui.label("Select the changes to put into the patch (compared with HEAD):");
            self.list.check_links(ui);
            let h = ui.available_height() - 34.0;
            ui.allocate_ui(egui::vec2(ui.available_width(), h), |ui| {
                if let Some(c) = self.list.ui(ui, "cp_list") {
                    crate::filelist::handle(ui, &self.root, c);
                }
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.binary, "Include binary files (git diff --binary)");
                if let Some((m, ok)) = &self.message {
                    ui.colored_label(if *ok { Color32::from_rgb(0, 128, 0) } else { Color32::from_rgb(200, 0, 0) }, m);
                }
            });
        });
        act
    }
}

fn write_temp(name: &str, data: &[u8]) -> String {
    let dir = std::env::temp_dir().join(format!("terrapin-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let f = dir.join(name);
    let _ = std::fs::write(&f, data);
    f.to_string_lossy().to_string()
}

// ================================================================== Apply Patch

pub struct ApplyPatchDlg {
    root: PathBuf,
    file: String,
    text: String,
    stat: String,
    check: Option<Result<(), String>>,
    three_way: bool,
    reject: bool,
    as_commits: bool,
    is_mbox: bool,
}

impl ApplyPatchDlg {
    pub fn new(root: PathBuf, file: Option<String>) -> Self {
        let mut d = ApplyPatchDlg { root, file: file.unwrap_or_default(), text: String::new(), stat: String::new(), check: None, three_way: true, reject: false, as_commits: false, is_mbox: false };
        d.load();
        d
    }
    fn load(&mut self) {
        self.text.clear();
        self.stat.clear();
        self.check = None;
        if self.file.trim().is_empty() {
            return;
        }
        match std::fs::read(&self.file) {
            Ok(b) => {
                self.text = String::from_utf8_lossy(&b).to_string();
                self.is_mbox = self.text.starts_with("From ");
                self.as_commits = self.is_mbox;
                self.stat = git::run(&self.root, &["apply", "--stat", &self.file]).unwrap_or_default();
                self.check = Some(git::run(&self.root, &["apply", "--check", &self.file]).map(|_| ()).map_err(|e| e.to_string().split("error: ").skip(1).map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).take(6).collect::<Vec<_>>().join("\n")));
            }
            Err(e) => self.check = Some(Err(e.to_string())),
        }
    }
}

impl Dialog for ApplyPatchDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Apply Patch")
    }
    fn size(&self) -> [f32; 2] {
        [900.0, 680.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let ready = !self.text.is_empty();
        let (ok, cancel) = ok_cancel_help(ui, "ap_b", "Apply", ready);
        if cancel {
            return Action::Close;
        }
        egui::TopBottomPanel::top("ap_top").frame(egui::Frame::none()).show_separator_line(false).show_inside(ui, |ui| {
            style::group_box(ui, "Patch file", |ui| {
                ui.horizontal(|ui| {
                    let r = ui.add(TextEdit::singleline(&mut self.file).desired_width(ui.available_width() - 90.0).hint_text("Choose a .patch or .diff file"));
                    if r.lost_focus() {
                        self.load();
                    }
                    if ui.button("Browse...").clicked() {
                        if let Some(f) = rfd::FileDialog::new().add_filter("Patch", &["patch", "diff", "txt"]).pick_file() {
                            self.file = f.to_string_lossy().to_string();
                            self.load();
                        }
                    }
                });
                if let Some(c) = &self.check {
                    match c {
                        Ok(_) => ui.colored_label(Color32::from_rgb(0, 128, 0), "✔ The patch applies cleanly."),
                        Err(e) => ui.colored_label(Color32::from_rgb(200, 0, 0), format!("The patch does not apply cleanly:\n{e}")),
                    };
                }
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.three_way, "3-way merge (conflicts can be resolved afterwards)");
                    ui.add_enabled(!self.three_way, egui::Checkbox::new(&mut self.reject, "Apply what fits, save the rest as .rej files"));
                    if self.is_mbox {
                        ui.checkbox(&mut self.as_commits, "Apply as commits (git am)");
                    }
                });
            });
            ui.add_space(6.0);
            if !self.stat.is_empty() {
                ui.label(RichText::new(self.stat.trim_end()).monospace().color(style::MUTED));
            }
        });
        egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 6.0, bottom: 0.0 })).show_inside(ui, |ui| {
            udiff_view(ui, &self.text, "ap_view");
        });
        if ok {
            let a = if self.as_commits {
                let mut a = sv(&["am"]);
                if self.three_way {
                    a.push("--3way".into());
                }
                a.push(self.file.clone());
                a
            } else {
                let mut a = sv(&["apply", "-v"]);
                if self.three_way {
                    a.push("--3way".into());
                } else if self.reject {
                    a.push("--reject".into());
                }
                a.push(self.file.clone());
                a
            };
            return Action::Replace(Box::new(Progress::new(self.root.clone(), "Apply Patch", vec![a]).with_follow_up("Check for modifications", vec!["repostatus".into(), self.root.to_string_lossy().to_string()])));
        }
        Action::None
    }
}

// ================================================================== Unified diff viewer

/// Coloured unified diff, like TortoiseUDiff.
pub fn udiff_view(ui: &mut egui::Ui, text: &str, id: &str) {
    style::list_frame().show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        if text.is_empty() {
            ui.centered_and_justified(|ui| ui.label(RichText::new("No changes.").color(style::MUTED)));
            return;
        }
        let font = egui::FontId::monospace(ui.text_style_height(&egui::TextStyle::Monospace) - 1.0);
        let row_h = font.size + 5.0;
        let lines: Vec<&str> = text.lines().collect();
        egui::ScrollArea::both().id_salt(id).auto_shrink([false, false]).show_rows(ui, row_h, lines.len(), |ui, range| {
            let w = ui.available_width().max(900.0);
            for i in range {
                let l = lines[i];
                let (bg, fg) = if l.starts_with("+++") || l.starts_with("---") || l.starts_with("diff ") || l.starts_with("index ") {
                    (Color32::from_rgb(243, 244, 246), Color32::from_rgb(55, 65, 81))
                } else if l.starts_with("@@") {
                    (Color32::from_rgb(232, 240, 254), Color32::from_rgb(30, 64, 175))
                } else if l.starts_with('+') {
                    (Color32::from_rgb(230, 255, 237), Color32::from_rgb(22, 101, 52))
                } else if l.starts_with('-') {
                    (Color32::from_rgb(255, 235, 233), Color32::from_rgb(153, 27, 27))
                } else if l.starts_with("commit ") {
                    (Color32::WHITE, Color32::from_rgb(180, 83, 9))
                } else {
                    (Color32::WHITE, style::TEXT)
                };
                let (rect, _) = ui.allocate_exact_size(egui::vec2(w, row_h), egui::Sense::hover());
                ui.painter().rect_filled(rect, 0.0, bg);
                ui.painter().text(egui::pos2(rect.left() + 6.0, rect.center().y), egui::Align2::LEFT_CENTER, l.replace('\t', "    "), font.clone(), fg);
            }
        });
    });
}

pub struct UDiffDlg {
    root: PathBuf,
    title: String,
    text: String,
}

impl UDiffDlg {
    /// `commit`: show that commit. Otherwise diff `rev1` (default HEAD) against
    /// `rev2` (default working tree), limited to `path` when given.
    pub fn new(root: PathBuf, path: String, commit: Option<String>, rev1: Option<String>, rev2: Option<String>, text_file: Option<String>) -> Self {
        let (title, text) = if let Some(f) = text_file {
            ("Patch preview".to_string(), std::fs::read_to_string(&f).unwrap_or_default())
        } else if let Some(c) = commit {
            let mut a = vec!["show", "--format=fuller", "--patch", "-M", c.as_str()];
            if !path.is_empty() {
                a.push("--");
                a.push(path.as_str());
            }
            (format!("Commit {}", git::short(&c)), git::run(&root, &a).unwrap_or_else(|e| e.to_string()))
        } else {
            let r1 = rev1.unwrap_or_else(|| if git::has_head(&root) { "HEAD".into() } else { "--cached".into() });
            let mut a = vec!["diff", "-M", r1.as_str()];
            if let Some(r2) = &rev2 {
                a.push(r2.as_str());
            }
            if !path.is_empty() {
                a.push("--");
                a.push(path.as_str());
            }
            let what = if path.is_empty() { "All changes".to_string() } else { path.clone() };
            (format!("{what} ({} → {})", git::short(&r1), rev2.as_deref().map(git::short).unwrap_or("working tree")), git::run(&root, &a).unwrap_or_else(|e| e.to_string()))
        };
        UDiffDlg { root, title, text }
    }
}

impl Dialog for UDiffDlg {
    fn title(&self) -> String {
        format!("{} - Unified Diff - TerrapinGit", self.title)
    }
    fn size(&self) -> [f32; 2] {
        [1000.0, 720.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        super::bottom_bar(ui, "ud_b", |ui| {
            if style::default_button(ui, "Close").clicked() {
                act = Action::Close;
            }
            if style::button(ui, "Save as...").clicked() {
                if let Some(f) = rfd::FileDialog::new().set_file_name("changes.patch").save_file() {
                    let _ = std::fs::write(f, &self.text);
                }
            }
            if style::button(ui, "Copy").clicked() {
                ui.ctx().copy_text(self.text.clone());
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let adds = self.text.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++")).count();
                let dels = self.text.lines().filter(|l| l.starts_with('-') && !l.starts_with("---")).count();
                let files = self.text.lines().filter(|l| l.starts_with("diff --git")).count();
                ui.label(RichText::new(format!("{} — {files} file(s), +{adds} / -{dels}", self.title)).color(style::MUTED));
            });
        });
        let _ = &self.root;
        egui::CentralPanel::default().frame(egui::Frame::none()).show_inside(ui, |ui| udiff_view(ui, &self.text, "ud_view"));
        act
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(dir: &std::path::Path, args: &[&str]) -> bool {
        std::process::Command::new("git").current_dir(dir).args(args).output().unwrap().status.success()
    }

    #[test]
    fn blame_browse_export_and_patches() {
        let dir = std::env::temp_dir().join(format!("tgit-features-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        sh(&dir, &["init", "-q", "-b", "main"]);
        sh(&dir, &["config", "user.name", "Ann"]);
        sh(&dir, &["config", "user.email", "a@e.x"]);
        std::fs::write(dir.join("src/a.txt"), "one\ntwo\n").unwrap();
        sh(&dir, &["add", "."]);
        sh(&dir, &["commit", "-qm", "first"]);
        sh(&dir, &["config", "user.name", "Bob"]);
        std::fs::write(dir.join("src/a.txt"), "one\nTWO\nthree\n").unwrap();
        sh(&dir, &["commit", "-qam", "second"]);

        // blame: line 1 from Ann's commit, lines 2-3 from Bob's, "previous" points back
        let (lines, commits) = git::blame(&dir, "", "src/a.txt", false, false).unwrap();
        assert_eq!(lines.len(), 3);
        assert_eq!(commits[&lines[0].hash].author, "Ann");
        assert_eq!(commits[&lines[1].hash].author, "Bob");
        assert!(commits[&lines[1].hash].previous.is_some());
        assert_eq!(commits[&lines[1].hash].summary, "second");
        // uncommitted line
        std::fs::write(dir.join("src/a.txt"), "one\nTWO\nthree\nfour\n").unwrap();
        let (lines, _) = git::blame(&dir, "", "src/a.txt", false, false).unwrap();
        assert!(lines[3].hash.chars().all(|c| c == '0'));

        // repository browser listing
        let t = git::ls_tree(&dir, "HEAD").unwrap();
        assert!(t.iter().any(|(p, d, _)| p == "src" && *d));
        assert!(t.iter().any(|(p, d, s)| p == "src/a.txt" && !*d && *s == Some(14)));
        assert_eq!(git::last_change(&dir, "src/a.txt").map(|h| h.len()), Some(40));

        // create patch from working tree changes, then apply it to a clean tree
        let d = CreatePatchDlg::new(dir.clone(), vec![]);
        let patch = d.patch().unwrap();
        assert!(String::from_utf8_lossy(&patch).contains("+four"));
        let pf = dir.join("../tgit-features.patch");
        std::fs::write(&pf, &patch).unwrap();
        sh(&dir, &["checkout", "--", "."]);
        let ap = ApplyPatchDlg::new(dir.clone(), Some(pf.to_string_lossy().to_string()));
        assert!(matches!(ap.check, Some(Ok(()))));
        assert!(sh(&dir, &["apply", pf.to_str().unwrap()]));
        assert!(std::fs::read_to_string(dir.join("src/a.txt")).unwrap().ends_with("four\n"));

        // export as zip
        let zip = dir.join("../tgit-export.zip");
        assert!(sh(&dir, &["archive", "--format=zip", "-o", zip.to_str().unwrap(), "HEAD"]));
        assert!(std::fs::metadata(&zip).unwrap().len() > 0);

        // unified diff viewer content
        let u = UDiffDlg::new(dir.clone(), "src/a.txt".into(), None, None, None, None);
        assert!(u.text.contains("+four"));
        let c = UDiffDlg::new(dir.clone(), String::new(), Some("HEAD".into()), None, None, None);
        assert!(c.text.contains("second") && c.text.contains("+TWO"));

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_file(pf).ok();
        std::fs::remove_file(zip).ok();
    }
}
