import AppKit
import Observation

/// What the SwiftUI parts of the window show.
@MainActor @Observable
final class Model {
    /// What the inspector describes.
    struct Subject: Equatable {
        var name = ""
        var path = ""
        var size: UInt64 = 0
        /// "40% of Home", or how full a disk is.
        var note = ""
        /// Smaller facts, one a line.
        var facts: [String] = []
        /// Bytes per category; empty for a single file.
        var categories: [UInt64] = []
        var category: Category?
        var isFolder = true
        /// How full a disk is, from 0 to 1.
        var fullness: Double?
        var incomplete = false
        var actions: [Action] = []
    }

    enum Action: Hashable {
        case open, enter, quickLook, reveal, terminal, copyPath, rescan, trash

        var label: String {
            switch self {
            case .open: "Open"
            case .enter: "Look Inside"
            case .quickLook: "Quick Look"
            case .reveal: "Show in Finder"
            case .terminal: "Open in Terminal"
            case .copyPath: "Copy as Pathname"
            case .rescan: "Rescan"
            case .trash: "Move to Trash…"
            }
        }

        var symbol: String {
            switch self {
            case .open: "arrow.up.forward.app"
            case .enter: "circle.circle"
            case .quickLook: "eye"
            case .reveal: "folder"
            case .terminal: "terminal"
            case .copyPath: "doc.on.doc"
            case .rescan: "arrow.clockwise"
            case .trash: "trash"
            }
        }
    }

    struct Toast: Equatable {
        var text: String
        var undoes = false
        var busy = false
    }

    enum Waiting: Equatable {
        case scanning(String)
        case failed(String, String)
    }

    var subject: Subject?
    var palette = Palette.light
    var preview: NSImage?
    /// Something in the folder on screen changed on disk since the scan.
    var changed = false
    var toast: Toast?
    var hint = false
    var waiting: Waiting?
    var hasFullAccess = true

    @ObservationIgnored var run: (Action) -> Void = { _ in }
    @ObservationIgnored var undo: () -> Void = {}
    @ObservationIgnored var dismissHint: () -> Void = {}
    @ObservationIgnored var giveAccess: () -> Void = {}
}
