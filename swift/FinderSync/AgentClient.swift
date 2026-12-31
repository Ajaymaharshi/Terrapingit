// Minimal client for the TerrapinGit status agent (see src/agent.rs).
// One JSON line per request over TCP to 127.0.0.1. Sandboxed, so the
// extension's entitlements include com.apple.security.network.client.

import Cocoa

struct RepoInfo {
    let repo: String?
    let branch: String
    let conflicted: Bool
}

final class AgentClient {
    static let port: UInt16 = 47823
    private var lastStartAttempt = Date.distantPast
    private let lock = NSLock()

    /// Send one request and return the decoded JSON object, or nil if the agent is unreachable.
    func request(_ object: [String: Any], timeout: Double = 1.5) -> [String: Any]? {
        guard let body = try? JSONSerialization.data(withJSONObject: object) else { return nil }
        let fd = socket(AF_INET, SOCK_STREAM, 0)
        if fd < 0 { return nil }
        defer { close(fd) }

        var tv = timeval(tv_sec: Int(timeout), tv_usec: Int32((timeout - floor(timeout)) * 1_000_000))
        setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, socklen_t(MemoryLayout<timeval>.size))
        setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, socklen_t(MemoryLayout<timeval>.size))
        var one: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))

        var addr = sockaddr_in()
        addr.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        addr.sin_family = sa_family_t(AF_INET)
        addr.sin_port = AgentClient.port.bigEndian
        addr.sin_addr.s_addr = inet_addr("127.0.0.1")
        let connected = withUnsafePointer(to: &addr) { ptr -> Int32 in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                connect(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
        }
        if connected != 0 { return nil }

        var payload = body
        payload.append(0x0A)
        let sent = payload.withUnsafeBytes { raw -> Int in
            send(fd, raw.baseAddress, payload.count, 0)
        }
        if sent != payload.count { return nil }

        var response = Data()
        var buffer = [UInt8](repeating: 0, count: 64 * 1024)
        while true {
            let n = recv(fd, &buffer, buffer.count, 0)
            if n <= 0 { break }
            response.append(contentsOf: buffer[0..<n])
            if response.last == 0x0A { break }
        }
        return (try? JSONSerialization.jsonObject(with: response)) as? [String: Any]
    }

    /// path -> badge identifier ("normal", "modified", ...). nil if the agent is down.
    func status(_ paths: [String]) -> [String: String]? {
        guard let r = request(["op": "status", "paths": paths], timeout: 4) else { return nil }
        return r["statuses"] as? [String: String] ?? [:]
    }

    func info(_ path: String) -> RepoInfo? {
        guard let r = request(["op": "info", "paths": [path]], timeout: 0.5) else { return nil }
        return RepoInfo(repo: r["repo"] as? String, branch: r["branch"] as? String ?? "", conflicted: r["conflicted"] as? Bool ?? false)
    }

    func run(_ cmd: String, _ paths: [String]) -> Bool {
        guard let r = request(["op": "run", "cmd": cmd, "paths": paths]) else { return false }
        return (r["ok"] as? Bool) ?? false
    }

    /// Ask the TerrapinGit app (via its URL scheme) to start the agent; at most every 30 s.
    func startAgentIfNeeded() {
        lock.lock()
        defer { lock.unlock() }
        if Date().timeIntervalSince(lastStartAttempt) < 30 { return }
        lastStartAttempt = Date()
        if let url = URL(string: "terrapingit://agent") {
            DispatchQueue.main.async {
                let config = NSWorkspace.OpenConfiguration()
                config.activates = false
                NSWorkspace.shared.open(url, configuration: config, completionHandler: nil)
            }
        }
    }
}
