import AppKit
import HeftCore
import QuickLookUI
import SwiftUI
import UniformTypeIdentifiers

/// The window: the map with the path bar under it, the inspector beside it,
/// and everything the menus and the toolbar do.
@MainActor
final class MainWindow: NSWindowController, NSWindowDelegate, MapViewDelegate {
    let core: Core
    let scheme = SchemeFile()
    private let mapView: MapView
    private let model = Model()
    private let split = NSSplitViewController()
    private let pathBar = NSPathControl()
    private let pathBox = NSVisualEffectView()
    private let icons = PathIcons()
    private var pathBarHeight: NSLayoutConstraint!
    private var trail: [UInt32] = []
    private var shown: Shown?
    private var ways: Set<MapView.Way> = []
    private var toastEnd: DispatchWorkItem?
    private var accessTimer: Timer?
    private var thumbnailing: Task<Void, Never>?
    /// heft's own changes are noticed on disk too; what comes in until then
    /// is taken to be those.
    private var quietUntil = Date.distantPast
    private lazy var watcher = Watcher { [weak self] in
        guard let self, Date() > self.quietUntil else { return }
        self.model.changed = true
    }
    private let undoer = UndoManager()
    /// In a group, which doesn't have its buttons validated.
    private let history = (back: NSToolbarItem(itemIdentifier: .back), forward: NSToolbarItem(itemIdentifier: .forward))

    /// What decides how the window reads; it's only updated when this changes.
    private struct Shown: Equatable {
        var generation, current, here: UInt32
        var focus: Int64
        var inPicker, hasMap, scanning, busy: Bool
        var dark: Bool
    }

