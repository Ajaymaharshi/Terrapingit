// TerrapinGit Finder Sync extension.
//
// Gives Finder what TortoiseGit gives Explorer:
//   * overlay badges (normal / modified / added / conflicted / ...)
//   * a top-level context menu: "Git Sync...", "Git Commit -> <branch>...",
//     and a "TerrapinGit" submenu with the rest of the commands
//
// The extension runs in Apple's App Sandbox, so it does no git work itself:
// it asks the Rust status agent (terrapingit agent, 127.0.0.1) for status and
// asks it to open dialogs.

import Cocoa
import FinderSync

private struct Command {
    let title: String
    let cmd: String
    let symbol: String
}

@objc(FinderSync)
final class FinderSync: FIFinderSync {
    private let client = AgentClient()
    private let queue = DispatchQueue(label: "com.terrapingit.findersync")

    // all state below is only touched on `queue`
    private var observed = Set<URL>()
    private var badges = [URL: String]()
    private var pending = Set<URL>()
    private var flushScheduled = false
    private var timer: DispatchSourceTimer?

    // commands of the menu currently shown; menu items carry an index in `tag`
    private var menuCommands: [Command] = []

    override init() {
        super.init()
        let controller = FIFinderSyncController.default()
        // Watch the whole file system; the agent decides what is inside a working tree.
        controller.directoryURLs = [URL(fileURLWithPath: "/")]
        for (id, label) in Badges.all {
            controller.setBadgeImage(Badges.image(id), label: label, forBadgeIdentifier: id)
        }
        startTimer()
    }

    // MARK: - Badges

    override func beginObservingDirectory(at url: URL) {
        queue.async { self.observed.insert(url.standardizedFileURL) }
    }

    override func endObservingDirectory(at url: URL) {
        queue.async {
            let dir = url.standardizedFileURL
            self.observed.remove(dir)
            // forget items that are no longer visible anywhere
            self.badges = self.badges.filter { self.observed.contains($0.key.deletingLastPathComponent()) }
        }
    }

    override func requestBadgeIdentifier(for url: URL) {
        queue.async {
            self.pending.insert(url.standardizedFileURL)
            if !self.flushScheduled {
                self.flushScheduled = true
                // batch requests: Finder asks for every visible item one by one
                self.queue.asyncAfter(deadline: .now() + .milliseconds(40)) { self.flush() }
            }
        }
    }

    private func flush() {
        flushScheduled = false
        let urls = Array(pending)
        pending.removeAll()
        update(urls, force: true)
    }

    /// Ask the agent for `urls` and push changed badges to Finder. Runs on `queue`.
    private func update(_ urls: [URL], force: Bool) {
        guard !urls.isEmpty else { return }
        guard let statuses = client.status(urls.map { $0.path }) else {
            client.startAgentIfNeeded()
            return
        }
        var changed: [(URL, String)] = []
        for url in urls {
            let id = statuses[url.path] ?? ""
            if force || badges[url] != id {
                badges[url] = id
                changed.append((url, id))
            }
        }
        if changed.isEmpty { return }
        DispatchQueue.main.async {
            let controller = FIFinderSyncController.default()
            for (url, id) in changed {
                controller.setBadgeIdentifier(id, for: url)
            }
        }
    }

    /// Re-check visible items every few seconds so badges follow commits, edits, etc.
    private func startTimer() {
        let t = DispatchSource.makeTimerSource(queue: queue)
        t.schedule(deadline: .now() + 3, repeating: 3, leeway: .milliseconds(500))
        t.setEventHandler { [weak self] in
            guard let self = self else { return }
            let visible = self.badges.keys.filter { self.observed.contains($0.deletingLastPathComponent()) }
            self.update(Array(visible), force: false)
        }
        t.resume()
        timer = t
    }

    // MARK: - Toolbar button

    override var toolbarItemName: String { "TerrapinGit" }
    override var toolbarItemToolTip: String { "TerrapinGit: Git commands for the current folder" }
    override var toolbarItemImage: NSImage { Badges.toolbarImage() }

