import AppKit
import HeftCore
import SwiftUI

/// What kinds of files there are, in the order the core counts them.
enum Category: Int, CaseIterable {
    case video, images, audio, documents, archives, apps, caches, trash, other

    var label: String {
        switch self {
        case .video: "Video"
        case .images: "Images"
        case .audio: "Audio"
        case .documents: "Documents"
        case .archives: "Archives & Disk Images"
        case .apps: "Apps, Games & Code"
        case .caches: "Caches"
        case .trash: "Trash"
        case .other: "Other"
        }
    }
}

/// The map's colors. The neutrals are the system's grays, so the map sits in
/// the window like the rest of it. The file types keep heft's hues, which
/// were searched for so that any two stay apart for color-blind people too.
struct Palette: Equatable {
    var disk: UInt32
    var rim: UInt32
    var root: UInt32
    var text: UInt32
    var textMuted: UInt32
    var textOnDark: UInt32
    var textOnLight: UInt32
    var used: UInt32
    var free: UInt32
    var folderTint: Float
    var categories: [UInt32]

    static let light = Palette(
        disk: 0xf2f2f5, rim: 0xd2d2d7, root: 0xffffff,
        text: 0x1d1d1f, textMuted: 0x6e6e73, textOnDark: 0xffffff, textOnLight: 0x1d1d1f,
        used: 0x98989d, free: 0xdedee3, folderTint: 0.2,
        categories: [
            0x9d1135, 0xd79e08, 0xb472e1, 0x2c4eb7, 0x17b7ab, 0x308a14, 0x998d7e, 0x6b6b75, 0xbababf,
        ])

    static let dark = Palette(
        disk: 0x19191b, rim: 0x3f3f43, root: 0x323235,
        text: 0xf5f5f7, textMuted: 0xa1a1a6, textOnDark: 0xf5f5f7, textOnLight: 0x111112,
        used: 0x6e6e73, free: 0x343437, folderTint: 0.25,
        categories: [
            0xcb445a, 0xba8904, 0x8544af, 0x618bf9, 0x04a89d, 0x237701, 0x7d7366, 0x8a8a95, 0x4b4b50,
        ])

    var raw: HeftPalette {
        var p = HeftPalette()
        p.disk = disk.packed
        p.rim = rim.packed
        p.gap = disk.packed
        p.root = root.packed
        p.text = text.packed
        p.text_muted = textMuted.packed
        p.text_on_dark = textOnDark.packed
        p.text_on_light = textOnLight.packed
        p.used = used.packed
        p.free = free.packed
        p.folder_tint = folderTint
        withUnsafeMutableBytes(of: &p.categories) { slots in
            for (i, color) in categories.enumerated() {
                slots.storeBytes(of: color.packed, toByteOffset: 4 * i, as: UInt32.self)
            }
        }
        return p
    }

    func color(_ category: Category) -> Color {
        Color(hex: categories[category.rawValue])
    }

    /// Colors from a base16 scheme, in its YAML or JSON form. Only the map
    /// takes them; the window stays the system's.
    init?(base16 text: String) {
        var base = [UInt32?](repeating: nil, count: 16)
        let pattern = #/base0([0-9A-Fa-f])["']?\s*:\s*["']?#?([0-9A-Fa-f]{6})/#
        for match in text.matches(of: pattern) {
            let slot = Int(match.1, radix: 16)!
            base[slot] = base[slot] ?? UInt32(match.2, radix: 16)
        }
        let needed = [0, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, 14, 15]
        guard needed.allSatisfy({ base[$0] != nil }) else { return nil }
        let b = { (i: Int) in base[i]! }
        let dark = b(0).luminance < b(5).luminance
        self.init(
            disk: b(0), rim: b(2), root: b(0).mixed(with: b(2), 0.6),
            text: b(5), textMuted: b(4),
            textOnDark: dark ? b(5) : b(0), textOnLight: dark ? b(0) : b(5),
            used: b(3), free: b(2), folderTint: 0.25,
            categories: [b(8), b(10), b(14), b(13), b(12), b(11), b(15), b(3), b(4)])
    }

    private init(
        disk: UInt32, rim: UInt32, root: UInt32, text: UInt32, textMuted: UInt32,
        textOnDark: UInt32, textOnLight: UInt32, used: UInt32, free: UInt32, folderTint: Float,
        categories: [UInt32]
    ) {
        self.disk = disk
        self.rim = rim
        self.root = root
        self.text = text
        self.textMuted = textMuted
        self.textOnDark = textOnDark
        self.textOnLight = textOnLight
        self.used = used
        self.free = free
        self.folderTint = folderTint
        self.categories = categories
    }
}

extension UInt32 {
    /// 0xrrggbb as the core and the GPU take it: red in the lowest byte.
    var packed: UInt32 {
        0xff00_0000 | (self & 0xff) << 16 | (self & 0xff00) | (self >> 16) & 0xff
    }

    func faded(_ alpha: Float) -> UInt32 {
        (self & 0x00ff_ffff) | UInt32((Float(self >> 24) * alpha).rounded()) << 24
    }

    fileprivate var luminance: Double {
        0.2126 * Double(self >> 16 & 0xff) + 0.7152 * Double(self >> 8 & 0xff)
            + 0.0722 * Double(self & 0xff)
    }

    fileprivate func mixed(with other: UInt32, _ t: Double) -> UInt32 {
        [16, 8, 0].reduce(0) { sum, shift in
            let (a, b) = (Double(self >> shift & 0xff), Double(other >> shift & 0xff))
            return sum | UInt32((a + (b - a) * t).rounded()) << shift
        }
    }
}

extension Color {
    init(hex: UInt32) {
        self.init(
            .sRGB, red: Double(hex >> 16 & 0xff) / 255, green: Double(hex >> 8 & 0xff) / 255,
            blue: Double(hex & 0xff) / 255)
    }
}