    init?(core: Core) {
        guard let mapView = MapView(core: core) else { return nil }
        self.core = core
        self.mapView = mapView
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1180, height: 780),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered, defer: false)
        super.init(window: window)
        window.title = "heft"
        window.minSize = NSSize(width: 640, height: 460)
        window.tabbingMode = .disallowed
        window.delegate = self
        window.toolbarStyle = .unified
        window.contentViewController = makeContent()
        window.setContentSize(NSSize(width: 1180, height: 780))
        let toolbar = NSToolbar(identifier: "main")
        toolbar.delegate = self
        toolbar.displayMode = .iconOnly
        window.toolbar = toolbar
        window.center()
        window.setFrameAutosaveName("main")
        window.initialFirstResponder = mapView

        mapView.delegate = self
        icons.onArrival = { [weak self] in
            guard let self else { return }
            self.updatePathBar(self.core.status)
            self.updateTitleIcon(self.core.status)
        }
        core.onNews = { [weak mapView] in mapView?.refresh() }
        model.run = { [weak self] in self?.run($0) }
        model.undo = { [weak self] in self?.undoer.undo() }
        model.dismissHint = { [weak self] in self?.retireHint() }
        model.giveAccess = { [weak self] in self?.askForAccess() }
        model.hint = !Preferences.hintSeen
        model.hasFullAccess = Files.hasFullDiskAccess
        scheme.onChange = { [weak self] in
            guard let self else { return }
            self.mapView.customPalette = self.scheme.palette
            self.shown = nil
            if let problem = self.scheme.problem { self.say("Map colors: \(problem)") }
        }
        scheme.follow(Preferences.scheme)
        core.setOpenBundles(Preferences.openBundles)
        let center = NSWorkspace.shared.notificationCenter
        for name in [
            NSWorkspace.didMountNotification, NSWorkspace.didUnmountNotification,
            NSWorkspace.didRenameVolumeNotification,
        ] {
            center.addObserver(self, selector: #selector(disksChanged), name: name, object: nil)
        }
    }

    required init?(coder: NSCoder) { fatalError("made in code") }

    private func makeContent() -> NSViewController {
        let content = NSViewController()
        let view = NSView()
        content.view = view
        let waiting = WaitingHost(rootView: WaitingView(model: model))
        let notes = NSHostingView(rootView: NotesView(model: model))
        pathBar.pathStyle = .standard
        pathBar.controlSize = .small
        pathBar.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        pathBar.focusRingType = .none
        pathBar.target = self
        pathBar.action = #selector(pathClicked)
        pathBar.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        pathBox.material = .titlebar
        pathBox.blendingMode = .withinWindow
        let line = NSBox()
        line.boxType = .separator
        for v in [mapView, waiting, notes, pathBox] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(v)
        }
        for v in [pathBar, line] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            pathBox.addSubview(v)
        }
        pathBarHeight = pathBox.heightAnchor.constraint(equalToConstant: 28)
        let safe = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            mapView.topAnchor.constraint(equalTo: view.topAnchor),
            mapView.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            mapView.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            mapView.bottomAnchor.constraint(equalTo: pathBox.topAnchor),
            waiting.topAnchor.constraint(equalTo: safe.topAnchor),
            waiting.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            waiting.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            waiting.bottomAnchor.constraint(equalTo: mapView.bottomAnchor),
            // Only as large as what it shows, so the map gets the rest.
            notes.centerXAnchor.constraint(equalTo: safe.centerXAnchor),
            notes.bottomAnchor.constraint(equalTo: mapView.bottomAnchor, constant: -16),
            notes.widthAnchor.constraint(lessThanOrEqualTo: safe.widthAnchor, constant: -32),
            pathBox.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            pathBox.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            pathBox.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            pathBarHeight,
            line.topAnchor.constraint(equalTo: pathBox.topAnchor),
            line.leadingAnchor.constraint(equalTo: pathBox.leadingAnchor),
            line.trailingAnchor.constraint(equalTo: pathBox.trailingAnchor),
            pathBar.centerYAnchor.constraint(equalTo: pathBox.centerYAnchor),
            pathBar.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 8),
            pathBar.trailingAnchor.constraint(lessThanOrEqualTo: safe.trailingAnchor, constant: -8),
        ])
        showPathBar(Preferences.showPathBar)

        let main = NSSplitViewItem(viewController: content)
        main.minimumThickness = 360
        let inspector = NSSplitViewItem(
            inspectorWithViewController: NSHostingController(rootView: InspectorView(model: model)))
        inspector.minimumThickness = 300
        inspector.maximumThickness = 400
        inspector.canCollapse = true
        split.addSplitViewItem(main)
        split.addSplitViewItem(inspector)
        split.splitView.autosaveName = "main"
        return split
    }

    private func showPathBar(_ show: Bool) {
        pathBarHeight.constant = show ? 28 : 0
        pathBox.isHidden = !show
    }

    /// Shows this Mac, beginning with a folder, or else Home.
    func start(at path: String? = nil) {
        core.addFolder("Home", path: Files.home)
        core.setDisks(Files.disks())
        core.go(toPath: path ?? Files.home)
        mapView.refresh()
    }

    /// Like `start`, but asks for Full Disk Access first, once.
    func welcome() {
        if Preferences.welcomed || model.hasFullAccess { return start() }
        askForAccess { [weak self] in
            Preferences.welcomed = true
            self?.start()
        }
    }

    private func askForAccess(then done: @escaping () -> Void = {}) {
        guard let window, window.attachedSheet == nil else { return }
        let finish = { [weak self] (granted: Bool) in
            guard let self, let sheet = window.attachedSheet else { return }
            self.accessTimer?.invalidate()
            window.endSheet(sheet)
            let again = granted && self.core.status.has_map
            self.model.hasFullAccess = granted
            done()
            if again { self.core.startOver() }
            self.mapView.refresh()
        }
        let view = WelcomeView(
            openSettings: { Files.openFullDiskAccessSettings() }, skip: { finish(false) })
        window.beginSheet(NSWindow(contentViewController: NSHostingController(rootView: view)))
        // macOS doesn't say when access is given.
        accessTimer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { _ in
            MainActor.assumeIsolated { if Files.hasFullDiskAccess { finish(true) } }
        }
    }

    /// Opens a folder, a file, or a saved scan.
    func open(_ url: URL) {
        if url.pathExtension.lowercased() == "json" {
            if let problem = core.openSaved(url.path) {
                alert("“\(url.lastPathComponent)” isn’t a saved scan heft can open.", problem)
            }
            undoer.removeAllActions()
        } else if core.status.saved {
            core.closeSaved()
            start(at: url.path)
        } else if core.status.place_count == 0 {
            start(at: url.path)
        } else {
            mapView.navigate { $0.go(toPath: url.path) }
        }
        mapView.refresh()
    }

    @objc private func disksChanged() {
        guard core.status.place_count > 0 else { return }
        core.setDisks(Files.disks())
        mapView.refresh()
    }

    func bundlesChanged() {
        core.setOpenBundles(Preferences.openBundles)
        core.startOver()
        mapView.refresh()
    }

    func mapDidDraw(_ map: MapView) {
        while let event = core.nextEvent() { tell(event) }
        let s = core.status
        let now = Shown(
            generation: s.generation, current: s.current, here: s.here, focus: s.focus,
            inPicker: s.in_picker, hasMap: s.has_map, scanning: s.scanning, busy: s.busy,
            dark: map.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua)
        guard now != shown, let window else { return }
        if now.busy { quietUntil = .distantFuture }
        if shown?.busy == true && !now.busy {
            quietUntil = Date().addingTimeInterval(2)
            model.changed = false
        }
        if shown?.current != now.current || shown?.here != now.here { model.changed = false }
        shown = now
        model.palette = map.customPalette ?? (now.dark ? .dark : .light)
        let here = core.place(Int(s.here))
        model.waiting = nil
        if !s.in_picker && !s.has_map, let here {
            model.waiting = here.problem.isEmpty ? .scanning(here.name) : .failed(here.name, here.problem)
        }
        let subject = s.in_picker ? pickerSubject(Int(s.focus)) : itemSubject(s, here)
        if model.subject?.path != subject?.path { model.preview = nil }
        model.subject = subject
        window.title = subject?.name ?? here?.name ?? "heft"
        window.subtitle = subtitle(s, subject)
        updatePathBar(s)
        window.toolbar?.validateVisibleItems()
        history.back.isEnabled = s.can_go_back
        history.forward.isEnabled = s.can_go_forward
    }

    private func subtitle(_ s: HeftStatus, _ subject: Model.Subject?) -> String {
        if s.busy { return "Rescanning…" }
        if s.scanning && !s.in_picker {
            guard s.has_map, let root = core.item(0) else { return "Scanning…" }
            return "Scanning… \(Format.files(root.raw.files)) so far"
        }
        let size = subject.map { $0.size > 0 ? Format.bytes($0.size) : "" } ?? ""
        return s.saved ? (size.isEmpty ? "Saved scan" : "\(size) — Saved scan") : size
    }

    private func itemSubject(_ s: HeftStatus, _ here: Core.Place?) -> Model.Subject? {
        guard s.has_map, let item = core.item(s.current) else {
            return here.map { Model.Subject(name: $0.name, path: $0.path) }
        }
        let raw = item.raw
        var subject = Model.Subject(name: item.name, path: core.path(s.current), size: raw.size)
        if raw.parent_size > 0 {
            subject.note =
                "\(Format.percent(Double(raw.size) / Double(raw.parent_size))) of \(item.parentName)"
        }
        subject.isFolder = raw.is_folder
        if raw.is_folder {
            subject.facts = [Format.files(raw.files)]
            if raw.mount_point { subject.facts = ["Another disk, not scanned here"] }
            subject.categories = item.categories
            subject.incomplete = raw.unreadable
        } else {
            subject.category = Category(rawValue: Int(raw.category))
            subject.facts = ["Modified \(Format.date(raw.modified))"]
        }
        subject.actions = actions(for: raw, saved: s.saved)
        return subject
    }

    /// A saved scan describes some other machine's files, so there's nothing
    /// to open here.
    private func actions(for raw: HeftItem, saved: Bool) -> [Model.Action] {
        if saved { return [.copyPath] }
        var actions: [Model.Action] = raw.is_folder ? [.reveal] : [.open, .quickLook, .reveal]
        actions += [.terminal, .copyPath]
        if raw.is_folder { actions.append(.rescan) }
        if !raw.is_root { actions.append(.trash) }
        return actions
    }

    private func pickerSubject(_ focus: Int) -> Model.Subject? {
        guard let place = core.place(focus) else {
            var (total, used, count) = (UInt64(0), UInt64(0), 0)
            for i in 0..<Int(core.status.place_count) {
                guard let p = core.place(i), p.raw.has_space else { continue }
                (total, used, count) = (total + p.raw.total, used + p.raw.used, count + 1)
            }
            var subject = Model.Subject(name: "This Mac", size: used)
            if total > 0 {
                subject.note = "used of \(Format.bytes(total)) on \(count == 1 ? "1 disk" : "\(count) disks")"
                subject.fullness = Double(used) / Double(total)
            }
            return subject
        }
        let raw = place.raw
        var subject = Model.Subject(name: place.name, path: place.path, size: raw.used)
        if raw.has_space {
            subject.note = "used of \(Format.bytes(raw.total))"
            subject.facts = ["\(Format.bytes(raw.total - min(raw.used, raw.total))) available"]
            subject.fullness = Double(raw.used) / Double(max(raw.total, 1))
        }
        if raw.scanning {
            subject.facts.append("Scanning…")
        } else if !place.problem.isEmpty {
            subject.facts.append(place.problem)
        } else if !raw.scanned {
            subject.facts.append("Not scanned yet")
        }
        subject.categories = place.categories
        subject.actions = core.status.saved ? [.enter, .copyPath] : [.enter, .reveal, .terminal, .copyPath]
        return subject
    }

    private func updatePathBar(_ s: HeftStatus) {
        trail = s.in_picker || !s.has_map ? [] : core.trail
        var items: [NSPathControlItem] = []
        let first = NSPathControlItem()
        first.title = "This Mac"
        first.image = icons.computer
        items.append(first)
        for node in trail {
            guard let item = core.item(node) else { continue }
            let part = NSPathControlItem()
            part.title = item.name
            part.image = icon(for: item)
            items.append(part)
        }
        pathBar.pathItems = items
    }

    /// The icon for the kind of file; asking for a file's own at every step
    /// would read the disk while the map moves.
    private func icon(for item: Core.Item) -> NSImage {
        let ext = (item.name as NSString).pathExtension
        var type = item.raw.is_folder ? UTType.folder : UTType(filenameExtension: ext) ?? .data
        if item.raw.is_root {
            type = item.name == "Home" ? .folder : .volume
        }
        return icons.kind(type)
    }

    /// The icon beside the title, which can be dragged and shows the path.
    private func updateTitleIcon(_ s: HeftStatus) {
        // macOS draws it right away, however long it has to wait for it.
        guard icons.arrive else { return }
        window?.representedURL = s.in_picker || s.saved ? nil : currentURL
        // The title would otherwise be the file's name.
        if let name = model.subject?.name { window?.title = name }
    }

    func mapDidSettle(_ map: MapView) {
        let s = core.status
        let url = currentURL
        updateTitleIcon(s)
        map.setAccessibilityValue(model.subject.map { "\($0.name), \(Format.bytes($0.size)), \($0.note)" })
        NSAccessibility.post(element: map, notification: .valueChanged)
        if s.in_picker || s.saved || !s.has_map || s.scanning {
            watcher.watch(nil)
        } else if let url, let item = core.item(s.current) {
            watcher.watch(item.raw.is_folder ? url.path : url.deletingLastPathComponent().path)
        }
        if QLPreviewPanel.sharedPreviewPanelExists(), QLPreviewPanel.shared().isVisible {
            QLPreviewPanel.shared().reloadData()
        }
        loadPreview(s, url)
    }

    private func loadPreview(_ s: HeftStatus, _ url: URL?) {
        guard let url, !s.in_picker, !s.saved, let item = core.item(s.current), !item.raw.is_folder,
            model.preview == nil
        else { return }
        thumbnailing?.cancel()
        let scale = window?.backingScaleFactor ?? 2
        thumbnailing = Task {
            let image = await Files.thumbnail(url, size: CGSize(width: 300, height: 200), scale: scale)
            if !Task.isCancelled, model.subject?.path == url.path { model.preview = image }
        }
    }

    private func say(_ text: String, undoes: Bool = false, busy: Bool = false) {
        toastEnd?.cancel()
        let toast = Model.Toast(text: text, undoes: undoes, busy: busy)
        model.toast = toast
        NSAccessibility.post(
            element: window as Any, notification: .announcementRequested,
            userInfo: [.announcement: text, .priority: NSAccessibilityPriorityLevel.medium.rawValue])
        if busy { return }
        let end = DispatchWorkItem { [weak self] in
            if self?.model.toast == toast { self?.model.toast = nil }
        }
        toastEnd = end
        DispatchQueue.main.asyncAfter(deadline: .now() + (undoes ? 10 : 4), execute: end)
    }

    private func tell(_ event: Core.Event) {
        switch event {
        case .rescanned(let name, let change):
            let size = Format.bytes(change.magnitude)
            say(
                change.magnitude < 1_000_000
                    ? "Rescanned “\(name)”: nothing much changed"
                    : "Rescanned “\(name)”: \(size) \(change > 0 ? "more" : "less")")
        case .rescanFailed(let name, let why): say("Couldn’t rescan “\(name)”: \(why)")
        case .notInScan(let name): say("“\(name)” isn’t in the last scan. Rescan to see it.")
        }
    }

    private func alert(_ message: String, _ detail: String) {
        guard let window else { return }
        let alert = NSAlert()
        alert.messageText = message
        alert.informativeText = detail
        alert.beginSheetModal(for: window)
    }

    func map(_ map: MapView, didTry way: MapView.Way) {
        guard model.hint else { return }
        ways.insert(way)
        if ways.count >= 2 { retireHint() }
    }

    private func retireHint() {
        model.hint = false
        Preferences.hintSeen = true
    }

    /// What the actions act on: under the crosshair, or in the picker the
    /// place in the middle or under the pointer.
    private var currentURL: URL? {
        let s = core.status
        if s.in_picker { return core.place(Int(s.focus)).map { URL(fileURLWithPath: $0.path) } }
        return s.has_map ? URL(fileURLWithPath: core.path(s.current)) : nil
    }

    private func run(_ action: Model.Action) {
        let s = core.status
        if action == .enter, s.focus >= 0 { return mapView.navigate { $0.enter(Int(s.focus)) } }
        guard let url = currentURL else { return }
        run(action, on: url)
    }

    private func run(_ action: Model.Action, on url: URL) {
        switch action {
        case .open:
            NSWorkspace.shared.open(url, configuration: NSWorkspace.OpenConfiguration()) { [weak self] _, error in
                guard let error else { return }
                DispatchQueue.main.async { self?.say(error.localizedDescription) }
            }
        case .enter: mapView.navigate { $0.go(toPath: url.path) }
        case .quickLook: toggleQuickLook()
        case .reveal: NSWorkspace.shared.activateFileViewerSelecting([url])
        case .terminal: Files.openTerminal(at: url)
        case .copyPath:
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(url.path, forType: .string)
            say("Path copied")
        case .rescan: rescan(url)
        case .trash: confirmTrash(url)
        }
    }

    private func rescan(_ url: URL) {
        let item = core.status
        // For a file, the folder it's in.
        let isFile = url == currentURL && core.item(item.current)?.raw.is_folder == false
        core.rescan(isFile ? url.deletingLastPathComponent().path : url.path)
        mapView.refresh()
    }

    /// Asks before moving anything to the Trash. Return doesn't confirm, so
    /// it can't happen on reflex.
    private func confirmTrash(_ url: URL, _ details: Core.Item? = nil) {
        guard let window, !core.status.saved else { return }
        if core.status.scanning { return say("That can wait until the scan is done") }
        if let reason = Files.reasonToKeep(url.path) {
            return alert("“\(url.lastPathComponent)” stays where it is.", reason)
        }
        let item = details ?? core.item(core.status.current)
        let alert = NSAlert()
        alert.messageText = "Move “\(url.lastPathComponent)” to the Trash?"
        var what = item.map { Format.bytes($0.raw.size) } ?? ""
        if let item, item.raw.is_folder { what += ", \(Format.files(item.raw.files))" }
        alert.informativeText =
            "\(what). You can get it back until you empty the Trash, which is also when its space becomes free."
        alert.addButton(withTitle: "Move to Trash").hasDestructiveAction = true
        alert.addButton(withTitle: "Cancel")
        alert.buttons[0].keyEquivalent = ""
        alert.beginSheetModal(for: window) { [weak self] answer in
            if answer == .alertFirstButtonReturn { self?.trash(url) }
        }
    }

    private func trash(_ url: URL) {
        let name = url.lastPathComponent
        quietUntil = .distantFuture
        say("Moving “\(name)” to the Trash…", busy: true)
        Task {
            defer { quietUntil = Date().addingTimeInterval(3) }
            do {
                let trashed = try await Files.trash(url)
                core.removed(url.path)
                mapView.refresh()
                if let trashed {
                    undoer.registerUndo(withTarget: self) { $0.putBack(trashed, to: url) }
                    undoer.setActionName("Move to Trash")
                }
                say("Moved “\(name)” to the Trash", undoes: trashed != nil)
            } catch {
                model.toast = nil
                alert("“\(name)” couldn’t be moved to the Trash.", error.localizedDescription)
            }
        }
    }

    private func putBack(_ trashed: URL, to original: URL) {
        let name = original.lastPathComponent
        quietUntil = .distantFuture
        Task {
            defer { quietUntil = Date().addingTimeInterval(3) }
            do {
                try await Files.putBack(trashed, to: original)
                core.restored(original.path)
                mapView.refresh()
                say("Put “\(name)” back")
            } catch {
                model.toast = nil
                alert("“\(name)” couldn’t be put back.", error.localizedDescription)
            }
        }
    }

    /// One window, so closing it is leaving.
    func windowWillClose(_ notification: Notification) { NSApp.terminate(nil) }

    func windowWillReturnUndoManager(_ window: NSWindow) -> UndoManager? { undoer }

    func mapWantsToOpen(_ map: MapView) { run(core.status.in_picker ? .enter : .open) }

    func mapWantsQuickLook(_ map: MapView) { toggleQuickLook() }

    func map(_ map: MapView, didReceive files: [URL]) {
        if let file = files.first { open(file) }
    }

    /// A menu item that knows what it's for: the map may have changed under
    /// the menu by the time something is chosen.
    private func item(_ title: String, _ symbol: String, _ act: @escaping () -> Void) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: #selector(chosen), keyEquivalent: "")
        item.target = self
        item.image = NSImage(systemSymbolName: symbol, accessibilityDescription: nil)
        item.representedObject = act
        return item
    }

    @objc private func chosen(_ sender: NSMenuItem) { (sender.representedObject as? () -> Void)?() }

    func map(_ map: MapView, menuFor node: Int) -> NSMenu? {
        let menu = NSMenu()
        let s = core.status
        let actions: [Model.Action]
        let url: URL
        var details: Core.Item?
        if s.in_picker {
            guard let place = core.place(node) else { return nil }
            url = URL(fileURLWithPath: place.path)
            menu.addItem(item("Look Inside", Model.Action.enter.symbol) { [weak self] in
                self?.mapView.navigate { $0.enter(node) }
            })
            actions = s.saved ? [.copyPath] : [.reveal, .terminal, .copyPath]
        } else {
            guard let entry = core.item(UInt32(node)) else { return nil }
            details = entry
            url = URL(fileURLWithPath: core.path(UInt32(node)))
            if node != Int(s.current) {
                menu.addItem(item("Go Here", "scope") { [weak self] in
                    self?.mapView.navigate { $0.go(toPath: url.path) }
                })
            }
            // Quick Look shows what's under the crosshair.
            actions = self.actions(for: entry.raw, saved: s.saved)
                .filter { $0 != .quickLook || node == Int(s.current) }
        }
        for action in actions {
            if action == .trash { menu.addItem(.separator()) }
            menu.addItem(item(action.label, action.symbol) { [weak self] in
                if action == .trash {
                    self?.confirmTrash(url, details)
                } else if action == .rescan {
                    self?.core.rescan(url.path)
                    self?.mapView.refresh()
                } else {
                    self?.run(action, on: url)
                }
            })
            if action == .open { menu.addItem(openWith(url)) }
        }
        return menu
    }

    private func openWith(_ url: URL) -> NSMenuItem {
        let parent = NSMenuItem(title: "Open With", action: nil, keyEquivalent: "")
        parent.image = NSImage(systemSymbolName: "square.grid.2x2", accessibilityDescription: nil)
        let menu = NSMenu()
        let preferred = NSWorkspace.shared.urlForApplication(toOpen: url)
        let others = NSWorkspace.shared.urlsForApplications(toOpen: url).filter { $0 != preferred }
        let name = { (app: URL) in FileManager.default.displayName(atPath: app.path) }
        for app in [preferred].compactMap({ $0 }) + others.sorted(by: { name($0) < name($1) }) {
            let title = app == preferred ? "\(name(app)) (default)" : name(app)
            let entry = item(title, "app") {
                NSWorkspace.shared.open(
                    [url], withApplicationAt: app, configuration: NSWorkspace.OpenConfiguration())
            }
            let icon = NSWorkspace.shared.icon(forFile: app.path)
            icon.size = NSSize(width: 16, height: 16)
            entry.image = icon
            menu.addItem(entry)
            if app == preferred && !others.isEmpty { menu.addItem(.separator()) }
        }
        if menu.items.isEmpty { menu.addItem(withTitle: "No Apps", action: nil, keyEquivalent: "") }
        parent.submenu = menu
        return parent
    }
}

