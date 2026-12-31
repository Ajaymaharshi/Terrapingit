<p align="center">
  <img src="assets/icon.png" alt="TerrapinGit icon" width="128" height="128">
</p>

<h1 align="center">TerrapinGit</h1>

<p align="center">
  A TortoiseGit-style Git client for macOS on Apple Silicon, written in Rust and Swift.
</p>

<p align="center">
  <a href="https://terrapingit.in/">Website</a> ·
  <a href="https://github.com/Ajaymaharshi/Terrapingit">Source</a>
</p>

<p align="center">
  <img src="screenshots/log.png" alt="Show log dialog with commit graph, ref labels, commit details and changed files" width="880">
</p>

TerrapinGit brings TortoiseGit's dialogs to the Mac: the same layouts, field names, status colours, log graph and "Git Command Progress" window, adjusted to look and behave like a native macOS app. It adds overlay icons and a context menu to Finder, and accepts the same commands as `TortoiseGitProc.exe` from the terminal.

If you have used TortoiseGit or TortoiseSVN on Windows, you already know how to use it. The [TortoiseGit manual](https://tortoisegit.org/docs/tortoisegit/) applies, and the Help buttons open it.

## Contents

- [Screenshots](#screenshots)
- [Requirements](#requirements)
- [Build and install](#build-and-install)
- [Usage](#usage)
- [Commands](#commands)
- [Conflicts](#conflicts)
- [Architecture](#architecture)
- [Development](#development)
- [Known limitations](#known-limitations)

## Screenshots

| Commit | Diff |
|---|---|
| ![Commit dialog with a checkable file list and lines added and removed](screenshots/commit.png) | ![Side-by-side diff with inline word highlights](screenshots/diff.png) |
| **Edit conflicts** | **Blame** |
| ![Conflict editor showing theirs, mine and merged panes](screenshots/conflicts.png) | ![Blame view with revision, author and date per line](screenshots/blame.png) |
| **Launcher** (Dock / Launchpad) | **Repo-browser** |
| ![Launcher listing TortoiseGit commands for a chosen folder](screenshots/menu.png) | ![Repository browser with folder tree and file contents](screenshots/repobrowser.png) |

More in [`screenshots/`](https://github.com/Ajaymaharshi/Terrapingit/tree/main/screenshots): pull, push, clone, check for modifications, export, statistics, settings and the progress window.

## Requirements

- macOS 11 or later on Apple Silicon (`--universal` also builds for Intel)
- [Rust](https://rustup.rs)
- Xcode Command Line Tools, for `swiftc` and `git`: `xcode-select --install`

Full Xcode is not needed.

## Build and install

```bash
git clone https://github.com/Ajaymaharshi/Terrapingit.git
cd Terrapingit
./build-macos.sh --install
```

The script:

1. builds the Rust app and the two Swift components for arm64,
2. assembles and code-signs `dist/TerrapinGit.app` (ad-hoc by default) and creates `dist/TerrapinGit.dmg`,
3. with `--install`: copies the app to `/Applications`, starts the status agent as a LaunchAgent, registers the Finder extension and links `terrapingit` into `/usr/local/bin`.

| Option | Effect |
|---|---|
| *(none)* | Build `dist/TerrapinGit.app` and `dist/TerrapinGit.dmg` only |
| `--install` | Also install and set up Finder integration |
| `--universal` | Build arm64 and x86_64 binaries |
| `--no-swift` | Rust-only build; Finder integration uses Automator Quick Actions instead of the extension |

To sign with an Apple Developer certificate:

```bash
SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" ./build-macos.sh --install
```

If the Finder extension does not turn on by itself, enable **TerrapinGit** in System Settings › General › Login Items & Extensions › Extensions, then run `killall Finder`.

## Usage

### Finder

Files and folders inside a working tree get overlay icons: green check, red `!`, blue `+`, grey `?` and so on. Right-click shows **Git Sync…**, **Git Commit -> "branch"…** and a **TerrapinGit ▸** submenu with the remaining commands. Outside a repository the menu offers **Git Clone…** and **Git Create repository here…**.

A TerrapinGit button can be added to the Finder toolbar via View › Customize Toolbar. Settings › Finder Integration shows whether the extension and the agent are running.

### Dock and Launchpad

Opening the app shows a launcher that mirrors TortoiseGit's context menu. Pick or drop a folder, then choose a command.

### Terminal

Both TerrapinGit and `TortoiseGitProc` syntax are accepted:

```bash
terrapingit commit ~/src/project
terrapingit log ~/src/project/README.md --all
terrapingit diff ~/src/project/src/main.rs --rev1 HEAD~3
terrapingit /command:pull /path:"/Users/me/src/project"
terrapingit exec ~/src/project -- gc --aggressive   # any git command, shown in the progress window
terrapingit help
```

### Credentials

Git and SSH prompts (username, password, token, passphrase, host-key confirmation) appear in a TerrapinGit prompt window, as with TortoiseGit's askpass. To have macOS remember them, choose **osxkeychain** in Settings › Git › Credential. SSH uses your OpenSSH keys in `~/.ssh` and the ssh-agent.

## Commands

| TortoiseGit | Command | Notes |
|---|---|---|
| Git Commit | `commit` | Checkable file list, lines added/removed, Amend, set author/date, Signed-off-by, recent messages, new branch, Commit / Commit & Push |
| Show log | `log` | Graph, colour ref labels, text and date filters, All Branches / First parent; right-click for compare, reset, revert, cherry-pick, merge, branch/tag here, export, create patch |
| Diff | `diff` | Side by side with word highlights, F7 / Shift+F7 navigation, ignore whitespace; optional external tool (FileMerge, VS Code, Beyond Compare, Kaleidoscope, Meld) |
| Unified diff | `udiff` | Working tree, file, commit or two revisions; copy or save as patch |
| Diff with previous version | `prevdiff` | A file's last change, side by side |
| Check for modifications | `repostatus` | Same context menu as the commit list |
| Clone | `clone` | URL history, depth, recursive, bare, no checkout, branch, origin name, LFS |
| Pull / Fetch / Push | `pull` `fetch` `push` | Remote or arbitrary URL, squash, no-ff, ff-only, rebase, autostash, prune, tags, force with lease, set upstream |
| Sync | `sync` | Pull/Fetch/Push menus, outgoing and incoming commits |
| Switch, Branch, Tag, Merge | `switch` `branch` `tag` `merge` | HEAD / branch / tag / commit picker |
| Blame | `blame` | Coloured by age, grouped by commit; blame previous revision, find (F3), detect moved lines |
| Repo-browser | `repobrowser` | Any branch, tag or commit; open, save as, blame, log, export folder |
| Export | `export` | zip, tar.gz or tar of any revision or subfolder |
| Create / Apply patch | `createpatch` `applypatch` | Clean-apply check, preview, 3-way merge, `.rej` files, `git am` for mailbox patches |
| Statistics | `statistics` | Totals, commits by author, commits by week |
| Edit conflicts | `conflicteditor` | Theirs / Mine / Merged, use either side or both, use base, edit by hand, Save and Mark as Resolved |
| Resolve using theirs / mine | `resolvetheirs` `resolvemine` | Takes one whole side |
| Add, Revert, Resolve, Delete, Rename, Ignore, Clean up | `add` `revert` `resolve` `remove` `rename` `ignore` `cleanup` | Resolve warns if conflict markers remain |
| Stash | `stashsave` `stashpop` `stashapply` | |
| Submodule update | `subupdate` | `git submodule update --init --recursive` |
| Create repository | `init` | Bare option, initial branch |
| Settings | `settings` | General, Colors, Finder Integration, Git, Remotes, Credential helper, Diff Viewer, Advanced |
| About | `about` | |

<details markdown="1">
<summary>TortoiseSVN equivalents</summary>

| TortoiseSVN | TerrapinGit |
|---|---|
| Checkout · Update · Commit | Clone · Pull (or Sync) · Commit |
| Diff · Diff with previous version · Unified diff | `diff` · `prevdiff` · `udiff` |
| Show log · Revision graph · Statistics | Show log (with graph) · Statistics |
| Repo-browser · Blame · Check for modifications | Same |
| Edit conflicts · Resolved · Resolve using theirs/mine | Same |
| Update to revision · Switch · Branch/tag · Merge | Switch to a commit · Switch · Create Branch / Tag · Merge |
| Export · Create patch · Apply patch | Same |
| Shelve / Unshelve | Stash Save / Pop / List |
| Relocate | Settings › Remote (change a remote's URL) |
| Externals | Submodule Update |
| Lock, Properties, Changelists | No Git equivalent; not included |

</details>

## Conflicts

- When a pull, merge, rebase, cherry-pick, revert or stash pop stops on conflicts, the progress window lists the conflicted files with **Resolve…** and **Abort** buttons.
- Conflicted files are shown in red with a yellow `!` badge. Double-click one, or right-click › **Edit conflicts**, to open the conflict editor.
- "Mine" always means your side. Git swaps *ours* and *theirs* during a rebase; TerrapinGit swaps them back, as TortoiseGit does.
- Commit is blocked while conflicts remain. After the last one is resolved, you are offered **Commit…** or **Continue Rebase / Cherry-pick / Revert**.

## Architecture

```
TerrapinGit.app/Contents/
├── MacOS/TerrapinGit          Swift launcher: app entry point, terrapingit:// URLs,
│                              folders dropped on the Dock icon; then execs the Rust app
├── MacOS/terrapingit-core     Rust: every dialog, all git work, and the status agent
└── PlugIns/TerrapinFinderSync.appex
                               Swift Finder Sync extension: overlay icons, context menu
```

macOS exposes Finder extensions and Apple-event handling only through Swift and Objective-C, so those two parts are Swift. Everything else is Rust, with the UI built on [egui](https://github.com/emilk/egui).

The Finder extension runs in Apple's App Sandbox and cannot run git or read repositories. It queries a Rust **status agent** instead, which listens only on `127.0.0.1:47823` and handles one JSON line per request:

| Request | Response | Used for |
|---|---|---|
| `{"op":"status","paths":[…]}` | `normal`, `modified`, `added`, `deleted`, `renamed`, `conflicted`, `unversioned` or `ignored` per path | Overlay badges; folders roll up their contents |
| `{"op":"info","paths":[p]}` | Repository root and branch | Building the context menu |
| `{"op":"run","cmd":"commit","paths":[…]}` | Opens the dialog | Menu clicks |

The agent caches `git status` per repository for 1.5 s, locates repositories by looking for `.git`, and only opens dialogs from a fixed allow-list (it refuses `exec`). If the agent is not running, the extension starts it via `terrapingit://agent`, and menu clicks fall back to `terrapingit://run?…`.

## Development

```
src/main.rs           command-line parsing (TortoiseGitProc syntax), window setup
src/agent.rs          status agent for the Finder extension
src/git.rs            git CLI wrapper: status, log, refs, numstat, config
src/style.rs          theme, group boxes, status badges, ref labels
src/filelist.rs       checkable file list and its context menu
src/dialogs/          one module per dialog family
swift/Launcher/       Swift app entry point
swift/FinderSync/     Swift Finder Sync extension
macos/                Info.plists and the extension's sandbox entitlements
build-macos.sh        build, assemble, sign, package and install
```

```bash
cargo test
```

Runs eight tests covering argument parsing, a real commit from a scratch repository, the agent's badge logic, conflict marker parsing and resolution of real merge, rebase and modify/delete conflicts, plus blame, repository listing, create/apply patch, export and unified diff.

The UI also builds on Linux for development. Finder integration and the app bundle are macOS only.

## Known limitations

- macOS allows one Finder Sync extension per folder. Where Dropbox, OneDrive, Google Drive or similar already badge a folder, Finder shows their icons instead.
- Finder Sync extensions cannot add custom columns, so there is no equivalent of TortoiseGit's Explorer status columns.
- An ad-hoc signed build runs on the Mac that built it. Distributing it to others requires a Developer ID certificate and notarization.
- Not yet implemented: Rebase dialog, Bisect, Submodule add/sync dialogs, Reflog view, SVN bridge.
- PuTTY options are omitted; macOS uses OpenSSH.

## Acknowledgements

- Dialog design follows [TortoiseGit](https://tortoisegit.org/).
- Bundled font: [Figtree](https://github.com/erikdkennedy/figtree), SIL Open Font License (`assets/fonts/figtree.LICENSE.txt`). The system font is used on macOS.

TerrapinGit is an independent project and is not affiliated with the TortoiseGit team.
