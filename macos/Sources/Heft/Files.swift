import AppKit
import Darwin
import QuickLookThumbnailing

/// The rest of the Mac: disks, access to folders, the Trash, other apps.
enum Files {
    static var home: String { FileManager.default.homeDirectoryForCurrentUser.path }

    /// The disks a person would recognize. Network volumes aren't scanned,
    /// and read-only ones (installers) have no room to make.
    static func disks() -> [Core.Disk] {
        let keys: Set<URLResourceKey> = [
            .volumeLocalizedNameKey, .volumeTotalCapacityKey, .volumeAvailableCapacityKey,
            .volumeAvailableCapacityForImportantUsageKey, .volumeIsLocalKey, .volumeIsReadOnlyKey,
            .volumeIsRootFileSystemKey,
        ]
        let urls = FileManager.default.mountedVolumeURLs(
            includingResourceValuesForKeys: Array(keys), options: .skipHiddenVolumes)
        return (urls ?? []).compactMap { url in
            guard let v = try? url.resourceValues(forKeys: keys), v.volumeIsLocal == true,
                let total = v.volumeTotalCapacity, total > 0
            else { return nil }
            let root = v.volumeIsRootFileSystem == true
            if v.volumeIsReadOnly == true && !root { return nil }
            // As the Finder counts it: what macOS would clear out by itself
            // is free. Disks that don't know that say 0.
            let important = Int(v.volumeAvailableCapacityForImportantUsage ?? 0)
            let free = min(important > 0 ? important : v.volumeAvailableCapacity ?? 0, total)
            return Core.Disk(
                name: v.volumeLocalizedName ?? url.lastPathComponent, path: url.path,
                total: UInt64(total), used: UInt64(total - free))
        }
    }

    /// Whether heft has Full Disk Access. There's no way to ask, so this
    /// tries a file only it can open; trying also puts heft in the list in
    /// System Settings.
    static var hasFullDiskAccess: Bool {
        let file = open(home + "/Library/Application Support/com.apple.TCC/TCC.db", O_RDONLY)
        if file >= 0 { close(file) }
        return file >= 0
    }

    static func openFullDiskAccessSettings() {
        NSWorkspace.shared.open(
            URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")!)
    }

    /// Listing a folder that's only in iCloud would download its contents
    /// list; heft measures this Mac's disk and leaves those where they are.
    static func leaveCloudFilesInTheCloud() {
        setiopolicy_np(
            IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES, IOPOL_SCOPE_PROCESS,
            IOPOL_MATERIALIZE_DATALESS_FILES_OFF)
    }

    static func isInCloudOnly(_ path: String) -> Bool {
        var info = stat()
        return lstat(path, &info) == 0 && info.st_flags & UInt32(SF_DATALESS) != 0
    }

    /// Why something shouldn't go to the Trash, if it shouldn't. macOS has
    /// the last word; this says no early, and in plain words.
    static func reasonToKeep(_ path: String, home: String = Files.home) -> String? {
        let inside = { (folder: String) in path.hasPrefix(folder + "/") }
        if path == home || path == "/" || (inside("/Volumes") && path.split(separator: "/").count == 2) {
            return "It’s a whole disk or home folder, not something in one."
        }
        if inside(home + "/.Trash") || path == home + "/.Trash" || path.contains("/.Trashes/") {
            return "It’s in the Trash already. Empty the Trash in the Finder to free its space."
        }
        let own = ["Library", "Desktop", "Documents", "Downloads", "Movies", "Music", "Pictures", "Public"]
        if own.contains(where: { path == home + "/" + $0 }) {
            return "macOS needs this folder. You can move things inside it to the Trash."
        }
        if inside(home) || inside("/Volumes") || inside("/Applications") || inside("/Users/Shared") {
            return nil
        }
        return "heft only moves things inside your home folder, Applications, or another disk."
    }

    /// Moves an item to the Trash; returns where it is now.
    static func trash(_ url: URL) async throws -> URL? {
        try await Task.detached {
            var now: NSURL?
            try FileManager.default.trashItem(at: url, resultingItemURL: &now)
            return now as URL?
        }.value
    }

    static func putBack(_ trashed: URL, to original: URL) async throws {
        try await Task.detached { try FileManager.default.moveItem(at: trashed, to: original) }.value
    }

    /// Opens a folder in Terminal, or the folder a file is in.
    static func openTerminal(at url: URL) {
        guard let terminal = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.Terminal")
        else { return }
        let folder = url.hasDirectoryPath && !NSWorkspace.shared.isFilePackage(atPath: url.path)
        NSWorkspace.shared.open(
            [folder ? url : url.deletingLastPathComponent()], withApplicationAt: terminal,
            configuration: NSWorkspace.OpenConfiguration())
    }

    /// A picture of a file as Quick Look sees it, if it has more than an icon.
    static func thumbnail(_ url: URL, size: CGSize, scale: CGFloat) async -> NSImage? {
        if isInCloudOnly(url.path) { return nil }
        let request = QLThumbnailGenerator.Request(
            fileAt: url, size: size, scale: scale, representationTypes: .thumbnail)
        return try? await QLThumbnailGenerator.shared.generateBestRepresentation(for: request).nsImage
    }
}

/// Notices changes made outside heft in a folder and the folders in it.
/// Deeper ones happen all the time, and wouldn't mean much here.
final class Watcher {
    private var stream: FSEventStreamRef?
    private(set) var folder: String?
    private var onChange: () -> Void

    init(onChange: @escaping () -> Void) { self.onChange = onChange }

    deinit { stop() }

    func watch(_ folder: String?) {
        guard folder != self.folder else { return }
        stop()
        self.folder = folder
        guard let folder else { return }
        var context = FSEventStreamContext()
        context.info = Unmanaged.passUnretained(self).toOpaque()
        let flags = kFSEventStreamCreateFlagFileEvents | kFSEventStreamCreateFlagUseCFTypes
            | kFSEventStreamCreateFlagWatchRoot
        guard
            let stream = FSEventStreamCreate(
                nil,
                { _, info, count, paths, flags, _ in
                    let watcher = Unmanaged<Watcher>.fromOpaque(info!).takeUnretainedValue()
                    let paths = unsafeBitCast(paths, to: NSArray.self) as? [String] ?? []
                    let flags = UnsafeBufferPointer(start: flags, count: count)
                    watcher.changed(Array(zip(paths, flags)))
                },
                &context, [folder] as CFArray, FSEventStreamEventId(kFSEventStreamEventIdSinceNow), 1,
                FSEventStreamCreateFlags(flags))
        else { return }
        FSEventStreamSetDispatchQueue(stream, .main)
        FSEventStreamStart(stream)
        self.stream = stream
    }

    private func changed(_ events: [(path: String, flags: FSEventStreamEventFlags)]) {
        guard let folder else { return }
        // Reading a file, or touching its times, doesn't change its size.
        let sized = FSEventStreamEventFlags(
            kFSEventStreamEventFlagItemCreated | kFSEventStreamEventFlagItemRemoved
                | kFSEventStreamEventFlagItemRenamed | kFSEventStreamEventFlagItemModified)
        let depth = folder.split(separator: "/").count
        let near = events.contains {
            $0.flags & sized != 0 && $0.path.split(separator: "/").count <= depth + 2
        }
        if near { onChange() }
    }

    private func stop() {
        guard let stream else { return }
        FSEventStreamStop(stream)
        FSEventStreamInvalidate(stream)
        FSEventStreamRelease(stream)
        self.stream = nil
    }
}