    // MARK: - Context menu

    override func menu(for menuKind: FIMenuKind) -> NSMenu? {
        let controller = FIFinderSyncController.default()
        var targets: [URL] = []
        switch menuKind {
        case .contextualMenuForItems:
            targets = controller.selectedItemURLs() ?? []
        case .contextualMenuForContainer, .toolbarItemMenu:
            if let t = controller.targetedURL() { targets = [t] }
        default:
            return nil
        }
        let probe = targets.first ?? URL(fileURLWithPath: NSHomeDirectory())
        let info = client.info(probe.path)

        var top: [Command?] = []
        var sub: [Command?] = []
        if let info = info, info.repo != nil {
            let branch = info.branch.isEmpty ? "HEAD" : info.branch
            top = [
                Command(title: "Git Sync...", cmd: "sync", symbol: "arrow.triangle.2.circlepath"),
                Command(title: "Git Commit -> \"\(branch)\"...", cmd: "commit", symbol: "checkmark.circle"),
            ]
            if info.conflicted {
                // conflicted item: offer the conflict commands first, as TortoiseSVN does
                top = [
                    Command(title: "Edit conflicts", cmd: "conflicteditor", symbol: "exclamationmark.triangle.fill"),
                    Command(title: "Resolve conflict using 'theirs'", cmd: "resolvetheirs", symbol: "arrow.left.circle"),
                    Command(title: "Resolve conflict using 'mine'", cmd: "resolvemine", symbol: "arrow.right.circle"),
                    Command(title: "Resolved...", cmd: "resolve", symbol: "checkmark.seal"),
                ] + top
            }
            sub = [
                Command(title: "Diff", cmd: "diff", symbol: "doc.on.doc"),
                Command(title: "Diff with previous version", cmd: "prevdiff", symbol: "clock.arrow.circlepath"),
                Command(title: "Unified diff", cmd: "udiff", symbol: "text.alignleft"),
                nil,
                Command(title: "Show log", cmd: "log", symbol: "list.bullet.rectangle"),
                Command(title: "Check for modifications", cmd: "repostatus", symbol: "magnifyingglass"),
                Command(title: "Repo-browser", cmd: "repobrowser", symbol: "folder"),
                Command(title: "Blame...", cmd: "blame", symbol: "person.text.rectangle"),
                Command(title: "Statistics", cmd: "statistics", symbol: "chart.bar"),
                nil,
                Command(title: "Pull...", cmd: "pull", symbol: "arrow.down.circle"),
                Command(title: "Fetch...", cmd: "fetch", symbol: "arrow.down.to.line"),
                Command(title: "Push...", cmd: "push", symbol: "arrow.up.circle"),
                nil,
                Command(title: "Switch/Checkout...", cmd: "switch", symbol: "arrow.triangle.branch"),
                Command(title: "Merge...", cmd: "merge", symbol: "arrow.triangle.merge"),
                Command(title: "Create Branch...", cmd: "branch", symbol: "plus.circle"),
                Command(title: "Create Tag...", cmd: "tag", symbol: "tag"),
                nil,
                Command(title: "Rename...", cmd: "rename", symbol: "pencil"),
                Command(title: "Delete", cmd: "remove", symbol: "trash"),
                Command(title: "Revert...", cmd: "revert", symbol: "arrow.uturn.backward"),
                Command(title: "Edit conflicts", cmd: "conflicteditor", symbol: "exclamationmark.triangle.fill"),
                Command(title: "Resolve...", cmd: "resolve", symbol: "exclamationmark.triangle"),
                Command(title: "Clean up...", cmd: "cleanup", symbol: "sparkles"),
                nil,
                Command(title: "Export...", cmd: "export", symbol: "shippingbox"),
                Command(title: "Create patch...", cmd: "createpatch", symbol: "doc.badge.plus"),
                Command(title: "Apply patch...", cmd: "applypatch", symbol: "bandage"),
                Command(title: "Submodule Update", cmd: "subupdate", symbol: "arrow.triangle.2.circlepath.circle"),
                nil,
                Command(title: "Stash Save", cmd: "stashsave", symbol: "tray.and.arrow.down"),
                Command(title: "Stash Pop", cmd: "stashpop", symbol: "tray.and.arrow.up"),
                Command(title: "Stash List", cmd: "stashapply", symbol: "tray.2"),
                nil,
                Command(title: "Add...", cmd: "add", symbol: "plus"),
                Command(title: "Add to ignore list", cmd: "ignore", symbol: "eye.slash"),
                nil,
                Command(title: "Settings", cmd: "settings", symbol: "gearshape"),
                Command(title: "Help", cmd: "help", symbol: "questionmark.circle"),
                Command(title: "About", cmd: "about", symbol: "info.circle"),
            ]
        } else {
            top = [
                Command(title: "Git Clone...", cmd: "clone", symbol: "square.and.arrow.down"),
                Command(title: "Git Create repository here...", cmd: "init", symbol: "plus.rectangle.on.folder"),
            ]
            sub = [
                Command(title: "Settings", cmd: "settings", symbol: "gearshape"),
                Command(title: "Help", cmd: "help", symbol: "questionmark.circle"),
                Command(title: "About", cmd: "about", symbol: "info.circle"),
            ]
        }
        if info == nil {
            // agent not reachable: still offer the menu; actions fall back to a URL launch
            client.startAgentIfNeeded()
        }

        menuCommands = []
        let menu = NSMenu(title: "")
        for c in top { menu.addItem(makeItem(c)) }
        let submenu = NSMenu(title: "TerrapinGit")
        for c in sub { submenu.addItem(makeItem(c)) }
        let subItem = NSMenuItem(title: "TerrapinGit", action: nil, keyEquivalent: "")
        subItem.image = Badges.toolbarImage()
        subItem.submenu = submenu
        menu.addItem(subItem)
        return menu
    }

