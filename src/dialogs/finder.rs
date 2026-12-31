//! Finder integration.
//!
//! 1. Finder Sync extension (Swift, Contents/PlugIns/TerrapinFinderSync.appex):
//!    overlay badges and a top-level context menu, like TortoiseGit in Explorer.
//!    It talks to the status agent below.
//! 2. Status agent (Rust, `terrapingit agent`), kept running by a LaunchAgent.
//! 3. Fallback: Automator "Quick Actions" in ~/Library/Services, for builds
//!    without the Swift extension.

use anyhow::{Context, Result};
use std::path::PathBuf;

const ACTIONS: &[(&str, &str)] = &[
    ("Git Sync…", "sync"),
    ("Git Commit…", "commit"),
    ("Git Show Log", "log"),
    ("Git Diff", "diff"),
    ("Git Diff with Previous Version", "prevdiff"),
    ("Git Blame", "blame"),
    ("Git Repo-browser", "repobrowser"),
    ("Git Check for Modifications", "repostatus"),
    ("Git Pull…", "pull"),
    ("Git Fetch…", "fetch"),
    ("Git Push…", "push"),
    ("Git Switch-Checkout…", "switch"),
    ("Git Create Branch…", "branch"),
    ("Git Merge…", "merge"),
    ("Git Add…", "add"),
    ("Git Revert…", "revert"),
    ("Git Edit Conflicts", "conflicteditor"),
    ("Git Resolve…", "resolve"),
    ("Git Export…", "export"),
    ("Git Create Patch…", "createpatch"),
    ("Git Apply Patch…", "applypatch"),
    ("Git Clone…", "clone"),
    ("Git Create Repository Here…", "init"),
    ("Git Menu (TerrapinGit)", "menu"),
];

fn services_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join("Library/Services")
}

fn fake_uuid(seed: &str) -> String {
    // deterministic, uuid-shaped identifier (Automator only needs uniqueness)
    let mut h: u128 = 0xcbf29ce484222325;
    for b in seed.bytes() {
        h ^= b as u128;
        h = h.wrapping_mul(0x100000001b3_0000_0000_01b3);
    }
    let s = format!("{:032X}", h);
    format!("{}-{}-{}-{}-{}", &s[0..8], &s[8..12], &s[12..16], &s[16..20], &s[20..32])
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn info_plist(name: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>NSServices</key>
	<array>
		<dict>
			<key>NSBackgroundColorName</key>
			<string>background</string>
			<key>NSIconName</key>
			<string>NSActionTemplate</string>
			<key>NSMenuItem</key>
			<dict>
				<key>default</key>
				<string>{name}</string>
			</dict>
			<key>NSMessage</key>
			<string>runWorkflowAsService</string>
			<key>NSRequiredContext</key>
			<dict>
				<key>NSApplicationIdentifier</key>
				<string>com.apple.finder</string>
			</dict>
			<key>NSSendFileTypes</key>
			<array>
				<string>public.item</string>
			</array>
		</dict>
	</array>
</dict>
</plist>
"#,
        name = xml_escape(name)
    )
}

