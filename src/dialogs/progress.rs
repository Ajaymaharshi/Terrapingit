//! "Git Command Progress" window: runs one or more git commands, streams the
//! output with colours, and offers follow-up buttons (Push..., Show Log, ...).

use super::{title_for, Action, Dialog};
use crate::{git, style};
use egui::{Color32, RichText};
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Cmd,
    Out,
    Err,
    Ok,
    Fail,
}

#[derive(Clone, PartialEq)]
enum State {
    Running,
    Success,
    Failed(i32),
    Aborted,
}

#[derive(Default)]
struct Shared {
    lines: Vec<(Kind, String)>,
    /// git progress uses \r to redraw a line in place
    partial_cr: bool,
    state: Option<State>,
    child: Option<Child>,
    abort: bool,
}

#[derive(Clone)]
pub struct FollowUp {
    pub label: String,
    pub args: Vec<String>,
}

pub struct Progress {
    root: PathBuf,
    title: String,
    shared: Arc<Mutex<Shared>>,
    started: Instant,
    pub follow_ups: Vec<FollowUp>,
    auto_close: bool,
    scroll_to_bottom: bool,
    is_repo: bool,
    /// conflict state, read once when the commands have finished
    post: Option<(Vec<String>, git::Operation)>,
    confirm_abort: bool,
}

impl Progress {
    pub fn new(root: PathBuf, what: &str, steps: Vec<Vec<String>>) -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let s2 = shared.clone();
        let r2 = root.clone();
        std::thread::spawn(move || run_steps(r2, steps, s2));
        Progress {
            is_repo: git::is_repo(&root),
            title: title_for(&root, what),
            root,
            shared,
            started: Instant::now(),
            follow_ups: vec![],
            auto_close: crate::settings::Settings::load().auto_close_progress,
            scroll_to_bottom: true,
            post: None,
            confirm_abort: false,
        }
    }

    pub fn with_follow_up(mut self, label: &str, args: Vec<String>) -> Self {
        self.follow_ups.push(FollowUp { label: label.into(), args });
        self
    }
}

fn push_text(sh: &Arc<Mutex<Shared>>, kind: Kind, chunk: &str) {
    let mut s = sh.lock().unwrap();
    for (i, piece) in chunk.split('\n').enumerate() {
        if i > 0 {
            s.partial_cr = false;
            s.lines.push((kind, String::new()));
        }
        let mut segs = piece.split('\r').peekable();
        let mut first = true;
        while let Some(seg) = segs.next() {
            if !first {
                // carriage return: overwrite current line
                if let Some(last) = s.lines.last_mut() {
                    last.1.clear();
                }
                s.partial_cr = true;
            }
            first = false;
            if s.lines.is_empty() {
                s.lines.push((kind, String::new()));
            }
            let last = s.lines.last_mut().unwrap();
            last.1.push_str(seg);
            if last.1.is_empty() {
                last.0 = kind;
            }
        }
    }
}

