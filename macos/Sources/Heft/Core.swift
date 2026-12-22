import Foundation
import HeftCore

/// The Rust side of the app (macos/core), in Swift's terms. Main thread only.
final class Core {
    private let raw: OpaquePointer

    /// Called on the main thread when a scan or a change has something new
    /// to draw.
    var onNews: () -> Void = {}

    init() {
        let relay = Relay()
        raw = heft_new({ context in
            let relay = Unmanaged<Relay>.fromOpaque(context!).takeUnretainedValue()
            DispatchQueue.main.async { relay.core?.onNews() }
        }, Unmanaged.passRetained(relay).toOpaque())
        relay.core = self
    }

    /// Outlives the core's threads: there's one, for as long as the app runs.
    private final class Relay {
        weak var core: Core?
    }

    struct Disk {
        var name: String
        var path: String
        var total: UInt64
        var used: UInt64
    }

    func addFolder(_ name: String, path: String) {
        name.lend { name in path.lend { heft_add_folder(raw, name, $0) } }
    }

    func setDisks(_ disks: [Disk]) {
        // The texts have to stay put until the call, so they go in one buffer.
        var bytes: [UInt8] = []
        var ranges: [(Int, Int)] = []
        for text in disks.flatMap({ [$0.name, $0.path] }) {
            ranges.append((bytes.count, text.utf8.count))
            bytes.append(contentsOf: text.utf8)
        }
        bytes.withUnsafeBufferPointer { buffer in
            let text = { (i: Int) in
                HeftText(bytes: buffer.baseAddress.map { $0 + ranges[i].0 }, length: ranges[i].1)
            }
            let list = disks.enumerated().map { i, disk in
                HeftDisk(name: text(2 * i), path: text(2 * i + 1), total: disk.total, used: disk.used)
            }
            heft_set_disks(raw, list, list.count)
        }
    }

    func go(toPath path: String) {
        path.lend { heft_go_to_path(raw, $0) }
    }

    /// Returns what's wrong with the file, if anything.
    func openSaved(_ file: String) -> String? {
        let problem = file.lend { String(heft_open_saved(raw, $0)) }
        return problem.isEmpty ? nil : problem
    }

    func closeSaved() { heft_close_saved(raw) }

    func save(to file: String) -> String? {
        let now = Int64(Date().timeIntervalSince1970)
        let problem = file.lend { String(heft_save(raw, $0, now)) }
        return problem.isEmpty ? nil : problem
    }

    func setStill(_ still: Bool) { heft_set_still(raw, still) }
    func setOpenBundles(_ open: Bool) { heft_set_open_bundles(raw, open) }
    func startOver() { heft_start_over(raw) }

    var status: HeftStatus { heft_status(raw) }

    struct Item {
        var name: String
        var parentName: String
        var raw: HeftItem
        var categories: [UInt64]
    }

    func item(_ node: UInt32) -> Item? {
        var item = HeftItem()
        guard heft_item(raw, node, &item) else { return nil }
        return Item(
            name: String(item.name), parentName: String(item.parent_name), raw: item,
            categories: withUnsafeBytes(of: item.categories) { Array($0.bindMemory(to: UInt64.self)) })
    }

    struct Place {
        var name: String
        var path: String
        var problem: String
        var raw: HeftPlace
        var categories: [UInt64]
    }

    func place(_ index: Int) -> Place? {
        var place = HeftPlace()
        guard index >= 0, heft_place(raw, UInt32(index), &place) else { return nil }
        return Place(
            name: String(place.name), path: String(place.path), problem: String(place.problem),
            raw: place,
            categories: withUnsafeBytes(of: place.categories) { Array($0.bindMemory(to: UInt64.self)) })
    }

    func path(_ node: UInt32) -> String { String(heft_path(raw, node)) }

    var trail: [UInt32] {
        var count = 0
        let nodes = heft_trail(raw, &count)
        return Array(UnsafeBufferPointer(start: nodes, count: count))
    }

    enum Event {
        case rescanned(String, Int64)
        case rescanFailed(String, String)
        case notInScan(String)
    }

    func nextEvent() -> Event? {
        let event = heft_next_event(raw)
        switch event.kind {
        case 1: return .rescanned(String(event.name), event.change)
        case 2: return .rescanFailed(String(event.name), String(event.detail))
        case 3: return .notInScan(String(event.name))
        default: return nil
        }
    }

    /// The frame points into the core and is only good inside `body`.
    func frame(at time: Double, screen: HeftScreen, palette: HeftPalette, _ body: (HeftFrame) -> Void) {
        var palette = palette
        body(heft_frame(raw, time, screen, &palette))
    }

    func hit(_ p: CGPoint) -> Int? {
        let node = heft_hit(raw, Float(p.x), Float(p.y))
        return node < 0 ? nil : Int(node)
    }

    func hover(_ p: CGPoint?) {
        if let p { heft_hover(raw, Float(p.x), Float(p.y)) } else { heft_hover_end(raw) }
    }

    func click(_ p: CGPoint) { heft_click(raw, Float(p.x), Float(p.y)) }
    func dragBegin(_ p: CGPoint) { heft_drag_begin(raw, Float(p.x), Float(p.y)) }
    func drag(to p: CGPoint) { heft_drag_to(raw, Float(p.x), Float(p.y)) }
    func dragEnd(_ v: CGVector) { heft_drag_end(raw, Float(v.dx), Float(v.dy)) }
    func pan(_ d: CGVector) { heft_pan(raw, Float(d.dx), Float(d.dy)) }
    func halt() { heft_halt(raw) }
    func pinchBegin() { heft_pinch_begin(raw) }
    func pinch(_ amount: Double, at p: CGPoint) { heft_pinch_by(raw, amount, Float(p.x), Float(p.y)) }
    func pinchEnd() { heft_pinch_end(raw) }
    func go(to node: UInt32) { heft_go_to(raw, node) }
    func enter(_ place: Int) { heft_enter(raw, UInt32(place)) }
    func move(_ how: HeftMove) { heft_move(raw, how) }

    func rescan(_ path: String) { path.lend { heft_rescan(raw, $0) } }
    func removed(_ path: String) { path.lend { heft_removed(raw, $0) } }
    func restored(_ path: String) { path.lend { heft_restored(raw, $0) } }
}

extension String {
    init(_ text: HeftText) {
        self.init(
            decoding: UnsafeBufferPointer(start: text.bytes, count: text.bytes == nil ? 0 : text.length),
            as: UTF8.self)
    }

    fileprivate func lend<T>(_ body: (HeftText) -> T) -> T {
        var text = self
        return text.withUTF8 { body(HeftText(bytes: $0.baseAddress, length: $0.count)) }
    }
}
