import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// What the person chose, kept in the user defaults.
enum Preferences {
    static let defaults = UserDefaults.standard

    static var hintSeen: Bool {
        get { defaults.bool(forKey: "hintSeen") }
        set { defaults.set(newValue, forKey: "hintSeen") }
    }
    static var welcomed: Bool {
        get { defaults.bool(forKey: "welcomed") }
        set { defaults.set(newValue, forKey: "welcomed") }
    }
    static var showPathBar: Bool {
        get { defaults.object(forKey: "showPathBar") as? Bool ?? true }
        set { defaults.set(newValue, forKey: "showPathBar") }
    }
    static var openBundles: Bool {
        get { defaults.bool(forKey: "openBundles") }
        set { defaults.set(newValue, forKey: "openBundles") }
    }
    /// "light", "dark", or nothing to follow the system.
    static var appearance: String {
        get { defaults.string(forKey: "appearance") ?? "" }
        set { defaults.set(newValue, forKey: "appearance") }
    }
    /// A base16 scheme for the map, or nothing for heft's own colors.
    static var scheme: String {
        get { defaults.string(forKey: "scheme") ?? "" }
        set { defaults.set(newValue, forKey: "scheme") }
    }

    static func applyAppearance() {
        let names: [String: NSAppearance.Name] = ["light": .aqua, "dark": .darkAqua]
        NSApp.appearance = names[appearance].flatMap(NSAppearance.init(named:))
    }
}

/// Follows a color scheme file while heft runs, so a tool that switches
/// schemes by rewriting it switches heft too. A look once a second at its
/// date also catches editors that replace the file.
@MainActor
final class SchemeFile {
    private(set) var palette: Palette?
    private(set) var problem: String?
    var onChange: () -> Void = {}
    private var date: Date?
    private var path = ""
    private var timer: Timer?

    func follow(_ path: String) {
        self.path = path
        timer?.invalidate()
        timer = nil
        date = nil
        (palette, problem) = (nil, nil)
        if !path.isEmpty {
            read()
            timer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated { self?.look() }
            }
            timer?.tolerance = 0.5
        }
        onChange()
    }

    private func modified() -> Date? {
        (try? FileManager.default.attributesOfItem(atPath: path))?[.modificationDate] as? Date
    }

    private func look() {
        guard modified() != date else { return }
        read()
        onChange()
    }

    /// Keeps the last colors that worked while the file has a problem.
    private func read() {
        date = modified()
        if let text = try? String(contentsOfFile: path, encoding: .utf8) {
            if let new = Palette(base16: text) {
                (palette, problem) = (new, nil)
            } else {
                problem = "This file isn’t a complete base16 scheme."
            }
        } else {
            problem = "This file can’t be read."
        }
    }
}

struct SettingsView: View {
    let updater: Updater
    let scheme: SchemeFile
    var openBundlesChanged: () -> Void
    @AppStorage("appearance") private var appearance = ""
    @AppStorage("openBundles") private var openBundles = false
    @AppStorage("scheme") private var schemePath = ""
    @State private var checks = false
    @State private var problem: String?

    var body: some View {
        Form {
            Section {
                Picker("Appearance", selection: $appearance) {
                    Text("Automatic").tag("")
                    Text("Light").tag("light")
                    Text("Dark").tag("dark")
                }
                .onChange(of: appearance) { Preferences.applyAppearance() }
                LabeledContent {
                    if !schemePath.isEmpty { Button("Use heft’s Own") { use("") } }
                    Button("Choose…", action: choose)
                } label: {
                    Text("Map colors")
                    if let problem {
                        Text(problem).foregroundStyle(.red)
                    } else {
                        Text(
                            schemePath.isEmpty
                                ? "heft’s own, or a base16 color scheme"
                                : (schemePath as NSString).lastPathComponent)
                    }
                }
            }
            Section {
                Toggle(isOn: $openBundles) {
                    Text("Look inside apps and libraries")
                    Text("Shows what’s in apps, photo libraries and other packages. Scans again.")
                }
                .onChange(of: openBundles) { openBundlesChanged() }
            }
            if updater.controller != nil {
                Section {
                    Toggle("Check for updates automatically", isOn: $checks)
                        .onChange(of: checks) { updater.checksAutomatically = checks }
                }
            }
        }
        .formStyle(.grouped)
        .frame(width: 460)
        .fixedSize()
        .onAppear {
            checks = updater.checksAutomatically
            problem = scheme.problem
        }
    }

    private func choose() {
        let panel = NSOpenPanel()
        panel.message = "Choose a base16 color scheme (YAML or JSON)"
        panel.allowedContentTypes = [.yaml, .json]
        if panel.runModal() == .OK, let url = panel.url { use(url.path) }
    }

    private func use(_ path: String) {
        schemePath = path
        scheme.follow(path)
        problem = scheme.problem
    }
}
