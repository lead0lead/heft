import Foundation

/// Numbers and dates the way the Finder writes them, in the person's language.
enum Format {
    private static let byteFormatter: ByteCountFormatter = {
        let f = ByteCountFormatter()
        f.countStyle = .file
        f.allowsNonnumericFormatting = false
        return f
    }()

    static func bytes(_ n: UInt64) -> String {
        byteFormatter.string(fromByteCount: Int64(clamping: n))
    }

    static func files(_ n: UInt64) -> String {
        n == 1 ? "1 item" : "\(n.formatted()) items"
    }

    static func percent(_ share: Double) -> String {
        let digits = share < 0.01 ? 2 : share < 0.1 ? 1 : 0
        return share.formatted(.percent.precision(.fractionLength(digits)))
    }

    static func date(_ seconds: Int64) -> String {
        Date(timeIntervalSince1970: TimeInterval(seconds))
            .formatted(date: .abbreviated, time: .shortened)
    }
}
