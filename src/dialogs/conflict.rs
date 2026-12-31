//! TerrapinMerge "Edit Conflicts": the three-way conflict editor, modelled on
//! TortoiseMerge as TortoiseSVN / TortoiseGit open it for a conflicted file.
//!
//! Every conflict is shown with the "Theirs" text on the left, "Mine" on the
//! right and the "Merged" result underneath. Pick a side (or both, in either
//! order), take the common ancestor, or edit the result by hand, then
//! "Save and Mark as Resolved". Files that cannot be merged line by line
//! (binary files, a file deleted on one side) get "Use mine" / "Use theirs".

use super::progress::Progress;
use super::{title_for, Action, Dialog};
use crate::git::{self, ConflictStages, Operation};
use crate::style;
use egui::{Color32, RichText, Sense, Stroke, TextEdit};
use std::collections::HashSet;
use std::path::PathBuf;

// macOS tinted fills: yellow / blue / gray / red / green
const THEIRS_BG: Color32 = style::YELLOW_MUTED;
const MINE_BG: Color32 = style::BLUE_MUTED;
const BASE_BG: Color32 = Color32::from_rgb(0xf2, 0xf2, 0xf7);
const UNRESOLVED_BG: Color32 = Color32::from_rgb(0xff, 0xf0, 0xef);
const RESOLVED_BG: Color32 = style::SUCCESS_MUTED;
const UNRESOLVED_FG: Color32 = crate::style::TEXT_ERROR;
const RESOLVED_FG: Color32 = crate::style::TEXT_SUCCESS;
const CONTEXT: usize = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Choice {
    Unresolved,
    Mine,
    Theirs,
    MineThenTheirs,
    TheirsThenMine,
    Base,
    Edited,
}

