// Overlay badge artwork, drawn in code (no asset catalog needed), in the
// style of TortoiseGit's overlay icons.

import Cocoa

enum Badges {
    static let all: [(String, String)] = [
        ("normal", "Unmodified"),
        ("modified", "Modified"),
        ("added", "Added"),
        ("deleted", "Deleted"),
        ("renamed", "Renamed"),
        ("conflicted", "Conflicted"),
        ("unversioned", "Unversioned"),
        ("ignored", "Ignored"),
    ]

    private static func color(_ id: String) -> NSColor {
        switch id {
        case "normal": return NSColor(srgbRed: 0.16, green: 0.67, blue: 0.16, alpha: 1)
        case "modified": return NSColor(srgbRed: 0.86, green: 0.12, blue: 0.12, alpha: 1)
        case "added": return NSColor(srgbRed: 0.12, green: 0.39, blue: 0.86, alpha: 1)
        case "deleted": return NSColor(srgbRed: 0.78, green: 0.08, blue: 0.08, alpha: 1)
        case "renamed": return NSColor(srgbRed: 0.51, green: 0.20, blue: 0.67, alpha: 1)
        case "conflicted": return NSColor(srgbRed: 0.94, green: 0.70, blue: 0.0, alpha: 1)
        case "unversioned": return NSColor(srgbRed: 0.51, green: 0.51, blue: 0.51, alpha: 1)
        default: return NSColor(srgbRed: 0.67, green: 0.67, blue: 0.67, alpha: 1)
        }
    }

    static func image(_ id: String) -> NSImage {
        let size = NSSize(width: 64, height: 64)
        return NSImage(size: size, flipped: false) { rect in
            let circleRect = rect.insetBy(dx: 5, dy: 5)
            let circle = NSBezierPath(ovalIn: circleRect)
            color(id).setFill()
            circle.fill()
            NSColor.white.setStroke()
            circle.lineWidth = 4
            circle.stroke()

            let p = NSBezierPath()
            p.lineWidth = 7
            p.lineCapStyle = .round
            p.lineJoinStyle = .round
            NSColor.white.setStroke()
            NSColor.white.setFill()
            let c = NSPoint(x: rect.midX, y: rect.midY)
            switch id {
            case "normal":
                p.move(to: NSPoint(x: c.x - 13, y: c.y + 1))
                p.line(to: NSPoint(x: c.x - 3, y: c.y - 10))
                p.line(to: NSPoint(x: c.x + 14, y: c.y + 11))
                p.stroke()
            case "modified", "conflicted":
                p.move(to: NSPoint(x: c.x, y: c.y + 14))
                p.line(to: NSPoint(x: c.x, y: c.y - 3))
                p.stroke()
                NSBezierPath(ovalIn: NSRect(x: c.x - 4.5, y: c.y - 16, width: 9, height: 9)).fill()
            case "added":
                p.move(to: NSPoint(x: c.x - 13, y: c.y))
                p.line(to: NSPoint(x: c.x + 13, y: c.y))
                p.move(to: NSPoint(x: c.x, y: c.y - 13))
                p.line(to: NSPoint(x: c.x, y: c.y + 13))
                p.stroke()
            case "deleted":
                p.move(to: NSPoint(x: c.x - 10, y: c.y - 10))
                p.line(to: NSPoint(x: c.x + 10, y: c.y + 10))
                p.move(to: NSPoint(x: c.x - 10, y: c.y + 10))
                p.line(to: NSPoint(x: c.x + 10, y: c.y - 10))
                p.stroke()
            case "renamed":
                p.move(to: NSPoint(x: c.x - 13, y: c.y))
                p.line(to: NSPoint(x: c.x + 12, y: c.y))
                p.move(to: NSPoint(x: c.x + 3, y: c.y + 9))
                p.line(to: NSPoint(x: c.x + 12, y: c.y))
                p.line(to: NSPoint(x: c.x + 3, y: c.y - 9))
                p.stroke()
            case "unversioned":
                let attrs: [NSAttributedString.Key: Any] = [
                    .font: NSFont.boldSystemFont(ofSize: 36),
                    .foregroundColor: NSColor.white,
                ]
                let s = NSAttributedString(string: "?", attributes: attrs)
                let sz = s.size()
                s.draw(at: NSPoint(x: c.x - sz.width / 2, y: c.y - sz.height / 2))
            default: // ignored
                p.move(to: NSPoint(x: c.x - 13, y: c.y))
                p.line(to: NSPoint(x: c.x + 13, y: c.y))
                p.stroke()
            }
            return true
        }
    }

    /// Small turtle-shell glyph for the toolbar button and the submenu item.
    static func toolbarImage() -> NSImage {
        let img = NSImage(size: NSSize(width: 18, height: 18), flipped: false) { rect in
            let shell = NSBezierPath(ovalIn: rect.insetBy(dx: 2, dy: 2))
            NSColor.black.setStroke()
            NSColor.black.setFill()
            shell.lineWidth = 1.5
            shell.stroke()
            let g = NSBezierPath()
            g.lineWidth = 1.5
            let a = NSPoint(x: 6.5, y: 5.5), b = NSPoint(x: 6.5, y: 12.5), d = NSPoint(x: 12, y: 9.5)
            g.move(to: a); g.line(to: b)
            g.move(to: a); g.line(to: d)
            g.stroke()
            for q in [a, b, d] {
                NSBezierPath(ovalIn: NSRect(x: q.x - 1.8, y: q.y - 1.8, width: 3.6, height: 3.6)).fill()
            }
            return true
        }
        img.isTemplate = true // adapts to light / dark mode
        return img
    }
}
