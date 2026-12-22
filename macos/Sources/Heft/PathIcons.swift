import AppKit
import UniformTypeIdentifiers

/// The icons in the path bar. macOS makes them in a service of its own that
/// can take minutes to answer just after a Mac has started, and drawing an
/// icon waits for it, so that happens in the background.
@MainActor
final class PathIcons {
    var onArrival: () -> Void = {}
    /// Whether macOS has begun to answer.
    var arrive: Bool { !icons.isEmpty }
    private var icons: [String: NSImage] = [:]
    private var wanted: Set<String> = []
    private static let size = NSSize(width: 16, height: 16)
    /// Keeps the space of an icon that's on its way.
    private let blank = NSImage(size: PathIcons.size)

    var computer: NSImage { icon("computer") { NSImage(named: NSImage.computerName) } }

    func kind(_ type: UTType) -> NSImage {
        icon(type.identifier) { NSWorkspace.shared.icon(for: type) }
    }

    private func icon(_ key: String, _ make: @escaping @Sendable () -> NSImage?) -> NSImage {
        if let icon = icons[key] { return icon }
        if wanted.insert(key).inserted {
            DispatchQueue.global(qos: .userInitiated).async {
                // Twice the size, for Retina displays.
                var rect = NSRect(x: 0, y: 0, width: 32, height: 32)
                let picture = make()?.cgImage(forProposedRect: &rect, context: nil, hints: nil)
                DispatchQueue.main.async {
                    guard let picture else { return }
                    self.icons[key] = NSImage(cgImage: picture, size: Self.size)
                    self.onArrival()
                }
            }
        }
        return blank
    }
}