impl Choice {
    fn label(&self) -> &'static str {
        match self {
            Choice::Unresolved => "unresolved",
            Choice::Mine => "using mine",
            Choice::Theirs => "using theirs",
            Choice::MineThenTheirs => "mine, then theirs",
            Choice::TheirsThenMine => "theirs, then mine",
            Choice::Base => "using base",
            Choice::Edited => "edited by hand",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Hunk {
    /// git's stage 2 / stage 3 text, in the order the markers have them
    pub ours: String,
    pub theirs: String,
    pub base: Option<String>,
    pub ours_label: String,
    pub theirs_label: String,
    pub base_label: String,
    /// base text came from git's index, not from the file's markers
    pub base_from_index: bool,
    pub choice: Choice,
    pub edit: String,
}

#[derive(Clone, Debug)]
pub enum Seg {
    Common(String),
    Conflict(Hunk),
}

fn marker(line: &str, ch: char) -> Option<String> {
    let body = line.trim_end_matches(['\r', '\n']);
    let m: String = std::iter::repeat(ch).take(7).collect();
    let rest = body.strip_prefix(&m)?;
    if rest.starts_with(ch) {
        return None;
    }
    if rest.is_empty() || rest.starts_with(' ') {
        Some(rest.trim().to_string())
    } else {
        None
    }
}

/// Split a file with conflict markers into common text and conflicts.
/// Returns None when the markers are malformed (unterminated conflict).
pub fn parse(text: &str) -> Option<Vec<Seg>> {
    #[derive(PartialEq)]
    enum St {
        Normal,
        Ours,
        Base,
        Theirs,
    }
    let mut segs = vec![];
    let mut common = String::new();
    let mut st = St::Normal;
    let mut h = Hunk { ours: String::new(), theirs: String::new(), base: None, ours_label: String::new(), theirs_label: String::new(), base_label: String::new(), base_from_index: false, choice: Choice::Unresolved, edit: String::new() };
    for line in text.split_inclusive('\n') {
        match st {
            St::Normal => {
                if let Some(l) = marker(line, '<') {
                    if !common.is_empty() {
                        segs.push(Seg::Common(std::mem::take(&mut common)));
                    }
                    h = Hunk { ours: String::new(), theirs: String::new(), base: None, ours_label: l, theirs_label: String::new(), base_label: String::new(), base_from_index: false, choice: Choice::Unresolved, edit: String::new() };
                    st = St::Ours;
                } else {
                    common.push_str(line);
                }
            }
            St::Ours | St::Base => {
                if let Some(l) = marker(line, '|') {
                    h.base = Some(String::new());
                    h.base_label = l;
                    st = St::Base;
                } else if line.trim_end_matches(['\r', '\n']) == "=======" {
                    st = St::Theirs;
                } else if st == St::Ours {
                    h.ours.push_str(line);
                } else {
                    h.base.get_or_insert_with(String::new).push_str(line);
                }
            }
            St::Theirs => {
                if let Some(l) = marker(line, '>') {
                    h.theirs_label = l;
                    segs.push(Seg::Conflict(h.clone()));
                    st = St::Normal;
                } else {
                    h.theirs.push_str(line);
                }
            }
        }
    }
    if st != St::Normal {
        return None;
    }
    if !common.is_empty() {
        segs.push(Seg::Common(common));
    }
    Some(segs)
}

fn push_part(out: &mut String, part: &str, eol: &str) {
    out.push_str(part);
    if !part.is_empty() && !part.ends_with('\n') {
        out.push_str(eol);
    }
}

/// Text of one hunk with the current choice applied. `mine_is_ours` maps
/// git's ours/theirs to the user's mine/theirs.
pub fn hunk_text(h: &Hunk, mine_is_ours: bool, eol: &str) -> String {
    let (mine, theirs) = if mine_is_ours { (&h.ours, &h.theirs) } else { (&h.theirs, &h.ours) };
    let mut out = String::new();
    match h.choice {
        Choice::Mine => push_part(&mut out, mine, eol),
        Choice::Theirs => push_part(&mut out, theirs, eol),
        Choice::MineThenTheirs => {
            push_part(&mut out, mine, eol);
            push_part(&mut out, theirs, eol);
        }
        Choice::TheirsThenMine => {
            push_part(&mut out, theirs, eol);
            push_part(&mut out, mine, eol);
        }
        Choice::Base => push_part(&mut out, h.base.as_deref().unwrap_or(""), eol),
        Choice::Edited => push_part(&mut out, &h.edit, eol),
        Choice::Unresolved => {
            out.push_str(&format!("<<<<<<< {}{eol}", h.ours_label));
            push_part(&mut out, &h.ours, eol);
            if let (Some(b), false) = (&h.base, h.base_from_index) {
                out.push_str(&format!("||||||| {}{eol}", h.base_label));
                push_part(&mut out, b, eol);
            }
            out.push_str(&format!("======={eol}"));
            push_part(&mut out, &h.theirs, eol);
            out.push_str(&format!(">>>>>>> {}{eol}", h.theirs_label));
        }
    }
    out
}

pub fn render(segs: &[Seg], mine_is_ours: bool, eol: &str) -> String {
    let mut out = String::new();
    for s in segs {
        match s {
            Seg::Common(t) => out.push_str(t),
            Seg::Conflict(h) => out.push_str(&hunk_text(h, mine_is_ours, eol)),
        }
    }
    out
}

/// Display form: tabs expanded, and indentation kept as non-breaking spaces
/// (wrapped labels would otherwise drop leading blanks).
fn show_text(t: &str) -> String {
    let t = t.trim_end_matches(['\r', '\n']).replace("\r\n", "\n").replace('\t', "    ");
    t.split('\n')
        .map(|l| {
            let body = l.trim_start_matches(' ');
            format!("{}{}", "\u{a0}".repeat(l.len() - body.len()), body)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

enum Mode {
    /// line-by-line merge
    Text { segs: Vec<Seg>, eol: String },
    /// binary file, or deleted on one side: pick a whole side
    Whole { reason: String },
}

#[derive(Clone, Copy, PartialEq)]
enum Confirm {
    DiscardAndClose,
    Reload,
}

pub struct ConflictDlg {
    root: PathBuf,
    path: String,
    op: Operation,
    mine_is_ours: bool,
    mine_label: String,
    theirs_label: String,
    stages: ConflictStages,
    mode: Mode,
    dirty: bool,
    show_base: bool,
    expanded: HashSet<usize>,
    scroll_to: Option<usize>,
    current: Option<usize>,
    confirm: Option<Confirm>,
    error: Option<String>,
}

impl ConflictDlg {
    /// Open the editor for `path`. Falls back to the Resolve list when the
    /// path is a folder or is not in conflict.
    pub fn open(root: PathBuf, path: String) -> Box<dyn Dialog> {
        let conflicts = git::conflicted_paths(&root);
        let target = if conflicts.iter().any(|c| *c == path) {
            path.clone()
        } else {
            let prefix = if path.is_empty() { String::new() } else { format!("{}/", path.trim_end_matches('/')) };
            let inside: Vec<&String> = conflicts.iter().filter(|c| c.starts_with(&prefix)).collect();
            match inside.len() {
                1 => inside[0].clone(),
                0 if conflicts.is_empty() => {
                    return Box::new(super::MessageBox::info(&title_for(&root, "Edit Conflicts"), "There are no conflicts to resolve in this working tree."));
                }
                0 => return Box::new(super::MessageBox::info(&title_for(&root, "Edit Conflicts"), &format!("{} is not in conflict.\n\nConflicted files:\n{}", if path.is_empty() { "This item" } else { &path }, conflicts.join("\n")))),
                _ => return Box::new(super::basic::FileActionDlg::new(root, vec![path], super::basic::FileAction::Resolve)),
            }
        };
        Box::new(Self::new(root, target))
    }

    pub fn new(root: PathBuf, path: String) -> Self {
        let op = git::operation(&root);
        let (mine_label, theirs_label) = git::side_labels(&root, op);
        let stages = git::conflict_stages(&root, &path);
        let mut d = ConflictDlg {
            mine_is_ours: git::mine_is_ours(op),
            root,
            path,
            op,
            mine_label,
            theirs_label,
            stages,
            mode: Mode::Whole { reason: String::new() },
            dirty: false,
            show_base: false,
            expanded: HashSet::new(),
            scroll_to: None,
            current: None,
            confirm: None,
            error: None,
        };
        d.load(false);
        d
    }

    fn side_state(&self, data: &Option<Vec<u8>>) -> &'static str {
        match data {
            None => "deleted",
            Some(b) if b.contains(&0) => "binary",
            Some(_) => "modified",
        }
    }

    /// Read the working file (or, with `original`, rebuild it from the index stages).
    fn load(&mut self, original: bool) {
        self.dirty = false;
        self.current = None;
        self.expanded.clear();
        let (mine, theirs) = if self.mine_is_ours { (&self.stages.ours, &self.stages.theirs) } else { (&self.stages.theirs, &self.stages.ours) };
        if mine.is_none() || theirs.is_none() || self.stages.is_binary() {
            let reason = if self.stages.is_binary() {
                "This is a binary file, so it cannot be merged line by line.".to_string()
            } else {
                format!("Mine: {}.  Theirs: {}.\nOne side deleted the file while the other side changed it.", self.side_state(mine), self.side_state(theirs))
            };
            self.mode = Mode::Whole { reason };
            return;
        }
        let disk = std::fs::read(self.root.join(&self.path)).unwrap_or_default();
        let data = if original || disk.is_empty() {
            let labels = [self.label_for_ours(), "base".to_string(), self.label_for_theirs()];
            git::merge_file_from_stages(&self.root, &self.stages, [&labels[0], &labels[1], &labels[2]]).unwrap_or(disk)
        } else {
            disk
        };
        let text = String::from_utf8_lossy(&data).to_string();
        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" }.to_string();
        match parse(&text) {
            Some(mut segs) => {
                self.add_bases(&mut segs);
                self.mode = Mode::Text { segs, eol };
                if original {
                    self.dirty = true; // the working file still has the old content until saved
                }
            }
            None => {
                self.error = Some("The conflict markers in this file are incomplete, so the original conflict was loaded instead.".into());
                let labels = [self.label_for_ours(), "base".to_string(), self.label_for_theirs()];
                let fresh = git::merge_file_from_stages(&self.root, &self.stages, [&labels[0], &labels[1], &labels[2]]).unwrap_or_default();
                let t = String::from_utf8_lossy(&fresh).to_string();
                self.mode = Mode::Text { segs: parse(&t).unwrap_or_else(|| vec![Seg::Common(t.clone())]), eol };
                self.dirty = true;
            }
        }
    }

    /// git's default conflict style leaves out the common ancestor. Take it
    /// from a diff3 merge of the index stages when that merge produces the
    /// same conflicts as the file (i.e. the user has not reshaped them).
    fn add_bases(&self, segs: &mut [Seg]) {
        let hunks = segs.iter().filter(|s| matches!(s, Seg::Conflict(h) if h.base.is_none())).count();
        if hunks == 0 {
            return;
        }
        let Some(fresh) = git::merge_file_from_stages(&self.root, &self.stages, ["ours", "base", "theirs"]) else { return };
        let Some(full) = parse(&String::from_utf8_lossy(&fresh).replace("\r\n", "\n")) else { return };
        let norm = |t: &str| t.replace("\r\n", "\n");
        let a: Vec<&Hunk> = full.iter().filter_map(|s| if let Seg::Conflict(h) = s { Some(h) } else { None }).collect();
        let mut i = 0;
        let mut pairs = vec![];
        for (k, s) in segs.iter().enumerate() {
            if let Seg::Conflict(h) = s {
                match a.get(i) {
                    Some(f) if norm(&f.ours) == norm(&h.ours) && norm(&f.theirs) == norm(&h.theirs) => pairs.push((k, f.base.clone())),
                    _ => return, // shapes differ: show no base rather than a wrong one
                }
                i += 1;
            }
        }
        if i != a.len() {
            return;
        }
        for (k, b) in pairs {
            if let Seg::Conflict(h) = &mut segs[k] {
                if h.base.is_none() {
                    h.base = b;
                    h.base_from_index = true; // keep the file's own marker style when saving
                }
            }
        }
    }

    fn label_for_ours(&self) -> String {
        if self.mine_is_ours { format!("mine ({})", self.mine_label) } else { format!("theirs ({})", self.theirs_label) }
    }
    fn label_for_theirs(&self) -> String {
        if self.mine_is_ours { format!("theirs ({})", self.theirs_label) } else { format!("mine ({})", self.mine_label) }
    }

    fn counts(&self) -> (usize, usize) {
        match &self.mode {
            Mode::Text { segs, .. } => {
                let hunks: Vec<&Hunk> = segs.iter().filter_map(|s| if let Seg::Conflict(h) = s { Some(h) } else { None }).collect();
                (hunks.len(), hunks.iter().filter(|h| h.choice == Choice::Unresolved).count())
            }
            Mode::Whole { .. } => (1, 1),
        }
    }

    /// Segment indices of the conflicts.
    fn hunk_indices(&self) -> Vec<usize> {
        match &self.mode {
            Mode::Text { segs, .. } => segs.iter().enumerate().filter(|(_, s)| matches!(s, Seg::Conflict(_))).map(|(i, _)| i).collect(),
            _ => vec![],
        }
    }

    fn goto(&mut self, next: bool) {
        let idx = self.hunk_indices();
        if idx.is_empty() {
            return;
        }
        // prefer unresolved conflicts, like TortoiseMerge's "next conflict"
        let unresolved: Vec<usize> = idx
            .iter()
            .copied()
            .filter(|i| matches!(&self.mode, Mode::Text { segs, .. } if matches!(&segs[*i], Seg::Conflict(h) if h.choice == Choice::Unresolved)))
            .collect();
        let pool = if unresolved.is_empty() { idx } else { unresolved };
        let cur = self.current;
        let pick = if next {
            pool.iter().copied().find(|i| cur.map(|c| *i > c).unwrap_or(true)).unwrap_or(pool[0])
        } else {
            pool.iter().rev().copied().find(|i| cur.map(|c| *i < c).unwrap_or(true)).unwrap_or(*pool.last().unwrap())
        };
        self.current = Some(pick);
        self.scroll_to = Some(pick);
    }

    fn set_all_unresolved(&mut self, c: Choice) {
        if let Mode::Text { segs, .. } = &mut self.mode {
            for s in segs.iter_mut() {
                if let Seg::Conflict(h) = s {
                    if h.choice == Choice::Unresolved {
                        h.choice = c;
                        self.dirty = true;
                    }
                }
            }
        }
    }

    fn save(&mut self) -> bool {
        if let Mode::Text { segs, eol } = &self.mode {
            let out = render(segs, self.mine_is_ours, eol);
            match std::fs::write(self.root.join(&self.path), out) {
                Ok(_) => {
                    self.dirty = false;
                    self.error = None;
                    true
                }
                Err(e) => {
                    self.error = Some(format!("Could not save {}: {e}", self.path));
                    false
                }
            }
        } else {
            true
        }
    }

    fn after_resolved(&self) -> Action {
        Action::Replace(Box::new(ResolvedDlg::new(self.root.clone(), self.path.clone())))
    }

    fn ui_whole(&mut self, ui: &mut egui::Ui, reason: &str) -> Action {
        let mut act = Action::None;
        let (mine, theirs) = if self.mine_is_ours { (&self.stages.ours, &self.stages.theirs) } else { (&self.stages.theirs, &self.stages.ours) };
        let (mine_state, theirs_state) = (self.side_state(mine), self.side_state(theirs));
        super::bottom_bar(ui, "cf_whole_b", |ui| {
            if style::button(ui, "Cancel").clicked() {
                act = Action::Close;
            }
        });
        super::form_body(ui, |ui| {
            ui.label(RichText::new(format!("Conflict in {}", self.path)).strong());
            ui.add_space(4.0);
            ui.label(reason);
            ui.add_space(8.0);
            style::group_box(ui, "Resolve", |ui| {
                let mine_txt = if mine_state == "deleted" { "Use mine (delete the file)".to_string() } else { "Use mine (keep my version)".to_string() };
                let theirs_txt = if theirs_state == "deleted" { "Use theirs (delete the file)".to_string() } else { "Use theirs (take their version)".to_string() };
                ui.horizontal(|ui| {
                    if style::button(ui, &mine_txt).clicked() {
                        act = Action::Replace(Box::new(resolve_progress(&self.root, &[self.path.clone()], true)));
                    }
                    ui.label(RichText::new(format!("Mine: {}", self.mine_label)).color(Color32::DARK_GRAY));
                });
                ui.horizontal(|ui| {
                    if style::button(ui, &theirs_txt).clicked() {
                        act = Action::Replace(Box::new(resolve_progress(&self.root, &[self.path.clone()], false)));
                    }
                    ui.label(RichText::new(format!("Theirs: {}", self.theirs_label)).color(Color32::DARK_GRAY));
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if self.root.join(&self.path).exists() && style::button(ui, "Open file").clicked() {
                        crate::filelist::open_path(&self.root.join(&self.path));
                    }
                    if style::button(ui, "Mark as resolved (keep the file as it is now)").clicked() {
                        act = Action::Replace(Box::new(
                            Progress::new(self.root.clone(), "Resolve", vec![git::mark_resolved_args(&[self.path.clone()])]),
                        ));
                    }
                });
            });
        });
        act
    }
}

/// Progress window that resolves `paths` using mine or theirs.
pub fn resolve_progress(root: &std::path::Path, paths: &[String], mine: bool) -> Progress {
    let steps: Vec<Vec<String>> = paths.iter().flat_map(|p| git::resolve_side_steps(root, p, mine)).collect();
    Progress::new(root.to_path_buf(), if mine { "Resolve using mine" } else { "Resolve using theirs" }, steps)
}

fn text_block(ui: &mut egui::Ui, title: &str, text: &str, bg: Color32, selected: bool, hover: &str) -> egui::Response {
    let stroke = if selected { Stroke::new(2.0_f32, style::ACCENT) } else { Stroke::new(1.0_f32, style::BORDER) };
    let r = egui::Frame::none()
        .rounding(style::RADIUS)
        .fill(bg)
        .stroke(stroke)
        .inner_margin(egui::Margin::same(5.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // not justified: a justified layout drops the text's indentation
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.label(RichText::new(title).small().family(style::semibold()).color(style::MUTED));
                if text.is_empty() {
                    ui.label(RichText::new("(no lines)").italics().color(Color32::GRAY));
                } else {
                    ui.add(egui::Label::new(RichText::new(show_text(text)).monospace().color(Color32::BLACK)).wrap());
                }
            });
        })
        .response;
    let r = ui.interact(r.rect, r.id.with("click"), Sense::click());
    r.on_hover_text(hover)
}

impl Dialog for ConflictDlg {
    fn title(&self) -> String {
        format!("{} - Edit Conflicts - TerrapinMerge", std::path::Path::new(&self.path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())
    }
    fn size(&self) -> [f32; 2] {
        match self.mode {
            Mode::Text { .. } => [1180.0, 800.0],
            Mode::Whole { .. } => [620.0, 330.0],
        }
    }
    fn min_size(&self) -> [f32; 2] {
        [560.0, 300.0]
    }
    fn esc_closes(&self) -> bool {
        !self.dirty && self.confirm.is_none()
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        if let Mode::Whole { reason } = &self.mode {
            let reason = reason.clone();
            return self.ui_whole(ui, &reason);
        }
        let mut act = Action::None;
        let (total, unresolved) = self.counts();

        // ---------------- confirmation popups
        if let Some(c) = self.confirm {
            let (msg, yes) = match c {
                Confirm::DiscardAndClose => ("You have unsaved changes. Close without saving?", "Discard changes"),
                Confirm::Reload => ("Throw away your choices and edits and reload the original conflict from git?", "Reload"),
            };
            egui::Window::new("TerrapinMerge").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ui.ctx(), |ui| {
                ui.label(msg);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if style::destructive_button(ui, yes).clicked() {
                        self.confirm = None;
                        match c {
                            Confirm::DiscardAndClose => act = Action::Close,
                            Confirm::Reload => self.load(true),
                        }
                    }
                    if style::default_button(ui, "Cancel").clicked() {
                        self.confirm = None;
                    }
                });
            });
        }

        // ---------------- toolbar
        egui::TopBottomPanel::top("cf_tb").frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 0.0, bottom: 6.0 })).show_separator_line(false).show_inside(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let keys_prev = ui.input(|i| (i.key_pressed(egui::Key::F7) && i.modifiers.shift) || (i.key_pressed(egui::Key::ArrowUp) && i.modifiers.command));
                let keys_next = ui.input(|i| (i.key_pressed(egui::Key::F7) && !i.modifiers.shift) || (i.key_pressed(egui::Key::ArrowDown) && i.modifiers.command));
                if ui.button("⬆ Previous conflict").on_hover_text("Shift+F7 / ⌘↑").clicked() || (keys_prev && self.confirm.is_none()) {
                    self.goto(false);
                }
                if ui.button("⬇ Next conflict").on_hover_text("F7 / ⌘↓").clicked() || (keys_next && self.confirm.is_none()) {
                    self.goto(true);
                }
                ui.separator();
                if ui.add_enabled(unresolved > 0, egui::Button::new("Use theirs for all unresolved")).clicked() {
                    self.set_all_unresolved(Choice::Theirs);
                }
                if ui.add_enabled(unresolved > 0, egui::Button::new("Use mine for all unresolved")).clicked() {
                    self.set_all_unresolved(Choice::Mine);
                }
                ui.separator();
                ui.toggle_value(&mut self.show_base, "Show base");
                if ui.button("Reload original conflict").on_hover_text("Rebuild the file from git's three versions (base, mine, theirs)").clicked() {
                    self.confirm = Some(Confirm::Reload);
                }
                if ui.button("Open file").clicked() {
                    crate::filelist::open_path(&self.root.join(&self.path));
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&self.path).strong());
                if self.op != Operation::None {
                    ui.label(RichText::new(format!("({} in progress)", self.op.label())).color(Color32::DARK_GRAY));
                }
                ui.add_space(10.0);
                chip(ui, THEIRS_BG, &format!("Theirs: {}", self.theirs_label));
                chip(ui, MINE_BG, &format!("Mine: {}", self.mine_label));
            });
        });

        // ---------------- bottom: status + buttons
        let save_key = ui.input(|i| i.key_pressed(egui::Key::S) && i.modifiers.command);
        let (dirty_now, err_now) = (self.dirty, self.error.clone());
        super::bottom_two_rows(
            ui,
            "cf_bottom",
            |ui| {
                if total == 0 {
                    ui.label(RichText::new("No conflict markers left in this file.").color(RESOLVED_FG));
                } else if unresolved == 0 {
                    ui.label(RichText::new(format!("All {total} conflicts resolved.")).color(RESOLVED_FG).strong());
                } else {
                    ui.label(RichText::new(format!("{unresolved} of {total} conflicts unresolved")).color(UNRESOLVED_FG).strong());
                }
                if dirty_now {
                    ui.label(RichText::new("  (not saved)").color(Color32::DARK_GRAY));
                }
                if let Some(e) = &err_now {
                    ui.label(RichText::new(e).color(UNRESOLVED_FG));
                }
            },
            |ui| {
                let can_resolve = unresolved == 0;
                let r = style::primary_button(ui, can_resolve, "Save and Mark as Resolved")
                    .on_disabled_hover_text("Resolve every conflict first (or Save to keep working later)");
                if r.clicked() && self.save() {
                    match git::run(&self.root, &git::mark_resolved_args(&[self.path.clone()]).iter().map(|s| s.as_str()).collect::<Vec<_>>()) {
                        Ok(_) => act = self.after_resolved(),
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
                if style::button(ui, "Save").on_hover_text("⌘S — unresolved conflicts keep their markers").clicked() || (save_key && self.confirm.is_none()) {
                    self.save();
                }
                if style::button(ui, "Cancel").clicked() {
                    if self.dirty {
                        self.confirm = Some(Confirm::DiscardAndClose);
                    } else {
                        act = Action::Close;
                    }
                }
            },
        );

        // ---------------- body
        let mine_is_ours = self.mine_is_ours;
        let eol_s = if let Mode::Text { eol, .. } = &self.mode { eol.clone() } else { "\n".into() };
        let (mine_label, theirs_label) = (self.mine_label.clone(), self.theirs_label.clone());
        let show_base = self.show_base;
        let scroll_to = self.scroll_to.take();
        let mut changed = false;
        let mut clicked_hunk = None;
        let expanded = &mut self.expanded;
        let current = self.current;
        let Mode::Text { segs, .. } = &mut self.mode else { return act };
        let n_segs = segs.len();
        let hunk_total = segs.iter().filter(|s| matches!(s, Seg::Conflict(_))).count();
        egui::CentralPanel::default().frame(style::list_frame().inner_margin(egui::Margin::same(6.0))).show_inside(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let mut k = 0;
                for (i, seg) in segs.iter_mut().enumerate() {
                    match seg {
                        Seg::Common(t) => common_block(ui, i, n_segs, t, expanded),
                        Seg::Conflict(h) => {
                            k += 1;
                            let resolved = h.choice != Choice::Unresolved;
                            // the frame eases from red to green as the conflict gets resolved
                            let t = ui.ctx().animate_bool_with_time(egui::Id::new(("hunk", i)), resolved, style::anim(0.2));
                            let border = if current == Some(i) { style::ACCENT } else { lerp_color(style::ERROR, style::SUCCESS, t) };
                            let resp = egui::Frame::none().fill(Color32::WHITE).rounding(style::RADIUS_CONTAINER).stroke(Stroke::new(1.5_f32, border)).inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                let (mine, theirs) = if mine_is_ours { (h.ours.clone(), h.theirs.clone()) } else { (h.theirs.clone(), h.ours.clone()) };
                                let before = h.choice;
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(format!("Conflict {k} of {hunk_total}")).strong());
                                    ui.label(RichText::new(h.choice.label()).color(if resolved { RESOLVED_FG } else { UNRESOLVED_FG }).strong());
                                    ui.add_space(12.0);
                                    if ui.selectable_label(h.choice == Choice::Theirs, "Use theirs").clicked() {
                                        h.choice = Choice::Theirs;
                                    }
                                    if ui.selectable_label(h.choice == Choice::Mine, "Use mine").clicked() {
                                        h.choice = Choice::Mine;
                                    }
                                    if ui.selectable_label(h.choice == Choice::TheirsThenMine, "Theirs then mine").clicked() {
                                        h.choice = Choice::TheirsThenMine;
                                    }
                                    if ui.selectable_label(h.choice == Choice::MineThenTheirs, "Mine then theirs").clicked() {
                                        h.choice = Choice::MineThenTheirs;
                                    }
                                    if h.base.is_some() && ui.selectable_label(h.choice == Choice::Base, "Use base").clicked() {
                                        h.choice = Choice::Base;
                                    }
                                    if ui.selectable_label(h.choice == Choice::Edited, "Edit…").on_hover_text("Edit the merged text by hand").clicked() && h.choice != Choice::Edited {
                                        // start from whatever is shown now
                                        let start = if h.choice == Choice::Unresolved { format!("{}{}", mine, theirs) } else { hunk_text(h, mine_is_ours, &eol_s) };
                                        h.edit = start.replace("\r\n", "\n");
                                        h.choice = Choice::Edited;
                                    }
                                    if resolved && ui.button("Undo").on_hover_text("Mark this conflict unresolved again").clicked() {
                                        h.choice = Choice::Unresolved;
                                    }
                                });
                                ui.add_space(2.0);
                                ui.columns(2, |cols| {
                                    let sel_t = matches!(h.choice, Choice::Theirs | Choice::TheirsThenMine | Choice::MineThenTheirs);
                                    let sel_m = matches!(h.choice, Choice::Mine | Choice::TheirsThenMine | Choice::MineThenTheirs);
                                    if text_block(&mut cols[0], &format!("Theirs — {theirs_label}"), &theirs, THEIRS_BG, sel_t, "Click to use this text block").clicked() {
                                        h.choice = Choice::Theirs;
                                    }
                                    if text_block(&mut cols[1], &format!("Mine — {mine_label}"), &mine, MINE_BG, sel_m, "Click to use this text block").clicked() {
                                        h.choice = Choice::Mine;
                                    }
                                });
                                if show_base {
                                    if let Some(b) = h.base.clone() {
                                        if text_block(ui, "Base — common ancestor", &b, BASE_BG, h.choice == Choice::Base, "Click to use the common ancestor").clicked() {
                                            h.choice = Choice::Base;
                                        }
                                    }
                                }
                                // merged result
                                let bg = if resolved { RESOLVED_BG } else { UNRESOLVED_BG };
                                egui::Frame::none().fill(bg).rounding(style::RADIUS).stroke(Stroke::new(1.0_f32, style::BORDER)).inner_margin(egui::Margin::same(6.0)).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(RichText::new("Merged").small().family(style::semibold()).color(style::MUTED));
                                    match h.choice {
                                        Choice::Unresolved => {
                                            ui.label(RichText::new("Not resolved yet — choose a side above, or click a text block. If you Save now the conflict markers stay in the file.").italics().color(UNRESOLVED_FG));
                                        }
                                        Choice::Edited => {
                                            let rows = h.edit.lines().count().clamp(2, 30);
                                            if ui.add(TextEdit::multiline(&mut h.edit).code_editor().desired_width(f32::INFINITY).desired_rows(rows)).changed() {
                                                changed = true;
                                            }
                                        }
                                        _ => {
                                            let t = hunk_text(h, mine_is_ours, &eol_s);
                                            if t.is_empty() {
                                                ui.label(RichText::new("(no lines — this block is removed)").italics().color(Color32::GRAY));
                                            } else {
                                                ui.add(egui::Label::new(RichText::new(show_text(&t)).monospace().color(Color32::BLACK)).wrap());
                                            }
                                        }
                                    }
                                });
                                if h.choice != before {
                                    changed = true;
                                    clicked_hunk = Some(i);
                                }
                            });
                            if scroll_to == Some(i) {
                                resp.response.scroll_to_me(Some(egui::Align::TOP));
                            }
                        }
                    }
                }
            });
        });
        if changed {
            self.dirty = true;
        }
        if clicked_hunk.is_some() {
            self.current = clicked_hunk;
        }
        act
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn chip(ui: &mut egui::Ui, bg: Color32, text: &str) {
    egui::Frame::none().fill(bg).rounding(10.0).inner_margin(egui::Margin::symmetric(8.0, 2.0)).show(ui, |ui| {
        ui.label(text);
    });
}