fn document_wflow(script: &str, seed: &str) -> String {
    let (u1, u2, u3) = (fake_uuid(&format!("{seed}-in")), fake_uuid(&format!("{seed}-out")), fake_uuid(&format!("{seed}-act")));
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>AMApplicationBuild</key>
	<string>523</string>
	<key>AMApplicationVersion</key>
	<string>2.10</string>
	<key>AMDocumentVersion</key>
	<string>2</string>
	<key>actions</key>
	<array>
		<dict>
			<key>action</key>
			<dict>
				<key>AMAccepts</key>
				<dict>
					<key>Container</key>
					<string>List</string>
					<key>Optional</key>
					<true/>
					<key>Types</key>
					<array>
						<string>com.apple.cocoa.string</string>
					</array>
				</dict>
				<key>AMActionVersion</key>
				<string>2.0.3</string>
				<key>AMApplication</key>
				<array>
					<string>Automator</string>
				</array>
				<key>AMParameterProperties</key>
				<dict>
					<key>COMMAND_STRING</key>
					<dict/>
					<key>CheckedForUserDefaultShell</key>
					<dict/>
					<key>inputMethod</key>
					<dict/>
					<key>shell</key>
					<dict/>
					<key>source</key>
					<dict/>
				</dict>
				<key>AMProvides</key>
				<dict>
					<key>Container</key>
					<string>List</string>
					<key>Types</key>
					<array>
						<string>com.apple.cocoa.string</string>
					</array>
				</dict>
				<key>ActionBundlePath</key>
				<string>/System/Library/Automator/Run Shell Script.action</string>
				<key>ActionName</key>
				<string>Run Shell Script</string>
				<key>ActionParameters</key>
				<dict>
					<key>COMMAND_STRING</key>
					<string>{script}</string>
					<key>CheckedForUserDefaultShell</key>
					<true/>
					<key>inputMethod</key>
					<integer>1</integer>
					<key>shell</key>
					<string>/bin/bash</string>
					<key>source</key>
					<string></string>
				</dict>
				<key>BundleIdentifier</key>
				<string>com.apple.RunShellScript</string>
				<key>CFBundleVersion</key>
				<string>2.0.3</string>
				<key>CanShowSelectedItemsWhenRun</key>
				<false/>
				<key>CanShowWhenRun</key>
				<true/>
				<key>Category</key>
				<array>
					<string>AMCategoryUtilities</string>
				</array>
				<key>Class Name</key>
				<string>RunShellScriptAction</string>
				<key>InputUUID</key>
				<string>{u1}</string>
				<key>Keywords</key>
				<array>
					<string>Shell</string>
					<string>Script</string>
				</array>
				<key>OutputUUID</key>
				<string>{u2}</string>
				<key>UUID</key>
				<string>{u3}</string>
				<key>UnlocalizedApplications</key>
				<array>
					<string>Automator</string>
				</array>
				<key>arguments</key>
				<dict/>
				<key>isViewVisible</key>
				<integer>1</integer>
				<key>location</key>
				<string>309.000000:253.000000</string>
				<key>nibPath</key>
				<string>/System/Library/Automator/Run Shell Script.action/Contents/Resources/Base.lproj/main.nib</string>
			</dict>
			<key>isViewVisible</key>
			<integer>1</integer>
		</dict>
	</array>
	<key>connectors</key>
	<dict/>
	<key>workflowMetaData</key>
	<dict>
		<key>applicationBundleID</key>
		<string>com.apple.finder</string>
		<key>applicationBundleIDsByPath</key>
		<dict>
			<key>/System/Library/CoreServices/Finder.app</key>
			<string>com.apple.finder</string>
		</dict>
		<key>applicationPath</key>
		<string>/System/Library/CoreServices/Finder.app</string>
		<key>applicationPathsByPath</key>
		<dict>
			<key>/System/Library/CoreServices/Finder.app</key>
			<string>/System/Library/CoreServices/Finder.app</string>
		</dict>
		<key>inputTypeIdentifier</key>
		<string>com.apple.Automator.fileSystemObject</string>
		<key>outputTypeIdentifier</key>
		<string>com.apple.Automator.nothing</string>
		<key>presentationMode</key>
		<integer>15</integer>
		<key>processesInput</key>
		<false/>
		<key>serviceApplicationBundleID</key>
		<string>com.apple.finder</string>
		<key>serviceApplicationPath</key>
		<string>/System/Library/CoreServices/Finder.app</string>
		<key>serviceInputTypeIdentifier</key>
		<string>com.apple.Automator.fileSystemObject</string>
		<key>serviceOutputTypeIdentifier</key>
		<string>com.apple.Automator.nothing</string>
		<key>serviceProcessesInput</key>
		<false/>
		<key>systemImageName</key>
		<string>NSActionTemplate</string>
		<key>useAutomaticInputType</key>
		<false/>
		<key>workflowTypeIdentifier</key>
		<string>com.apple.Automator.servicesMenu</string>
	</dict>
</dict>
</plist>
"#,
        script = xml_escape(script)
    )
}

pub const EXTENSION_ID: &str = "com.terrapingit.app.FinderSync";
const AGENT_LABEL: &str = "com.terrapingit.agent";

fn appex_path() -> Option<PathBuf> {
    let p = crate::app_bundle()?.join("Contents/PlugIns/TerrapinFinderSync.appex");
    p.exists().then_some(p)
}

pub fn extension_bundled() -> bool {
    appex_path().is_some()
}

/// Whether macOS has the Finder extension enabled ("+" in `pluginkit -m` output).
pub fn extension_enabled() -> bool {
    std::process::Command::new("/usr/bin/pluginkit")
        .args(["-m", "-i", EXTENSION_ID])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim_start().starts_with('+'))
        .unwrap_or(false)
}

pub fn open_extension_settings() {
    // macOS 13+: Login Items & Extensions; older: Extensions pane
    let ok = std::process::Command::new("/usr/bin/open").arg("x-apple.systempreferences:com.apple.LoginItems-Settings.extension").status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        let _ = std::process::Command::new("/usr/bin/open").arg("x-apple.systempreferences:com.apple.preferences.extensions").status();
    }
}

fn uid() -> String {
    std::process::Command::new("/usr/bin/id").arg("-u").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_else(|_| "501".into())
}

fn agent_plist_path() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join(format!("Library/LaunchAgents/{AGENT_LABEL}.plist"))
}

