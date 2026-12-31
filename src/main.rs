//! TerrapinGit — a TortoiseGit-style Git client for macOS (Apple Silicon).
//!
//! Like TortoiseGitProc.exe, the binary is driven by a command plus paths:
//!
//!   terrapingit commit ~/src/project
//!   terrapingit log ~/src/project/README.md
//!   terrapingit /command:pull /path:"/Users/me/src/project"
//!
//! With no command it shows the TortoiseGit context menu as a launcher window.

mod agent;
mod dialogs;
mod filelist;
mod git;
mod settings;
mod style;

use dialogs::{Action, Dialog};
use std::collections::HashMap;
use std::path::PathBuf;

pub const APP_NAME: &str = "TerrapinGit";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const HELP_URL: &str = "https://tortoisegit.org/docs/tortoisegit/";

#[derive(Clone, Debug, Default)]
pub struct Cmd {
    pub name: String,
    pub paths: Vec<PathBuf>,
    pub opts: HashMap<String, String>,
    pub rest: Vec<String>,
}

impl Cmd {
    pub fn opt(&self, k: &str) -> Option<&str> {
        self.opts.get(k).map(|s| s.as_str())
    }
    pub fn path(&self) -> PathBuf {
        self.paths.first().cloned().unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
    }
}

/// Accepts both `cmd [--opt value] paths...` and TortoiseGitProc's
/// `/command:name /path:"a*b" /opt:value` syntax.
pub fn parse_args(args: &[String]) -> Cmd {
    let mut c = Cmd::default();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            c.rest = args[i + 1..].to_vec();
            break;
        } else if let Some(v) = a.strip_prefix("/command:") {
            c.name = v.to_lowercase();
        } else if let Some(v) = a.strip_prefix("/path:") {
            c.paths.extend(v.trim_matches('"').split('*').filter(|s| !s.is_empty()).map(PathBuf::from));
        } else if a.starts_with('/') && a[1..].contains(':') && !PathBuf::from(a).exists() {
            let (k, v) = a[1..].split_once(':').unwrap();
            c.opts.insert(k.to_lowercase(), v.trim_matches('"').to_string());
        } else if let Some(k) = a.strip_prefix("--") {
            if let Some((k, v)) = k.split_once('=') {
                c.opts.insert(k.into(), v.into());
            } else if i + 1 < args.len() && !args[i + 1].starts_with("--") {
                c.opts.insert(k.into(), args[i + 1].clone());
                i += 1;
            } else {
                c.opts.insert(k.into(), "1".into());
            }
        } else if c.name.is_empty() && !a.contains('/') && !PathBuf::from(a).exists() {
            c.name = a.to_lowercase();
        } else {
            c.paths.push(PathBuf::from(a));
        }
        i += 1;
    }
    if c.name.is_empty() {
        c.name = "menu".into();
    }
    c
}

struct App {
    dialog: Box<dyn Dialog>,
    first_frame: bool,
    grows: u32,
}