/// Unchanged text between conflicts; long stretches are folded.
fn common_block(ui: &mut egui::Ui, i: usize, n: usize, t: &str, expanded: &mut HashSet<usize>) {
    let lines: Vec<&str> = t.split_inclusive('\n').collect();
    let (head, tail) = match (i == 0, i + 1 == n) {
        (true, true) => (lines.len(), 0),
        (true, false) => (0, CONTEXT),
        (false, true) => (CONTEXT, 0),
        _ => (CONTEXT, CONTEXT),
    };
    let fold = !expanded.contains(&i) && lines.len() > head + tail + 2;
    let show = |ui: &mut egui::Ui, part: &[&str]| {
        if !part.is_empty() {
            ui.add(egui::Label::new(RichText::new(show_text(&part.concat())).monospace().color(Color32::from_rgb(60, 60, 60))).wrap());
        }
    };
    if fold {
        show(ui, &lines[..head]);
        let hidden = lines.len() - head - tail;
        if style::link(ui, &format!("··· {hidden} unchanged lines (click to show) ···")).clicked() {
            expanded.insert(i);
        }
        show(ui, &lines[lines.len() - tail..]);
    } else {
        show(ui, &lines);
    }
}

// ================================================================== after resolving

/// Shown after "Save and Mark as Resolved": what to do next, like
/// TortoiseGit's prompts after the last conflict is resolved.
pub struct ResolvedDlg {
    root: PathBuf,
    path: String,
    remaining: Vec<String>,
    op: Operation,
}