fn run_steps(root: PathBuf, steps: Vec<Vec<String>>, sh: Arc<Mutex<Shared>>) {
    let exe = std::env::current_exe().unwrap_or_default();
    for step in steps {
        if step.is_empty() {
            continue;
        }
        if sh.lock().unwrap().abort {
            break;
        }
        // first element may be "git" or a git sub-command
        let args: Vec<String> = if step[0] == "git" { step[1..].to_vec() } else { step.clone() };
        {
            let mut s = sh.lock().unwrap();
            s.lines.push((Kind::Cmd, format!("git {}", args.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() }).collect::<Vec<_>>().join(" "))));
            s.lines.push((Kind::Out, String::new()));
        }
        let t0 = Instant::now();
        let mut c = git::cmd(&root);
        c.args(&args)
            .env("GIT_ASKPASS", &exe)
            .env("SSH_ASKPASS", &exe)
            .env("SSH_ASKPASS_REQUIRE", "force")
            .env("TERRAPIN_ASKPASS", "1")
            .env("DISPLAY", std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into()))
            .env("GIT_EDITOR", "true")
            .env("GIT_MERGE_AUTOEDIT", "no")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match c.spawn() {
            Ok(ch) => ch,
            Err(e) => {
                let mut s = sh.lock().unwrap();
                s.lines.push((Kind::Fail, format!("Could not start git: {e}")));
                s.state = Some(State::Failed(-1));
                return;
            }
        };
        let mut out = child.stdout.take().unwrap();
        let mut err = child.stderr.take().unwrap();
        sh.lock().unwrap().child = Some(child);
        let sh_o = sh.clone();
        let t_out = std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = out.read(&mut buf) {
                if n == 0 {
                    break;
                }
                push_text(&sh_o, Kind::Out, &String::from_utf8_lossy(&buf[..n]));
            }
        });
        let sh_e = sh.clone();
        let t_err = std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                push_text(&sh_e, Kind::Err, &String::from_utf8_lossy(&buf[..n]));
            }
        });
        let _ = t_out.join();
        let _ = t_err.join();
        let status = {
            let mut s = sh.lock().unwrap();
            s.child.take().and_then(|mut c| c.wait().ok())
        };
        let mut s = sh.lock().unwrap();
        // remove trailing empty line
        if s.lines.last().map(|l| l.1.is_empty()).unwrap_or(false) {
            s.lines.pop();
        }
        if s.abort {
            s.lines.push((Kind::Fail, "Aborted by user.".into()));
            s.state = Some(State::Aborted);
            return;
        }
        let code = status.and_then(|st| st.code()).unwrap_or(-1);
        if code != 0 {
            s.lines.push((Kind::Fail, format!("git did not exit cleanly (exit code {code}) ({} ms @ {})", t0.elapsed().as_millis(), chrono::Local::now().format("%Y-%m-%d %H:%M:%S"))));
            s.state = Some(State::Failed(code));
            return;
        }
        s.lines.push((Kind::Out, String::new()));
    }
    let mut s = sh.lock().unwrap();
    if s.state.is_none() {
        s.lines.push((Kind::Ok, format!("Success ({})", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"))));
        s.state = Some(State::Success);
    }
}

impl Dialog for Progress {
    fn title(&self) -> String {
        self.title.clone()
    }
    fn size(&self) -> [f32; 2] {
        [720.0, 440.0]
    }
    fn esc_closes(&self) -> bool {
        self.shared.lock().unwrap().state.is_some()
    }
    fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let (state, lines) = {
            let s = self.shared.lock().unwrap();
            (s.state.clone().unwrap_or(State::Running), s.lines.clone())
        };
        if state != State::Running && self.post.is_none() && self.is_repo {
            self.post = Some((git::conflicted_paths(&self.root), git::operation(&self.root)));
        }
        let (conflicts, op) = self.post.clone().unwrap_or((vec![], git::Operation::None));
        if state == State::Running {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
        } else if state == State::Success && self.auto_close && conflicts.is_empty() && op == git::Operation::None {
            return Action::Close;
        }
        let mut act = Action::None;
        let root_s = self.root.to_string_lossy().to_string();

        if self.confirm_abort {
            egui::Window::new("Abort").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ui.ctx(), |ui| {
                ui.label(format!("Abort the {} and go back to the state before it started?\nConflict resolutions made so far will be lost.", op.label().to_lowercase()));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if style::destructive_button(ui, &format!("Abort {}", op.label())).clicked() {
                        self.confirm_abort = false;
                        if let Some(a) = op.abort_args() {
                            act = Action::Replace(Box::new(Progress::new(self.root.clone(), &format!("Abort {}", op.label()), vec![a])));
                        }
                    }
                    if style::default_button(ui, "Cancel").clicked() {
                        self.confirm_abort = false;
                    }
                });
            });
        }

        egui::TopBottomPanel::bottom("prog_bottom")
            .frame(egui::Frame::none().fill(style::DIALOG_BG).inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 8.0, bottom: 0.0 }))
            .show_separator_line(false)
            .show_inside(ui, |ui| {
                // progress bar + status text
                let bar_color = match state {
                    State::Running => crate::style::ACCENT,
                    State::Success => crate::style::SUCCESS,
                    _ => crate::style::ERROR,
                };
                if !conflicts.is_empty() {
                    // like TortoiseGit: say which files conflict and offer to resolve them
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgb(0xff, 0xec, 0xe9))
                        .stroke(egui::Stroke::new(1.0_f32, crate::style::ERROR_MUTED))
                        .rounding(crate::style::RADIUS_ELEMENT)
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let what = if op == git::Operation::None { String::new() } else { format!(" — {} stopped", op.label().to_lowercase()) };
                            ui.label(RichText::new(format!("⚠ {} file(s) have conflicts{what}. Click a file to edit its conflicts:", conflicts.len())).color(crate::style::TEXT_ERROR).strong());
                            egui::ScrollArea::vertical().max_height(90.0).show(ui, |ui| {
                                for c in &conflicts {
                                    if style::link(ui, c).on_hover_text("Edit conflicts").clicked() {
                                        act = Action::Spawn(vec!["conflicteditor".into(), self.root.join(c).to_string_lossy().to_string()]);
                                    }
                                }
                            });
                        });
                    ui.add_space(4.0);
                }
                progress_bar(ui, state == State::Running, self.started.elapsed().as_secs_f32(), bar_color);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if state == State::Success && conflicts.is_empty() {
                        for f in self.follow_ups.clone() {
                            if style::button(ui, &f.label).clicked() {
                                act = Action::SpawnAndClose(f.args.clone());
                            }
                        }
                    }
                    if !conflicts.is_empty() {
                        if style::button(ui, "Resolve...").clicked() {
                            act = Action::SpawnAndClose(vec!["resolve".into(), root_s.clone()]);
                        }
                    } else if state != State::Running && op != git::Operation::None {
                        // everything resolved: finish the operation
                        if op == git::Operation::Merge {
                            if !self.follow_ups.iter().any(|f| f.label == "Commit...") && style::button(ui, "Commit...").clicked() {
                                act = Action::SpawnAndClose(vec!["commit".into(), root_s.clone()]);
                            }
                        } else if let Some(a) = op.continue_args() {
                            let label = format!("Continue {}", op.label());
                            if style::button(ui, &label).clicked() {
                                act = Action::Replace(Box::new(Progress::new(self.root.clone(), &label, vec![a])));
                            }
                        }
                    }
                    if state != State::Running && op != git::Operation::None && style::button(ui, &format!("Abort {}...", op.label())).clicked() {
                        self.confirm_abort = true;
                    }
                    if self.is_repo && !matches!(state, State::Running) && style::button(ui, "Show Log").clicked() {
                        act = Action::Spawn(vec!["log".into(), self.root.to_string_lossy().to_string()]);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if state == State::Running {
                            if style::button(ui, "Abort").clicked() {
                                let mut s = self.shared.lock().unwrap();
                                s.abort = true;
                                if let Some(c) = s.child.as_mut() {
                                    let _ = c.kill();
                                }
                            }
                            ui.add_enabled(false, egui::Button::new("Close").min_size(style::button_size(ui)));
                        } else if style::default_button(ui, "Close").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            super::set_exit_code(if state == State::Success { 0 } else { 1 });
                            act = Action::Close;
                        }
                        let txt = match &state {
                            State::Running => format!("Running... {:.0} s", self.started.elapsed().as_secs_f32()),
                            State::Success => "Done".into(),
                            State::Failed(c) => format!("Failed (exit code {c})"),
                            State::Aborted => "Aborted".into(),
                        };
                        ui.label(txt);
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(style::list_frame().inner_margin(egui::Margin::same(6.0)))
            .show_inside(ui, |ui| {
                egui::ScrollArea::both().auto_shrink([false, false]).stick_to_bottom(self.scroll_to_bottom).show(ui, |ui| {
                    for (k, l) in &lines {
                        let t = RichText::new(if l.is_empty() { " " } else { l }).monospace();
                        let t = match k {
                            Kind::Cmd => t.color(Color32::from_rgb(0, 0, 200)).strong(),
                            Kind::Out => t.color(Color32::BLACK),
                            Kind::Err => t.color(Color32::from_rgb(90, 90, 90)),
                            Kind::Ok => t.color(crate::style::TEXT_SUCCESS).strong(),
                            Kind::Fail => t.color(crate::style::TEXT_ERROR).strong(),
                        };
                        ui.add(egui::Label::new(t).extend());
                    }
                });
            });
        act
    }
}

/// Thin rounded progress bar. While running it is indeterminate: a segment
/// glides back and forth (eased, never jumping). When the command finishes the
/// bar fills in the result colour. With Reduce Motion it stays still.
fn progress_bar(ui: &mut egui::Ui, running: bool, t: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, crate::style::BORDER_CONTROL);
    let done = ui.ctx().animate_bool_with_time(ui.id().with("pb_done"), !running, crate::style::anim(0.25));
    if running && !crate::style::a11y().reduce_motion {
        ui.ctx().request_repaint();
        let w = rect.width() * 0.3;
        // smooth ping-pong: cosine ease, 1.6 s per sweep
        let phase = 0.5 - 0.5 * (t * std::f32::consts::PI / 1.6).cos();
        let x = rect.left() + (rect.width() - w) * phase;
        p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(w, rect.height())), 3.0, color);
    } else if running {
        p.rect_filled(rect, 3.0, color.gamma_multiply(0.35));
    } else {
        let w = rect.width() * done.max(0.3);
        p.rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(w, rect.height())), 3.0, color);
    }
}