fn install_agent(uninstall: bool) -> Result<String> {
    let plist = agent_plist_path();
    let domain = format!("gui/{}", uid());
    let _ = std::process::Command::new("/bin/launchctl").args(["bootout", &format!("{domain}/{AGENT_LABEL}")]).output();
    if uninstall {
        let _ = std::fs::remove_file(&plist);
        return Ok("Status agent removed.".into());
    }
    let exe = std::fs::canonicalize(std::env::current_exe()?)?;
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{AGENT_LABEL}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{}</string>
		<string>agent</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>KeepAlive</key>
	<true/>
	<key>ProcessType</key>
	<string>Interactive</string>
	<key>LimitLoadToSessionType</key>
	<string>Aqua</string>
	<key>StandardErrorPath</key>
	<string>/tmp/terrapingit-agent.log</string>
</dict>
</plist>
"#,
        xml_escape(&exe.to_string_lossy())
    );
    if let Some(d) = plist.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(&plist, content)?;
    let out = std::process::Command::new("/bin/launchctl").args(["bootstrap", &domain]).arg(&plist).output()?;
    if !out.status.success() {
        // already loaded or older macOS: fall back to the legacy command
        let _ = std::process::Command::new("/bin/launchctl").args(["load", "-w"]).arg(&plist).output();
    }
    Ok(format!("Status agent installed ({}).", plist.display()))
}

fn install_extension(uninstall: bool) -> Result<String> {
    let Some(appex) = appex_path() else {
        return Ok("Finder Sync extension not bundled (build with build-macos.sh to include it).".into());
    };
    if uninstall {
        let _ = std::process::Command::new("/usr/bin/pluginkit").args(["-e", "ignore", "-i", EXTENSION_ID]).output();
        let _ = std::process::Command::new("/usr/bin/pluginkit").arg("-r").arg(&appex).output();
        return Ok("Finder extension disabled.".into());
    }
    let _ = std::process::Command::new("/usr/bin/pluginkit").arg("-a").arg(&appex).output();
    let _ = std::process::Command::new("/usr/bin/pluginkit").args(["-e", "use", "-i", EXTENSION_ID]).output();
    Ok(if extension_enabled() {
        "Finder extension enabled (status icons + context menu). Relaunch Finder if icons do not appear yet.".into()
    } else {
        "Finder extension registered. Turn it on in System Settings › General › Login Items & Extensions › Extensions (Finder / Added extensions).".into()
    })
}

/// Set up (or remove) Finder integration. Returns a human-readable summary.
pub fn install(uninstall: bool, quick_actions: bool) -> Result<String> {
    let mut msgs = vec![];
    if cfg!(target_os = "macos") {
        msgs.push(install_agent(uninstall)?);
        msgs.push(install_extension(uninstall)?);
    }
    // Quick Actions: on request, or automatically when the Swift extension is missing.
    if uninstall || quick_actions || !extension_bundled() {
        msgs.push(install_quick_actions(uninstall)?);
    }
    Ok(msgs.join("\n"))
}

/// Install (or remove) the Automator Quick Actions.
pub fn install_quick_actions(uninstall: bool) -> Result<String> {
    let dir = services_dir();
    let mut n = 0;
    if uninstall {
        for (name, _) in ACTIONS {
            let p = dir.join(format!("{name}.workflow"));
            if p.exists() {
                std::fs::remove_dir_all(&p).with_context(|| format!("removing {}", p.display()))?;
                n += 1;
            }
        }
        refresh_services();
        return Ok(format!("Removed {n} Finder Quick Actions from {}.", dir.display()));
    }
    let exe = std::env::current_exe().context("cannot determine the TerrapinGit executable path")?;
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
    for (name, cmd) in ACTIONS {
        let wf = dir.join(format!("{name}.workflow")).join("Contents");
        std::fs::create_dir_all(&wf).with_context(|| format!("creating {}", wf.display()))?;
        let script = format!(
            "# Installed by TerrapinGit\nAPP=\"{}\"\nif [ ! -x \"$APP\" ]; then osascript -e 'display alert \"TerrapinGit was moved or removed. Reinstall the Finder integration from TerrapinGit Settings.\"'; exit 1; fi\n\"$APP\" {} \"$@\" >/dev/null 2>&1 &\n",
            exe.to_string_lossy().replace('"', "\\\""),
            cmd
        );
        std::fs::write(wf.join("Info.plist"), info_plist(name))?;
        std::fs::write(wf.join("document.wflow"), document_wflow(&script, name))?;
        n += 1;
    }
    refresh_services();
    Ok(format!(
        "Installed {n} Quick Actions in {}.\nRight-click a file or folder in Finder and open the Quick Actions submenu (or the Services submenu) to use them.",
        dir.display()
    ))
}

fn refresh_services() {
    let _ = std::process::Command::new("/System/Library/CoreServices/pbs").arg("-update").output();
}
