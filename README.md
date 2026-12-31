# TerrapinGit

A TortoiseGit-style Git client for **macOS on Apple Silicon**, written in Rust.

The dialogs follow TortoiseGit for Windows: the same layouts, group boxes, field names, `Check: All None …` links, status colours, log graph and ref labels, OK/Cancel/Help buttons, and the same "Git Command Progress" window. If you know TortoiseGit you already know how to use it, and the [TortoiseGit manual](https://tortoisegit.org/docs/tortoisegit/) applies (the Help buttons open it).

## Build and install (on your Mac)

Requirements: macOS 11+, Apple Silicon, [Rust](https://rustup.rs), and the Xcode Command Line Tools (`xcode-select --install`), which provide `swiftc` and git. Full Xcode is not needed.

```bash
cd terrapingit
./build-macos.sh --install
```

This will:

1. build the Rust app and the two Swift parts for arm64 (`--universal` adds Intel),
2. assemble and code-sign `dist/TerrapinGit.app` (ad-hoc by default) and create `dist/TerrapinGit.dmg`,
3. copy the app to `/Applications`, start the status agent (a LaunchAgent), register and enable the Finder extension, and link `terrapingit` into `/usr/local/bin`.

Without `--install`, it only builds the `.app` and `.dmg`. If macOS doesn't turn the extension on by itself, enable **TerrapinGit** in System Settings › General › Login Items & Extensions › Extensions, then run `killall Finder`.

To sign with your Apple Developer certificate: `SIGN_IDENTITY="Developer ID Application: …" ./build-macos.sh --install`. `--no-swift` builds a Rust-only app that uses Automator Quick Actions instead of the extension.

## How Rust and Swift fit together

```
TerrapinGit.app/Contents/
├── MacOS/TerrapinGit          Swift launcher    – app entry point: terrapingit:// URLs,
│                                                  folders dropped on the Dock icon, then
│                                                  execs the Rust app
├── MacOS/terrapingit-core     Rust              – every dialog, all git work, and the
│                                                  status agent (`terrapingit agent`)
└── PlugIns/TerrapinFinderSync.appex
                               Swift extension   – Finder overlay icons + context menu
```

macOS only exposes Finder extensions and Apple-event handling (URL schemes, Dock drops) through Swift/Objective-C APIs, so those parts are Swift. Everything else is Rust.

The Finder extension must run in Apple's App Sandbox, which stops it from running git or reading your repositories. So it asks the Rust **status agent** instead. The agent is a background process that listens only on `127.0.0.1:47823` and speaks one JSON line per request:

| request | answer | used for |
|---|---|---|
| `{"op":"status","paths":[…]}` | `normal` / `modified` / `added` / `deleted` / `renamed` / `conflicted` / `unversioned` / `ignored` per path | overlay badges (folders roll up their contents, like TortoiseGit) |
| `{"op":"info","paths":[p]}` | repository root and branch | building the context menu ("Git Commit -> main…") |
| `{"op":"run","cmd":"commit","paths":[…]}` | opens the dialog | menu clicks |

The agent caches `git status` per repository for 1.5 s, finds repositories by looking for `.git` (no process per folder), and only opens dialogs from a fixed allow-list (it refuses `exec`). If the agent isn't running, the extension starts it through the `terrapingit://agent` URL, and menu clicks fall back to `terrapingit://run?...`.

## Using it

**From Finder:** files and folders inside working trees get TortoiseGit-style overlay icons (green check, red !, blue +, grey ?, …). Right-click shows **Git Sync…**, **Git Commit -> "branch"…** and a **TerrapinGit ▸** submenu with the rest, as in Explorer. Outside a repository you get **Git Clone…** and **Git Create repository here…**. You can also add a TerrapinGit button to the Finder toolbar (View › Customize Toolbar). Settings › Finder Integration shows whether the extension and agent are running.

**From the Dock / Launchpad:** opens a launcher that reproduces TortoiseGit's context menu. Pick or drop a folder, then click a command.

**From the terminal:** same commands as `TortoiseGitProc.exe`. Both syntaxes work:

```bash
terrapingit commit ~/src/project
terrapingit log ~/src/project/README.md --all
terrapingit diff ~/src/project/src/main.rs --rev1 HEAD~3
terrapingit /command:pull /path:"/Users/me/src/project"
terrapingit exec ~/src/project -- gc --aggressive     # any git command in the progress window
terrapingit help
```

## Dialogs

| TortoiseGit | TerrapinGit command | Notes |
|---|---|---|
| Git Commit | `commit` | checkable file list, Lines added/removed, Amend, Set author/date, Signed-off-by, Recent messages, new branch, **Commit / Commit & Push** split button |
| Show log | `log` | graph, Actions column, colour ref labels, text filter and From/To date range, message pane, changed files, All Branches / First parent, Statistics; right-click a commit: compare with working tree, unified diff, browse repository, switch, branch/tag here, reset soft/mixed/hard, revert, cherry-pick, merge, export, create patch, copy SHA-1; right-click a file: compare, unified diff, blame, open / save this revision, revert to this revision |
| Diff / TortoiseGitMerge | `diff` | side-by-side with inline word highlights, locator bar, next/previous difference (F7 / Shift+F7), ignore whitespace; select two files to compare them with each other; optional external tool (FileMerge, VS Code, Beyond Compare, Kaleidoscope, Meld) |
| Check for modifications | `repostatus` | with the same right-click menu as the commit list |
| Clone | `clone` | URL history, Depth, Recursive, Bare, No Checkout, Branch, Origin name, LFS |
| Pull / Fetch / Push | `pull` `fetch` `push` | Remote / Arbitrary URL, Squash, No FF, FF only, Rebase, AutoStash, Prune, Tags, Force (with lease), Set upstream, all branches/remotes, submodules |
| Sync | `sync` | Pull/Fetch/Push menus, Out/In commits |
| Switch/Checkout, Create Branch, Create Tag, Merge | `switch` `branch` `tag` `merge` | HEAD / Branch / Tag / Commit "Base On" picker |
| Blame (TortoiseBlame) | `blame` | rev / author / date per line, coloured by age, grouped by commit; Blame previous revision, Back, Show changes, find (F3), ignore whitespace, detect moved lines |
| Repo-browser | `repobrowser` | browse any branch, tag or commit: folder tree + contents; Open, Save as, Blame, Show log, Export folder |
| Export | `export` | zip / tar.gz / tar of any revision or subfolder (`git archive`) |
| Create patch / Apply patch | `createpatch` `applypatch` | pick files, save or copy the patch; apply with a clean-apply check, preview, 3-way merge, .rej files, or `git am` for mailbox patches |
| Unified diff (TortoiseUDiff) | `udiff` | coloured unified diff of the working tree, a file, a commit or two revisions; Copy / Save as patch |
| Diff with previous version | `prevdiff` | a file's last change, side by side |
| Statistics | `statistics` | totals, commits by author, commits by week |
| Submodule update | `subupdate` | `git submodule update --init --recursive` (TortoiseSVN's externals) |
| Edit Conflicts (TortoiseMerge) | `conflicteditor` | Theirs / Mine / Merged for every conflict: Use theirs, Use mine, both in either order, Use base, or edit by hand; Next/Previous conflict (F7), Show base, Reload original conflict, **Save and Mark as Resolved**. Binary and modify/delete conflicts get Use mine / Use theirs |
| Resolve conflict using 'theirs' / 'mine' | `resolvetheirs` `resolvemine` | takes one whole side (`git checkout --theirs/--ours` + `git add`, or `git rm` when that side deleted the file) |
| Add, Revert, Resolve, Delete, Rename, Ignore, Clean up | `add` `revert` `resolve` `remove` `rename` `ignore` `cleanup` | Resolve warns when a file still contains conflict markers and offers Abort Merge / Rebase |
| Stash Save / Pop / List | `stashsave` `stashpop` `stashapply` | |
| Create repository here | `init` | bare option, initial branch |
| Settings | `settings` | General, Dialogs 1, Colors, Finder Integration, Git (local/global user info, CRLF), Remote manager, Credential helper, Diff Viewer, Advanced |
| About | `about` | |

Credentials: git and ssh prompts (username, password, token, passphrase, host-key yes/no) appear in a TerrapinGit prompt window, which works the way TortoiseGit's askpass does. To have macOS remember them, pick **osxkeychain** in Settings › Git › Credential.

## TortoiseSVN feature map

| TortoiseSVN | TerrapinGit |
|---|---|
| Checkout · Update · Commit | Clone · Pull (or Sync) · Commit |
| Diff · Diff with previous version · Unified diff · compare two files | `diff` · `prevdiff` · `udiff` · `diff a b` |
| Show log · Revision graph · Statistics | Show log (with graph) · Statistics |
| Repo-browser · Blame · Check for modifications | the same |
| Edit conflicts · Resolved · Resolve using theirs/mine | the same |
| Update to revision · Switch · Branch/tag · Merge | Switch/Checkout to a commit · Switch · Create Branch / Tag · Merge |
| Export · Create patch · Apply patch | the same |
| Rename · Delete (keep local) · Revert · Add · Ignore · Clean up | the same |
| Shelve / Unshelve | Stash Save / Pop / List |
| Relocate | Settings › Remote (change a remote's URL) |
| Externals | Submodule Update |
| Get lock / Release lock, Properties, Changelists | no direct Git equivalent (not included) |

## Conflicts

Conflicts work as in TortoiseSVN / TortoiseGit:

- When a pull, merge, rebase, cherry-pick, revert or stash pop stops on conflicts, the progress window lists the conflicted files (click one to edit it) with **Resolve...** and **Abort Merge/Rebase/...** buttons.
- Conflicted files are red with a yellow "!" badge. Double-click one in any file list, or right-click › **Edit conflicts**, to open the conflict editor. Finder shows **Edit conflicts**, **Resolve conflict using 'theirs' / 'mine'** and **Resolved...** at the top of the menu for a conflicted file.
- "Mine" is always your side. During a rebase git swaps *ours* and *theirs*; TerrapinGit swaps them back, as TortoiseGit does.
- Commit is blocked while conflicts remain. Once the last one is resolved you're offered **Commit...** (merge) or **Continue Rebase / Cherry-pick / Revert**.

## Differences from TortoiseGit on Windows

- macOS allows only one Finder Sync extension per folder. If Dropbox, OneDrive, Google Drive or a similar app already badges a folder, Finder shows that app's icons there.
- Finder Sync extensions can't add custom columns, so there's no equivalent of TortoiseGit's Explorer status columns.
- An ad-hoc signed build works on your own Mac. To give the app to other people you need a Developer ID certificate and notarization.
- Not implemented yet (TortoiseGit extras with no TortoiseSVN counterpart): Rebase dialog, Bisect, Submodule add/sync dialogs, Reflog view, SVN bridge.
- PuTTY options are left out because macOS uses OpenSSH keys from `~/.ssh` and the ssh-agent.
- The dialogs keep TortoiseGit's layouts but look and behave like a Mac app, following Apple's interface guidelines (via the [apple-design skill](https://github.com/emilkowalski/skills)): the system font (SF) with Apple's size-specific tracking, macOS system colours, white push buttons with the blue default button on the right and a round Help button at the bottom left, blue-filled checkboxes and radio buttons, Finder-style striped lists, and controls that react the moment they are pressed. Animations are short and turn off when *Reduce Motion* is on; borders and text get stronger with *Increase Contrast* (System Settings › Accessibility › Display). A font file set in Settings › General replaces the system font. Away from macOS the embedded Figtree font (SIL OFL, `assets/fonts/`) is used instead.

## Project layout

```
src/main.rs              command-line parsing (TortoiseGitProc syntax), window setup
src/agent.rs             status agent for the Finder extension (localhost JSON protocol)
src/git.rs               git CLI wrapper: status, log, refs, numstat, config
src/style.rs             Windows dialog theme, group boxes, status badges, ref labels
src/filelist.rs          checkable file list + context menu (commit/add/revert/status)
src/dialogs/*.rs         one module per dialog family (conflict.rs: Edit Conflicts,
                         blame.rs, browser.rs: Repo-browser, patch.rs: Export / patches /
                         unified diff, stats.rs: Statistics)
swift/Launcher/          Swift app entry point (URL scheme, Dock drops, hands off to Rust)
swift/FinderSync/        Swift Finder Sync extension (badges, menu, agent client)
build-macos.sh           builds Rust + Swift, assembles, signs, makes the .dmg, installs
macos/                   Info.plists and the extension's sandbox entitlements
```

`cargo test` runs eight tests: argument parsing, a real commit from a scratch repository (only the checked files end up in the commit), the agent's badge logic (modified, unversioned, ignored, folder roll-up, refusing disallowed commands), and conflict handling: marker parsing, and a real merge, rebase and modify/delete conflict resolved through the editor's model; plus blame, the repository listing, create/apply patch, export and the unified diff on a scratch repository.

TerrapinGit is an independent project. It is not affiliated with the TortoiseGit team.