extension MainWindow: NSMenuItemValidation, NSToolbarItemValidation {
    @objc func goBack(_ sender: Any?) { mapView.navigate { $0.move(HeftMoveBack) } }
    @objc func goForward(_ sender: Any?) { mapView.navigate { $0.move(HeftMoveForward) } }
    @objc func goOut(_ sender: Any?) { mapView.navigate { $0.move(HeftMoveOut) } }
    @objc func goIn(_ sender: Any?) { mapView.navigate { $0.move(HeftMoveIn) } }
    @objc func goToTop(_ sender: Any?) { mapView.navigate { $0.move(HeftMoveTop) } }

    @objc func goHome(_ sender: Any?) { open(URL(fileURLWithPath: Files.home)) }

    @objc func showDisks(_ sender: Any?) {
        let inPicker = core.status.in_picker
        mapView.navigate { $0.move(inPicker ? HeftMoveLeavePicker : HeftMovePicker) }
    }

    @objc func goToFolder(_ sender: Any?) {
        guard let window, window.attachedSheet == nil else { return }
        var base = currentURL
        if !core.status.in_picker, core.item(core.status.current)?.raw.is_folder == false {
            base = base?.deletingLastPathComponent()
        }
        let close = { if let sheet = window.attachedSheet { window.endSheet(sheet) } }
        let view = GoToView(
            base: base?.path ?? Files.home,
            go: { [weak self] path in
                close()
                self?.open(URL(fileURLWithPath: path))
            }, cancel: close)
        window.beginSheet(NSWindow(contentViewController: NSHostingController(rootView: view)))
    }