impl ResolvedDlg {
    pub fn new(root: PathBuf, path: String) -> Self {
        ResolvedDlg { remaining: git::conflicted_paths(&root), op: git::operation(&root), root, path }
    }
}

impl Dialog for ResolvedDlg {
    fn title(&self) -> String {
        title_for(&self.root, "Resolved")
    }
    fn size(&self) -> [f32; 2] {
        [520.0, 220.0]
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let mut act = Action::None;
        let root_s = self.root.to_string_lossy().to_string();
        super::bottom_bar(ui, "rsd_b", |ui| {
            if style::default_button(ui, "Close").clicked() {
                act = Action::Close;
            }
            if let Some(next) = self.remaining.first() {
                if style::button(ui, "Resolve...").clicked() {
                    act = Action::SpawnAndClose(vec!["resolve".into(), root_s.clone()]);
                }
                if style::button(ui, "Edit next conflict").clicked() {
                    act = Action::Replace(Box::new(ConflictDlg::new(self.root.clone(), next.clone())));
                }
            } else {
                match self.op {
                    Operation::Rebase | Operation::CherryPick | Operation::Revert => {
                        let label = format!("Continue {}", self.op.label());
                        if style::button(ui, &label).clicked() {
                            let a = self.op.continue_args().unwrap_or_default();
                            act = Action::Replace(Box::new(Progress::new(self.root.clone(), &label, vec![a])));
                        }
                    }
                    _ => {
                        if style::button(ui, "Commit...").clicked() {
                            act = Action::SpawnAndClose(vec!["commit".into(), root_s.clone()]);
                        }
                    }
                }
            }
        });
        super::form_body(ui, |ui| {
            ui.label(RichText::new(format!("{} is marked as resolved.", self.path)).color(RESOLVED_FG).strong());
            ui.add_space(8.0);
            if self.remaining.is_empty() {
                ui.label("All conflicts are resolved.");
                match self.op {
                    Operation::Merge => ui.label("Commit to finish the merge."),
                    Operation::Rebase => ui.label("Continue the rebase to apply the next commit."),
                    Operation::CherryPick | Operation::Revert => ui.label(format!("Continue the {} to create the commit.", self.op.label().to_lowercase())),
                    Operation::None => ui.label("You can commit the result when you are ready."),
                };
            } else {
                ui.label(format!("{} more file(s) still have conflicts:", self.remaining.len()));
                for p in self.remaining.iter().take(6) {
                    ui.label(RichText::new(format!("  {p}")).color(UNRESOLVED_FG));
                }
                if self.remaining.len() > 6 {
                    ui.label(format!("  … and {} more", self.remaining.len() - 6));
                }
            }
        });
        act
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "a\n<<<<<<< HEAD\nmine line\n||||||| base\nbase line\n=======\ntheir line\n>>>>>>> feature\nz\n";

    #[test]
    fn parses_and_renders_conflicts() {
        let segs = parse(SAMPLE).unwrap();
        assert_eq!(segs.len(), 3);
        let Seg::Conflict(h) = &segs[1] else { panic!() };
        assert_eq!(h.ours, "mine line\n");
        assert_eq!(h.theirs, "their line\n");
        assert_eq!(h.base.as_deref(), Some("base line\n"));
        assert_eq!(h.theirs_label, "feature");
        // untouched: identical round trip
        assert_eq!(render(&segs, true, "\n"), SAMPLE);
        let mut s = segs.clone();
        if let Seg::Conflict(h) = &mut s[1] {
            h.choice = Choice::Mine;
        }
        assert_eq!(render(&s, true, "\n"), "a\nmine line\nz\n");
        // during a rebase "mine" is git's theirs
        assert_eq!(render(&s, false, "\n"), "a\ntheir line\nz\n");
        if let Seg::Conflict(h) = &mut s[1] {
            h.choice = Choice::TheirsThenMine;
        }
        assert_eq!(render(&s, true, "\n"), "a\ntheir line\nmine line\nz\n");
        if let Seg::Conflict(h) = &mut s[1] {
            h.choice = Choice::Edited;
            h.edit = "hand".into();
        }
        assert_eq!(render(&s, true, "\n"), "a\nhand\nz\n");
        assert!(parse("<<<<<<< x\nno end\n").is_none());
        // a line of 8 '=' or a markdown rule is not a marker
        assert_eq!(parse("========\n").unwrap().len(), 1);
    }

    fn sh(dir: &std::path::Path, args: &[&str]) -> bool {
        std::process::Command::new("git").current_dir(dir).args(args).env("GIT_EDITOR", "true").output().unwrap().status.success()
    }

    fn repo(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tgit-conflict-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(sh(&dir, &["init", "-q", "-b", "main"]));
        sh(&dir, &["config", "user.name", "T"]);
        sh(&dir, &["config", "user.email", "t@e.x"]);
        std::fs::write(dir.join("f.txt"), "1\n2\n3\n").unwrap();
        std::fs::write(dir.join("gone.txt"), "x\n").unwrap();
        sh(&dir, &["add", "."]);
        sh(&dir, &["commit", "-qm", "base"]);
        sh(&dir, &["checkout", "-qb", "feature"]);
        std::fs::write(dir.join("f.txt"), "1\nfeature\n3\n").unwrap();
        std::fs::write(dir.join("gone.txt"), "changed on feature\n").unwrap();
        sh(&dir, &["commit", "-qam", "feature change"]);
        sh(&dir, &["checkout", "-q", "main"]);
        std::fs::write(dir.join("f.txt"), "1\nmain\n3\n").unwrap();
        sh(&dir, &["rm", "-q", "gone.txt"]);
        sh(&dir, &["commit", "-qam", "main change"]);
        dir
    }

    #[test]
    fn merge_conflict_end_to_end() {
        let dir = repo("merge");
        assert!(!sh(&dir, &["merge", "feature"]), "merge should conflict");
        assert_eq!(git::operation(&dir), Operation::Merge);
        assert_eq!(git::conflicted_paths(&dir), vec!["f.txt".to_string(), "gone.txt".to_string()]);
        let (mine, theirs) = git::side_labels(&dir, Operation::Merge);
        assert_eq!((mine.as_str(), theirs.as_str()), ("main", "feature"));

        // text conflict: open the editor model, take theirs, save, mark resolved
        let mut d = ConflictDlg::new(dir.clone(), "f.txt".into());
        assert_eq!(d.counts(), (1, 1));
        // base filled in from the index; saving untouched keeps the file byte for byte
        let disk = std::fs::read_to_string(dir.join("f.txt")).unwrap();
        if let Mode::Text { segs, eol } = &d.mode {
            assert!(segs.iter().any(|s| matches!(s, Seg::Conflict(h) if h.base.as_deref() == Some("2\n"))));
            assert_eq!(render(segs, true, eol), disk);
        } else {
            panic!("expected text mode");
        }
        d.set_all_unresolved(Choice::Theirs);
        assert_eq!(d.counts(), (1, 0));
        assert!(d.save());
        assert_eq!(std::fs::read_to_string(dir.join("f.txt")).unwrap(), "1\nfeature\n3\n");
        assert!(sh(&dir, &git::mark_resolved_args(&["f.txt".into()]).iter().map(|s| s.as_str()).collect::<Vec<_>>()));

        // modify/delete conflict: whole-file mode, "use theirs" keeps feature's version
        let d = ConflictDlg::new(dir.clone(), "gone.txt".into());
        assert!(matches!(d.mode, Mode::Whole { .. }));
        for st in git::resolve_side_steps(&dir, "gone.txt", false) {
            assert!(sh(&dir, &st.iter().map(|s| s.as_str()).collect::<Vec<_>>()), "{st:?}");
        }
        assert_eq!(std::fs::read_to_string(dir.join("gone.txt")).unwrap(), "changed on feature\n");
        assert!(git::conflicted_paths(&dir).is_empty());
        assert!(sh(&dir, &["commit", "-qm", "merged"]));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn rebase_swaps_mine_and_theirs() {
        let dir = repo("rebase");
        sh(&dir, &["checkout", "-q", "feature"]);
        assert!(!sh(&dir, &["rebase", "main"]), "rebase should conflict");
        assert_eq!(git::operation(&dir), Operation::Rebase);
        // "mine" during a rebase is the feature commit being replayed
        for st in git::resolve_side_steps(&dir, "f.txt", true) {
            assert!(sh(&dir, &st.iter().map(|s| s.as_str()).collect::<Vec<_>>()));
        }
        assert_eq!(std::fs::read_to_string(dir.join("f.txt")).unwrap(), "1\nfeature\n3\n");
        // the editor shows the same mapping
        let mut d = ConflictDlg::new(dir.clone(), "gone.txt".into());
        assert!(matches!(d.mode, Mode::Whole { .. }));
        d.load(true);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn reload_original_and_markers() {
        let dir = repo("reload");
        assert!(!sh(&dir, &["merge", "feature"]));
        // user wrecked the markers: the editor still loads the original conflict
        std::fs::write(dir.join("f.txt"), "<<<<<<< HEAD\nbroken\n").unwrap();
        let d = ConflictDlg::new(dir.clone(), "f.txt".into());
        assert_eq!(d.counts(), (1, 1));
        assert!(d.error.is_some());
        let st = git::conflict_stages(&dir, "f.txt");
        let fresh = git::merge_file_from_stages(&dir, &st, ["mine", "base", "theirs"]).unwrap();
        assert!(git::has_conflict_markers(&fresh));
        assert!(String::from_utf8_lossy(&fresh).contains("||||||| base"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