    private func makeItem(_ c: Command?) -> NSMenuItem {
        guard let c = c else { return NSMenuItem.separator() }
        let item = NSMenuItem(title: c.title, action: #selector(runCommand(_:)), keyEquivalent: "")
        item.target = self
        item.tag = menuCommands.count
        if #available(macOS 11.0, *) {
            item.image = NSImage(systemSymbolName: c.symbol, accessibilityDescription: c.title)
        }
        menuCommands.append(c)
        return item
    }

    @objc private func runCommand(_ sender: AnyObject?) {
        guard let item = sender as? NSMenuItem, item.tag >= 0, item.tag < menuCommands.count else { return }
        let c = menuCommands[item.tag]
        if c.cmd == "help" {
            NSWorkspace.shared.open(URL(string: "https://tortoisegit.org/docs/tortoisegit/")!)
            return
        }
        let controller = FIFinderSyncController.default()
        var paths = (controller.selectedItemURLs() ?? []).map { $0.path }
        if paths.isEmpty, let t = controller.targetedURL() { paths = [t.path] }
        // clone / init act on a folder: use the container when a file is selected
        if c.cmd == "clone" || c.cmd == "init", let t = controller.targetedURL() {
            var isDir: ObjCBool = false
            if let first = paths.first, FileManager.default.fileExists(atPath: first, isDirectory: &isDir), isDir.boolValue {
                paths = [first]
            } else {
                paths = [t.path]
            }
        }
        let cmd = c.cmd
        queue.async {
            if !self.client.run(cmd, paths) {
                // agent down: launch through the app's URL scheme instead
                var comps = URLComponents()
                comps.scheme = "terrapingit"
                comps.host = "run"
                comps.queryItems = [URLQueryItem(name: "cmd", value: cmd)] + paths.map { URLQueryItem(name: "path", value: $0) }
                if let url = comps.url {
                    DispatchQueue.main.async { NSWorkspace.shared.open(url) }
                }
            }
        }
    }
}