    @objc func openItem(_ sender: Any?) { mapWantsToOpen(mapView) }
    @objc func revealItem(_ sender: Any?) { run(.reveal) }
    @objc func quickLookItem(_ sender: Any?) { toggleQuickLook() }
    @objc func openTerminal(_ sender: Any?) { run(.terminal) }
    @objc func copyPath(_ sender: Any?) { run(.copyPath) }
    @objc func trashItem(_ sender: Any?) { run(.trash) }

    /// The file itself, to paste in the Finder, and its path, to paste as text.
    @objc func copy(_ sender: Any?) {
        guard let url = currentURL else { return }
        NSPasteboard.general.clearContents()
        let item = NSPasteboardItem()
        if !core.status.saved { item.setString(url.absoluteString, forType: .fileURL) }
        item.setString(url.path, forType: .string)
        NSPasteboard.general.writeObjects([item])
    }

    @objc func rescanAll(_ sender: Any?) {
        guard let place = core.place(Int(core.status.here)) else { return }
        core.rescan(place.path)
        mapView.refresh()
    }

    @objc func rescanHere(_ sender: Any?) { run(.rescan) }

    @objc func openScan(_ sender: Any?) {
        guard let window else { return }
        let panel = NSOpenPanel()
        panel.message = "Choose a folder, or a scan saved by heft or heft-scan"
        panel.canChooseDirectories = true
        panel.allowedContentTypes = [.json, .folder]
        panel.beginSheetModal(for: window) { [weak self] answer in
            if answer == .OK, let url = panel.url { self?.open(url) }
        }
    }