impl App {
    /// Grow the window if a dialog reported content that did not fit.
    fn apply_grow(&mut self, ctx: &egui::Context) {
        let req: Option<egui::Vec2> = ctx.data_mut(|d| d.remove_temp(egui::Id::new(dialogs::GROW_ID)));
        let Some(extra) = req else { return };
        if self.grows >= 8 {
            return; // content keeps changing; scrolling takes over
        }
        let (inner, monitor) = ctx.input(|i| (i.viewport().inner_rect, i.viewport().monitor_size));
        let Some(inner) = inner else { return };
        let max = monitor.map(|m| m - egui::vec2(40.0, 80.0)).unwrap_or(egui::vec2(1800.0, 1100.0));
        let want = (inner.size() + extra + egui::vec2(8.0, 8.0)).min(max);
        if want.x > inner.width() + 0.5 || want.y > inner.height() + 0.5 {
            self.grows += 1;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(want));
            ctx.request_repaint();
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.first_frame {
            self.first_frame = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        let mut action = Action::None;
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(style::DIALOG_BG).inner_margin(egui::Margin::same(10.0)))
            .show(ctx, |ui| {
                action = self.dialog.ui(ui);
            });
        if matches!(action, Action::None) && self.dialog.esc_closes() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = Action::Close;
        }
        self.apply_grow(ctx);
        match action {
            Action::None => {}
            Action::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Action::Replace(d) => {
                self.dialog = d;
                self.grows = 0;
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.dialog.title()));
                let [w, h] = self.dialog.size();
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
            }
            Action::Spawn(args) => {
                spawn_self(&args);
            }
            Action::SpawnAndClose(args) => {
                spawn_self(&args);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

/// Open another TerrapinGit window (TortoiseGit launches a new process per dialog too).
pub fn spawn_self(args: &[String]) {
    launch_gui(args);
}

/// The enclosing TerrapinGit.app, if this binary runs from inside the bundle.
pub fn app_bundle() -> Option<PathBuf> {
    let exe = std::fs::canonicalize(std::env::current_exe().ok()?).ok()?;
    let bundle = exe.parent()?.parent()?.parent()?.to_path_buf(); // .app/Contents/MacOS/terrapingit-core
    (bundle.extension().map(|e| e == "app").unwrap_or(false)).then_some(bundle)
}

/// Start a dialog process. Inside the .app on macOS this goes through
/// LaunchServices (`open -n -a`), so the new window is activated and comes to
/// the front even when started from the background agent or Finder.
pub fn launch_gui(args: &[String]) {
    if cfg!(target_os = "macos") {
        if let Some(bundle) = app_bundle() {
            let _ = std::process::Command::new("/usr/bin/open").arg("-n").arg("-a").arg(&bundle).arg("--args").args(args).spawn();
            return;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).args(args).spawn();
    }
}

/// Apps started from Finder or the Dock get a minimal PATH; add the usual
/// Homebrew / MacPorts locations so git can find ssh, gpg, git-lfs, etc.
fn fix_path() {
    if cfg!(target_os = "macos") {
        let cur = std::env::var("PATH").unwrap_or_default();
        let mut parts: Vec<String> = cur.split(':').filter(|s| !s.is_empty()).map(String::from).collect();
        for extra in ["/opt/homebrew/bin", "/opt/homebrew/sbin", "/usr/local/bin", "/opt/local/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin"] {
            if !parts.iter().any(|p| p == extra) {
                parts.push(extra.to_string());
            }
        }
        // SAFETY: called at startup before any other threads exist
        unsafe { std::env::set_var("PATH", parts.join(":")) };
    }
}

fn main() {
    fix_path();
    let argv: Vec<String> = std::env::args().skip(1).collect();

    // git / ssh call us back as GIT_ASKPASS / SSH_ASKPASS with the prompt as the only argument.
    let askpass = std::env::var("TERRAPIN_ASKPASS").is_ok() && argv.len() <= 1 && !argv.first().map(|a| a == "askpass").unwrap_or(false);
    let cmd = if askpass {
        Cmd { name: "askpass".into(), rest: argv.clone(), ..Default::default() }
    } else {
        parse_args(&argv)
    };

    if cmd.name == "help" || cmd.opts.contains_key("help") {
        print_usage();
        return;
    }
    if cmd.name == "agent" {
        if let Err(e) = agent::run() {
            eprintln!("agent error: {e:#}");
            std::process::exit(1);
        }
        return;
    }
    if cmd.name == "reveal" {
        let _ = std::process::Command::new("open").arg(cmd.path()).spawn();
        return;
    }
    if cmd.name == "install-finder" {
        match dialogs::finder::install(cmd.opts.contains_key("uninstall"), cmd.opts.contains_key("quick-actions")) {
            Ok(msg) => println!("{msg}"),
            Err(e) => {
                eprintln!("error: {e:#}");
                std::process::exit(1);
            }
        }
        return;
    }

    let settings = settings::Settings::load();
    let dialog = dialogs::make(&cmd);
    let [w, h] = dialog.size();
    let [mw, mh] = dialog.min_size();
    let title = dialog.title();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(&title)
            .with_inner_size([w, h])
            .with_min_inner_size([mw, mh])
            .with_resizable(dialog.resizable())
            .with_app_id("com.terrapingit.app"),
        centered: true,
        ..Default::default()
    };
    let font_size = settings.font_size;
    let r = eframe::run_native(
        &title,
        options,
        Box::new(move |cc| {
            style::apply(&cc.egui_ctx, font_size);
            Ok(Box::new(App { dialog, first_frame: true, grows: 0 }))
        }),
    );
    if let Err(e) = r {
        eprintln!("{APP_NAME}: {e}");
    }
    std::process::exit(dialogs::exit_code());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_tortoisegitproc_syntax() {
        let c = parse_args(&["/command:commit".into(), "/path:/tmp/a*/tmp/b".into(), "/logmsg:hello".into()]);
        assert_eq!(c.name, "commit");
        assert_eq!(c.paths, vec![PathBuf::from("/tmp/a"), PathBuf::from("/tmp/b")]);
        assert_eq!(c.opt("logmsg"), Some("hello"));
        let c = parse_args(&["diff".into(), "/tmp/x.rs".into(), "--rev1".into(), "abc".into()]);
        assert_eq!(c.name, "diff");
        assert_eq!(c.opt("rev1"), Some("abc"));
        let c = parse_args(&["exec".into(), "/tmp".into(), "--".into(), "status".into(), "-s".into()]);
        assert_eq!(c.rest, vec!["status".to_string(), "-s".to_string()]);
        assert_eq!(parse_args(&[]).name, "menu");
    }
}

fn print_usage() {
    println!(
        "{APP_NAME} {VERSION} - TortoiseGit-style Git client for macOS

usage: terrapingit <command> [options] [paths...]
       terrapingit /command:<command> /path:\"<path>*<path>\"

commands:
  menu            launcher with the TortoiseGit context-menu commands (default)
  commit          Git Commit dialog            log        Show Log
  diff            Diff with base (TerrapinMerge)  repostatus Check for modifications
  clone           Git Clone                    init        Create repository here
  pull / fetch / push / sync                   add / revert / resolve
  conflicteditor  Edit Conflicts (Theirs / Mine / Merged)
  blame           Blame viewer [--rev <rev>]   repobrowser  Repository browser [--rev <rev>]
  prevdiff        Diff with previous version   udiff        Unified diff [--commit <rev>] [--rev1 a --rev2 b]
  export          Export a revision as zip/tar  statistics   commit statistics [--all]
  createpatch / applypatch [--patchfile <f>]   subupdate    git submodule update --init --recursive
  diff <file1> <file2>                         compare two files
  resolvemine / resolvetheirs   resolve a conflict by taking one whole side
  branch          Create Branch                switch      Switch/Checkout
  tag             Create Tag                   merge       Merge
  stashsave / stashpop / stashapply / stashlist
  remove / rename / ignore / cleanup
  settings / about
  exec <path> -- <git args>   run any git command in the progress window
  install-finder [--uninstall] [--quick-actions]
                  set up Finder integration: status agent (LaunchAgent) and
                  Finder Sync extension; --quick-actions adds Automator actions
  agent           run the status agent used by the Finder extension

diff options: --rev1 <rev> --rev2 <rev>   (default HEAD vs working tree)"
    );
}
