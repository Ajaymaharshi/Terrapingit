// TerrapinGit launcher: the .app's main executable (CFBundleExecutable).
//
// It handles the macOS app plumbing that the Rust UI (winit/eframe) does not
// expose, then hands over to the Rust binary in the same bundle:
//
//   * started with arguments (terminal, `open --args`, the agent)
//       -> exec the Rust binary with those arguments (same process, so the
//          window keeps LaunchServices activation and comes to the front)
//   * terrapingit://run?cmd=commit&path=/a&path=/b   (Finder extension fallback)
//       -> open a new app instance with those arguments
//   * terrapingit://agent
//       -> start the status agent in the background
//   * folders dropped on the Dock icon / "Open With"
//       -> launcher menu for that folder
//   * started with nothing (Dock / Launchpad)
//       -> the launcher menu

import Cocoa

let bundleURL = Bundle.main.bundleURL
let rustBinary = bundleURL.appendingPathComponent("Contents/MacOS/terrapingit-core").path

// Keep in sync with ALLOWED_COMMANDS in src/agent.rs.
let allowedCommands: Set<String> = [
    "menu", "commit", "log", "diff", "repostatus", "pull", "fetch", "push", "sync", "switch", "branch", "tag", "merge",
    "add", "revert", "resolve", "remove", "rename", "ignore", "cleanup", "stashsave", "stashpop", "stashapply",
    "settings", "about", "clone", "init",
]

func execRust(_ args: [String]) -> Never {
    let all = [rustBinary] + args
    var argv: [UnsafeMutablePointer<CChar>?] = all.map { strdup($0) }
    argv.append(nil)
    execv(rustBinary, argv)
    perror("TerrapinGit: execv failed")
    exit(1)
}

/// Start a new instance of this app with arguments, through LaunchServices.
func relaunch(_ args: [String]) {
    let p = Process()
    p.executableURL = URL(fileURLWithPath: "/usr/bin/open")
    p.arguments = ["-n", "-a", bundleURL.path, "--args"] + args
    try? p.run()
    p.waitUntilExit()
}

func agentRunning() -> Bool {
    let fd = socket(AF_INET, SOCK_STREAM, 0)
    if fd < 0 { return false }
    defer { close(fd) }
    var addr = sockaddr_in()
    addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
    addr.sin_family = sa_family_t(AF_INET)
    addr.sin_port = UInt16(47823).bigEndian
    addr.sin_addr.s_addr = inet_addr("127.0.0.1")
    let r = withUnsafePointer(to: &addr) { ptr -> Int32 in
        ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { connect(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) }
    }
    return r == 0
}

func ensureAgent() {
    if agentRunning() { return }
    let p = Process()
    p.executableURL = URL(fileURLWithPath: rustBinary)
    p.arguments = ["agent"]
    p.standardOutput = FileHandle.nullDevice
    p.standardError = FileHandle.nullDevice
    try? p.run() // keeps running after the launcher exits
}

// ---------------------------------------------------------------- arguments

let cliArgs = CommandLine.arguments.dropFirst().filter {
    !$0.hasPrefix("-psn_") && $0 != "-NSDocumentRevisionsDebugMode" && $0 != "YES"
}
if !cliArgs.isEmpty {
    execRust(Array(cliArgs))
}

// ---------------------------------------------------------------- Apple Events

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var handledOpen = false

    func application(_ application: NSApplication, open urls: [URL]) {
        handledOpen = true
        var folders: [String] = []
        for url in urls {
            if url.scheme == "terrapingit" {
                handle(url)
            } else if url.isFileURL {
                folders.append(url.path)
            }
        }
        if !folders.isEmpty {
            relaunch(["menu"] + folders)
        }
        NSApp.terminate(nil)
    }

    private func handle(_ url: URL) {
        let comps = URLComponents(url: url, resolvingAgainstBaseURL: false)
        let items = comps?.queryItems ?? []
        switch url.host ?? "" {
        case "agent":
            ensureAgent()
        case "run":
            guard let cmd = items.first(where: { $0.name == "cmd" })?.value, allowedCommands.contains(cmd) else { return }
            let paths = items.filter { $0.name == "path" }.compactMap { $0.value }.filter { $0.hasPrefix("/") && FileManager.default.fileExists(atPath: $0) }
            ensureAgent()
            relaunch([cmd] + paths)
        default:
            break
        }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        ensureAgent()
        // URL / open-file events arrive right after launch; if none came,
        // this was a plain launch from the Dock or Launchpad.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) {
            if !self.handledOpen {
                execRust(["menu"])
            }
        }
    }
}

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.accessory) // no Dock icon flash for the launcher itself
app.run()