    @objc func saveScan(_ sender: Any?) {
        guard let window, let place = core.place(Int(core.status.here)) else { return }
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.json]
        panel.nameFieldStringValue = "\(place.name) scan"
        panel.message = "The scan holds the names and sizes of all files in “\(place.name)”."
        panel.beginSheetModal(for: window) { [weak self] answer in
            guard answer == .OK, let url = panel.url, let problem = self?.core.save(to: url.path) else { return }
            self?.alert("The scan couldn’t be saved.", problem)
        }
    }

    @objc func togglePathBar(_ sender: Any?) {
        Preferences.showPathBar.toggle()
        showPathBar(Preferences.showPathBar)
    }

    @objc func pathClicked(_ sender: NSPathControl) {
        guard let clicked = sender.clickedPathItem,
            let index = sender.pathItems.firstIndex(where: { $0 === clicked || $0.isEqual(clicked) })
        else { return }
        if index == 0 {
            mapView.navigate { $0.move(HeftMovePicker) }
        } else if trail.indices.contains(index - 1) {
            let node = trail[index - 1]
            mapView.navigate { $0.go(to: node) }
        }
    }

    func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        if menuItem.action == #selector(togglePathBar) {
            menuItem.title = Preferences.showPathBar ? "Hide Path Bar" : "Show Path Bar"
        }
        return isPossible(menuItem.action)
    }

    func validateToolbarItem(_ item: NSToolbarItem) -> Bool { isPossible(item.action) }

    private func isPossible(_ action: Selector?) -> Bool {
        if window?.attachedSheet != nil { return false }
        let s = core.status
        let item = s.has_map && !s.in_picker ? core.item(s.current)?.raw : nil
        switch action {
        case #selector(goBack): return s.can_go_back
        case #selector(goForward): return s.can_go_forward
        case #selector(goOut), #selector(goToTop): return item != nil
        case #selector(goIn): return item != nil || s.focus >= 0
        case #selector(showDisks): return s.has_map
        case #selector(openItem): return (item != nil && !s.saved) || s.focus >= 0
        case #selector(revealItem), #selector(openTerminal):
            return !s.saved && (item != nil || s.focus >= 0)
        case #selector(quickLookItem): return item != nil && !s.saved
        case #selector(copy(_:)), #selector(copyPath): return item != nil || s.focus >= 0
        case #selector(trashItem): return item?.is_root == false && !s.saved && !s.scanning
        case #selector(rescanAll), #selector(rescanHere):
            return item != nil && !s.saved && !s.scanning && !s.busy
        case #selector(saveScan): return s.has_map && !s.scanning
        default: return true
        }
    }
}

