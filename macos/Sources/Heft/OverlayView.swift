import SwiftUI

/// What's happening while there's no map yet.
struct WaitingView: View {
    let model: Model

    var body: some View {
        Group {
            switch model.waiting {
            case .scanning(let name):
                VStack(spacing: 10) {
                    ProgressView()
                    Text("Scanning \(name)…").foregroundStyle(.secondary)
                }
            case .failed(let name, let problem):
                ContentUnavailableView(
                    "Couldn’t Scan “\(name)”", systemImage: "externaldrive.badge.exclamationmark",
                    description: Text(problem))
            case nil: EmptyView()
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// Nothing in it to click, so everything goes through to the map.
final class WaitingHost: NSHostingView<WaitingView> {
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

/// What floats at the bottom of the map: a message, with Undo where there is
/// one, or the first-run hint.
struct NotesView: View {
    let model: Model

    var body: some View {
        if let toast = model.toast {
            HStack(spacing: 10) {
                if toast.busy { ProgressView().controlSize(.small) }
                Text(toast.text).lineLimit(2)
                if toast.undoes {
                    Button("Undo", action: model.undo).buttonStyle(.borderless).fontWeight(.semibold)
                }
            }
            .floating()
        } else if model.hint && model.waiting == nil {
            HStack(spacing: 12) {
                Text("Drag or scroll to explore. Click a folder to go there. Pinch to go in and out.")
                Button("Got It", action: model.dismissHint).buttonStyle(.borderless).fontWeight(.semibold)
            }
            .floating()
        }
    }
}

extension View {
    @ViewBuilder
    fileprivate func floating() -> some View {
        let padded = padding(.horizontal, 16).padding(.vertical, 10)
        if #available(macOS 26, *) {
            padded.glassEffect(.regular, in: .capsule)
        } else {
            padded
                .background(.regularMaterial, in: Capsule())
                .overlay(Capsule().strokeBorder(.separator))
                .shadow(color: .black.opacity(0.15), radius: 10, y: 3)
        }
    }
}

/// Asks for Full Disk Access before the first scan: without it macOS would
/// ask folder by folder while the scan runs, and leave out the rest.
struct WelcomeView: View {
    var openSettings: () -> Void
    var skip: () -> Void
    @State private var asked = false

    var body: some View {
        VStack(spacing: 14) {
            // From the bundle: the app's own icon can keep the window waiting, see PathIcons.
            Image(nsImage: NSImage(named: "heft") ?? NSImage()).resizable().frame(width: 72, height: 72)
            Text("See What Takes Up Space").font(.title2.bold())
            Text(
                "To measure everything on this Mac, heft needs Full Disk Access. It reads the names and sizes of files, never sends anything anywhere, and changes nothing unless you ask it to."
            )
            .multilineTextAlignment(.center)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
            if asked {
                Label(
                    "Turn on heft in the list. If macOS offers to quit and reopen it, say yes.",
                    systemImage: "switch.2"
                )
                .font(.callout)
                .fixedSize(horizontal: false, vertical: true)
            }
            VStack(spacing: 8) {
                Button {
                    asked = true
                    openSettings()
                } label: {
                    Text("Open System Settings").frame(maxWidth: 220)
                }
                .buttonStyle(.borderedProminent)
                .keyboardShortcut(.defaultAction)
                Button(action: skip) { Text("Continue Without").frame(maxWidth: 220) }
                    .keyboardShortcut(.cancelAction)
            }
            .controlSize(.large)
            .padding(.top, 6)
        }
        .padding(28)
        .frame(width: 400)
    }
}
