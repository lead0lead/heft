import AppKit
import Sparkle
import SwiftUI

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    private var main: MainWindow?
    private lazy var updater = Updater()
    private var settings: NSWindow?
    /// Files the app was started with come in before its window is there.
    private var waiting: [URL] = []

    func applicationWillFinishLaunching(_ notification: Notification) {
        Files.leaveCloudFilesInTheCloud()
        Preferences.applyAppearance()
        NSWindow.allowsAutomaticWindowTabbing = false
        NSApp.mainMenu = makeMenu()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        guard let main = MainWindow(core: Core()) else {
            let alert = NSAlert()
            alert.messageText = "heft can’t draw on this Mac."
            alert.informativeText = "It needs a graphics processor that supports Metal."
            alert.runModal()
            return NSApp.terminate(nil)
        }
        self.main = main
        main.showWindow(nil)
        NSApp.activate()
        // `open -a heft --args ~/Movies` works too.
        let argument = CommandLine.arguments.dropFirst().first { !$0.hasPrefix("-") && $0.hasPrefix("/") }
        if let url = waiting.first ?? argument.map({ URL(fileURLWithPath: $0) }) {
            main.open(url)
        } else {
            main.welcome()
        }
    }

    func application(_ application: NSApplication, open urls: [URL]) {
        guard let url = urls.first else { return }
        if let main { main.open(url) } else { waiting = urls }
    }

    func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }

    @objc private func showSettings(_ sender: Any?) {
        guard let main else { return }
        if settings == nil {
            let view = SettingsView(
                updater: updater, scheme: main.scheme, openBundlesChanged: { main.bundlesChanged() })
            let window = NSWindow(contentViewController: NSHostingController(rootView: view))
            window.title = "Settings"
            window.styleMask = [.titled, .closable]
            window.isReleasedWhenClosed = false
            window.center()
            settings = window
        }
        settings?.makeKeyAndOrderFront(nil)
    }

    @objc private func showGuide(_ sender: Any?) {
        NSWorkspace.shared.open(URL(string: "https://lead0lead.github.io/heft/macos.html")!)
    }

    @objc private func showGestures(_ sender: Any?) {
        guard let window = main?.window, window.attachedSheet == nil else { return }
        let view = GesturesView { if let sheet = window.attachedSheet { window.endSheet(sheet) } }
        window.beginSheet(NSWindow(contentViewController: NSHostingController(rootView: view)))
    }

    private func makeMenu() -> NSMenu {
        let bar = NSMenu()
        func menu(_ title: String, _ items: [NSMenuItem]) -> NSMenu {
            let menu = NSMenu(title: title)
            menu.items = items
            let item = NSMenuItem()
            item.submenu = menu
            bar.addItem(item)
            return menu
        }
        func item(
            _ title: String, _ action: Selector?, _ key: String = "",
            _ modifiers: NSEvent.ModifierFlags = .command, target: AnyObject? = nil
        ) -> NSMenuItem {
            let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
            item.keyEquivalentModifierMask = modifiers
            item.target = target
            return item
        }
        let line = { NSMenuItem.separator() }
        let arrow = { (key: Int) in String(UnicodeScalar(UInt16(key))!) }

        let services = item("Services", nil)
        services.submenu = NSMenu()
        NSApp.servicesMenu = services.submenu
        var app = [item("About heft", #selector(NSApplication.orderFrontStandardAboutPanel(_:)))]
        if let controller = updater.controller {
            app.append(
                item(
                    "Check for Updates…", #selector(SPUStandardUpdaterController.checkForUpdates(_:)), target: controller))
        }
        app += [
            line(), item("Settings…", #selector(showSettings), ",", target: self),
            line(), services,
            line(), item("Hide heft", #selector(NSApplication.hide(_:)), "h"),
            item("Hide Others", #selector(NSApplication.hideOtherApplications(_:)), "h", [.command, .option]),
            item("Show All", #selector(NSApplication.unhideAllApplications(_:))),
            line(), item("Quit heft", #selector(NSApplication.terminate(_:)), "q"),
        ]
        _ = menu("heft", app)

        _ = menu("File", [
            item("Open", #selector(MainWindow.openItem), "o"),
            item("Quick Look", #selector(MainWindow.quickLookItem), "y"),
            item("Show in Finder", #selector(MainWindow.revealItem), "r", [.command, .shift]),
            item("Open in Terminal", #selector(MainWindow.openTerminal)),
            line(),
            item("Rescan", #selector(MainWindow.rescanAll), "r"),
            item("Rescan This Folder", #selector(MainWindow.rescanHere), "r", [.command, .option]),
            line(),
            item("Open Folder or Scan…", #selector(MainWindow.openScan), "o", [.command, .option]),
            item("Save Scan As…", #selector(MainWindow.saveScan), "s", [.command, .shift]),
            line(),
            item("Move to Trash…", #selector(MainWindow.trashItem), "\u{8}"),
            line(),
            item("Close Window", #selector(NSWindow.performClose(_:)), "w"),
        ])

        _ = menu("Edit", [
            item("Undo", Selector(("undo:")), "z"),
            item("Redo", Selector(("redo:")), "z", [.command, .shift]),
            line(),
            item("Cut", #selector(NSText.cut(_:)), "x"),
            item("Copy", #selector(NSText.copy(_:)), "c"),
            item("Copy as Pathname", #selector(MainWindow.copyPath), "c", [.command, .option]),
            item("Paste", #selector(NSText.paste(_:)), "v"),
            item("Select All", #selector(NSText.selectAll(_:)), "a"),
        ])

        _ = menu("View", [
            item("Zoom In", #selector(MainWindow.goIn), "+"),
            item("Zoom Out", #selector(MainWindow.goOut), "-"),
            line(),
            item("Hide Path Bar", #selector(MainWindow.togglePathBar), "p", [.command, .option]),
            item("Show Inspector", #selector(NSSplitViewController.toggleInspector(_:)), "i", [.command, .option]),
            line(),
            item("Enter Full Screen", #selector(NSWindow.toggleFullScreen(_:)), "f", [.command, .control]),
        ])

        _ = menu("Go", [
            item("Back", #selector(MainWindow.goBack), "["),
            item("Forward", #selector(MainWindow.goForward), "]"),
            item("Enclosing Folder", #selector(MainWindow.goOut), arrow(NSUpArrowFunctionKey)),
            item("Largest Inside", #selector(MainWindow.goIn), arrow(NSDownArrowFunctionKey)),
            line(),
            item("Top of This Place", #selector(MainWindow.goToTop), "t", [.command, .shift]),
            item("Home", #selector(MainWindow.goHome), "h", [.command, .shift]),
            item("All Disks", #selector(MainWindow.showDisks), "c", [.command, .shift]),
            line(),
            item("Go to Folder…", #selector(MainWindow.goToFolder), "g", [.command, .shift]),
        ])

        NSApp.windowsMenu = menu("Window", [
            item("Minimize", #selector(NSWindow.performMiniaturize(_:)), "m"),
            item("Zoom", #selector(NSWindow.performZoom(_:))),
        ])

        NSApp.helpMenu = menu("Help", [
            item("Gestures and Keys", #selector(showGestures), "?", target: self),
            item("heft Guide", #selector(showGuide), target: self),
        ])
        return bar
    }
}

/// What the trackpad and the plain keys do. The menus tell the rest.
struct GesturesView: View {
    var close: () -> Void

    private let rows = [
        ("Drag, or scroll with two fingers", "Move around the map"),
        ("Let go while moving", "It glides on; touch to stop it"),
        ("Click", "Go to that folder or file"),
        ("Pinch", "Go in or out, as far as your fingers do"),
        ("Double-tap with two fingers", "Go in; again, back out"),
        ("↑", "The folder around this one; at the top, all disks"),
        ("↓", "The largest thing in this one"),
        ("← →", "The next one around, or the next disk"),
        ("Return", "Open it in its app"),
        ("Space", "Quick Look"),
        ("Esc", "From all disks, back to where you were"),
    ]

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Gestures and Keys").font(.headline)
            Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 20, verticalSpacing: 8) {
                ForEach(rows, id: \.0) { row in
                    GridRow {
                        Text(row.0)
                        Text(row.1).foregroundStyle(.secondary)
                    }
                }
            }
            HStack {
                Spacer()
                Button("Done", action: close).keyboardShortcut(.defaultAction)
            }
        }
        .padding(20)
    }
}