extension NSToolbarItem.Identifier {
    fileprivate static let back = NSToolbarItem.Identifier("back")
    fileprivate static let forward = NSToolbarItem.Identifier("forward")
    fileprivate static let history = NSToolbarItem.Identifier("history")
    fileprivate static let disks = NSToolbarItem.Identifier("disks")
    fileprivate static let rescan = NSToolbarItem.Identifier("rescan")
}

extension MainWindow: NSToolbarDelegate {
    func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        [.history, .disks, .flexibleSpace, .rescan, .inspectorTrackingSeparator, .flexibleSpace, .toggleInspector]
    }

    func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        toolbarDefaultItemIdentifiers(toolbar)
    }

    func toolbar(
        _ toolbar: NSToolbar, itemForItemIdentifier id: NSToolbarItem.Identifier,
        willBeInsertedIntoToolbar flag: Bool
    ) -> NSToolbarItem? {
        func button(
            _ item: NSToolbarItem, _ label: String, _ symbol: String, _ tip: String, _ action: Selector
        ) -> NSToolbarItem {
            item.label = label
            item.toolTip = tip
            item.image = NSImage(systemSymbolName: symbol, accessibilityDescription: label)
            item.isBordered = true
            item.target = self
            item.action = action
            return item
        }
        switch id {
        case .history:
            let group = NSToolbarItemGroup(itemIdentifier: id)
            group.subitems = [
                button(history.back, "Back", "chevron.left", "Back", #selector(goBack)),
                button(history.forward, "Forward", "chevron.right", "Forward", #selector(goForward)),
            ]
            for item in group.subitems {
                item.autovalidates = false
                item.isEnabled = false
            }
            group.label = "Back/Forward"
            group.isNavigational = true
            return group
        case .disks:
            let item = button(
                NSToolbarItem(itemIdentifier: id), "Disks", "externaldrive", "Show all disks",
                #selector(showDisks))
            item.isNavigational = true
            return item
        case .rescan:
            return button(
                NSToolbarItem(itemIdentifier: id), "Rescan", "arrow.clockwise", "Scan this place again",
                #selector(rescanAll))
        default: return nil
        }
    }
}

extension MainWindow: QLPreviewPanelDataSource, QLPreviewPanelDelegate {
    private func toggleQuickLook() {
        guard !core.status.in_picker, !core.status.saved, let panel = QLPreviewPanel.shared() else { return }
        if panel.isVisible { panel.orderOut(nil) } else { panel.makeKeyAndOrderFront(nil) }
    }

    override func acceptsPreviewPanelControl(_ panel: QLPreviewPanel!) -> Bool { true }

    override func beginPreviewPanelControl(_ panel: QLPreviewPanel!) {
        panel.dataSource = self
        panel.delegate = self
    }

    override func endPreviewPanelControl(_ panel: QLPreviewPanel!) {
        panel.dataSource = nil
        panel.delegate = nil
    }

    nonisolated func numberOfPreviewItems(in panel: QLPreviewPanel!) -> Int {
        MainActor.assumeIsolated { currentURL == nil ? 0 : 1 }
    }

    nonisolated func previewPanel(_ panel: QLPreviewPanel!, previewItemAt index: Int) -> QLPreviewItem! {
        MainActor.assumeIsolated { currentURL as NSURL? }
    }

    /// The arrow keys go on moving the map while the panel is open.
    nonisolated func previewPanel(_ panel: QLPreviewPanel!, handle event: NSEvent!) -> Bool {
        MainActor.assumeIsolated {
            guard event.type == .keyDown, let key = event.specialKey,
                [.upArrow, .downArrow, .leftArrow, .rightArrow].contains(key)
            else { return false }
            mapView.keyDown(with: event)
            return true
        }
    }
}
