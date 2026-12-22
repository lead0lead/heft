import AppKit
import HeftCore

/// What the map tells its window.
@MainActor
protocol MapViewDelegate: AnyObject {
    /// After every frame.
    func mapDidDraw(_ map: MapView)
    /// Once the view has come to rest somewhere.
    func mapDidSettle(_ map: MapView)
    func map(_ map: MapView, menuFor node: Int) -> NSMenu?
    func map(_ map: MapView, didTry way: MapView.Way)
    func mapWantsQuickLook(_ map: MapView)
    func mapWantsToOpen(_ map: MapView)
    func map(_ map: MapView, didReceive files: [URL])
}

/// The map: draws what the core works out, and passes it the trackpad, the
/// mouse and the keys. It only draws while something moves.
final class MapView: NSView {
    enum Way { case drag, scroll, click, pinch }

    let core: Core
    weak var delegate: MapViewDelegate?
    /// The part of the view that isn't under the toolbar or the inspector.
    private var clear: CGRect { safeAreaRect }

    private let renderer: Renderer
    private let atlas: TextAtlas
    private let metal = CAMetalLayer()
    private var link: CADisplayLink?
    private var palette = Palette.light
    private var glyphs: [Renderer.Glyphs] = []
    private var clock = 0.0
    private var moving = false
    /// Something changed since the last frame.
    private var stale = true
    private var settling: DispatchWorkItem?

    private var pressed: CGPoint?
    private var dragging = false
    private var trace: [(time: TimeInterval, at: CGPoint)] = []
    /// The trackpad's momentum belongs to a scroll that something else has
    /// since taken over from.
    private var momentumIsStale = false
    private let tip = TipView()
    private var tipDelay: DispatchWorkItem?

    /// Colors from a scheme of the person's own, over the system's light or dark.
    var customPalette: Palette? { didSet { restyle() } }

    init?(core: Core) {
        guard let renderer = Renderer() else { return nil }
        self.core = core
        self.renderer = renderer
        atlas = TextAtlas(device: renderer.device)
        super.init(frame: .zero)
        wantsLayer = true
        layerContentsRedrawPolicy = .duringViewResize
        metal.device = renderer.device
        metal.pixelFormat = .bgra8Unorm
        metal.colorspace = CGColorSpace(name: CGColorSpace.sRGB)
        metal.isOpaque = false
        metal.framebufferOnly = true
        // Resizing shows the last frame where it was until the new one is in.
        metal.contentsGravity = .topLeft
        tip.isHidden = true
        addSubview(tip)
        registerForDraggedTypes([.fileURL])
        NSWorkspace.shared.notificationCenter.addObserver(
            self, selector: #selector(motionChanged),
            name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
        motionChanged()
        setAccessibilityElement(true)
        setAccessibilityRole(.group)
        setAccessibilityLabel("Disk map")
    }

    required init?(coder: NSCoder) { fatalError("made in code") }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override func makeBackingLayer() -> CALayer { metal }

    /// Draws at the next chance the display gives.
    func refresh() {
        stale = true
        link?.isPaused = false
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        link?.invalidate()
        link = nil
        guard window != nil else { return }
        let link = displayLink(target: self, selector: #selector(tick))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        self.link = link
        viewDidChangeBackingProperties()
        restyle()
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        metal.contentsScale = window?.backingScaleFactor ?? 2
        refresh()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        restyle()
    }

    private func restyle() {
        let dark = effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
        palette = customPalette ?? (dark ? .dark : .light)
        refresh()
    }

    override func setFrameSize(_ size: NSSize) {
        super.setFrameSize(size)
        // In step with the window's own edge, not a frame behind it.
        if window != nil, inLiveResize {
            metal.presentsWithTransaction = true
            draw(at: CACurrentMediaTime())
            metal.presentsWithTransaction = false
        } else {
            refresh()
        }
    }

    /// The inspector or the toolbar changed what's in the clear.
    override func layout() {
        super.layout()
        refresh()
    }

    @objc private func tick(_ link: CADisplayLink) {
        draw(at: link.targetTimestamp)
        if !moving && !stale { link.isPaused = true }
    }

    private var screen: HeftScreen {
        let area = clear.insetBy(dx: 16, dy: 16)
        return HeftScreen(
            cx: Float(area.midX), cy: Float(area.midY), r: Float(max(min(area.width, area.height) / 2, 10)),
            scale: Float(metal.contentsScale))
    }

    private func draw(at time: Double) {
        guard bounds.width >= 1, bounds.height >= 1, window != nil else { return }
        let scale = metal.contentsScale
        let size = CGSize(width: (bounds.width * scale).rounded(), height: (bounds.height * scale).rounded())
        if metal.drawableSize != size { metal.drawableSize = size }
        stale = false
        clock = max(clock, time)
        let was = moving
        atlas.beginFrame(scale: scale)
        glyphs.removeAll(keepingCapacity: true)
        core.frame(at: clock, screen: screen, palette: palette.raw) { frame in
            moving = frame.moving
            write(frame)
            renderer.draw(frame, glyphs: glyphs, atlas: atlas.texture, on: metal, points: bounds.size)
        }
        if atlas.full { stale = true }
        if was && !moving { hoverAgain() }
        if moving { hideTip() }
        settleSoon()
        delegate?.mapDidDraw(self)
    }

    private func write(_ frame: HeftFrame) {
        crosshair.isCovered = false
        for label in UnsafeBufferPointer(start: frame.labels, count: frame.label_count) {
            let style = TextAtlas.Style(size: Int(label.size))
            guard let name = atlas.fit(String(label.name), style, room: CGFloat(label.room)) else { continue }
            let at = CGPoint(x: CGFloat(label.x), y: CGFloat(label.y))
            let size = CGFloat(label.size)
            let bytes = Format.bytes(label.bytes)
            let small = TextAtlas.Style(size: style.size - 1)
            if label.two_lines && atlas.width(bytes, small) <= CGFloat(label.room) {
                put(name, style, at: CGPoint(x: at.x, y: at.y - size * 0.55), color: label.color)
                put(
                    bytes, small,
                    at: CGPoint(x: at.x, y: at.y + size * 0.65), color: label.color.faded(0.88))
            } else {
                put(name, style, at: at, color: label.color)
            }
        }
        if frame.map_alpha < 1 { writePicker(frame) }
        // The crosshair marks the point the window describes.
        guard core.status.has_map || frame.map_alpha < 1 else { return }
        let accent = NSColor.controlAccentColor.usingColorSpace(.sRGB) ?? .black
        let color = UInt32(accent.redComponent * 255) << 16 | UInt32(accent.greenComponent * 255) << 8
            | UInt32(accent.blueComponent * 255)
        let s = screen
        crosshair.color = color
        crosshair.center = CGPoint(x: CGFloat(s.cx), y: CGFloat(s.cy))
        crosshair.place(in: metal, scale: metal.contentsScale)
    }

    private let crosshair = Crosshair()

    /// The picker's text. Each line has fallbacks, longest first; the first
    /// that fits is used, and text too small to read is left out.
    private func writePicker(_ frame: HeftFrame) {
        let alpha = 1 - frame.map_alpha
        let (text, muted) = (palette.text.packed.faded(alpha), palette.textMuted.packed.faded(alpha))
        let hub = min(CGFloat(frame.hub_scale * screen.r) * 0.07, 13)
        if hub >= 8 {
            put(
                "This Mac", TextAtlas.Style(size: Int(ceil(hub))),
                at: CGPoint(x: CGFloat(frame.hub_x), y: CGFloat(frame.hub_y)), color: muted, height: hub)
        }
        for caption in UnsafeBufferPointer(start: frame.captions, count: frame.caption_count) {
            guard let place = core.place(Int(caption.place)) else { continue }
            let disc = CGFloat(caption.disc)
            let size = min(disc / 4, 17)
            if size < 7 { continue }
            var lines: [(options: [String], size: CGFloat, bold: Bool, color: UInt32)] = [
                ([place.name], size, true, text)
            ]
            if place.raw.used > 0 { lines.append(([Format.bytes(place.raw.used)], size * 1.3, false, text)) }
            if size >= 9 {
                var notes: [String] = []
                if !place.problem.isEmpty {
                    notes = [place.problem, "Unavailable"]
                } else if place.raw.scanning {
                    notes = ["Scanning…"]
                } else if place.raw.has_space {
                    let free = Format.bytes(place.raw.total - min(place.raw.used, place.raw.total))
                    notes = ["of \(Format.bytes(place.raw.total)) · \(free) free", "\(free) free"]
                }
                if !notes.isEmpty { lines.append((notes, size * 0.8, false, muted)) }
            }
            for (k, line) in lines.enumerated() {
                let style = TextAtlas.Style(size: Int(ceil(line.size)), bold: line.bold)
                let shrink = line.size / CGFloat(style.size)
                guard let option = line.options.first(where: { atlas.width($0, style) * shrink <= 1.7 * disc })
                    ?? (k == 0 ? atlas.fit(place.name, style, room: 1.7 * disc / shrink) : nil)
                else { continue }
                let y = CGFloat(caption.y) + (CGFloat(k) - CGFloat(lines.count - 1) / 2) * size * 1.25
                put(
                    option, style, at: CGPoint(x: CGFloat(caption.x), y: y), color: line.color,
                    height: line.size)
            }
        }
    }

    /// Adds a line of text centered on a point. `height` is the size to show
    /// it at, when that's not quite the size it's drawn at: sizes that change
    /// from frame to frame would fill the atlas otherwise.
    private func put(
        _ text: String, _ style: TextAtlas.Style, at p: CGPoint, color: UInt32, height: CGFloat? = nil
    ) {
        guard let line = atlas.line(text, style) else { return }
        let shrink = height.map { $0 / CGFloat(style.size) } ?? 1
        let (w, h) = (line.size.width * shrink, line.size.height * shrink)
        var (x, y) = (p.x - w / 2, p.y - h / 2)
        if !moving && !dragging {
            // Crisp once it rests.
            let scale = metal.contentsScale
            (x, y) = ((x * scale).rounded() / scale, (y * scale).rounded() / scale)
        }
        let mark = CGPoint(x: CGFloat(screen.cx), y: CGFloat(screen.cy))
        if CGRect(x: x, y: y, width: w, height: h).insetBy(dx: -8, dy: -5).contains(mark) {
            crosshair.isCovered = true
        }
        glyphs.append(
            Renderer.Glyphs(
                x: Float(x), y: Float(y), w: Float(w), h: Float(h), u: line.origin.x, v: line.origin.y,
                uw: line.pixels.x, vh: line.pixels.y, color: color))
    }

    private func settleSoon() {
        settling?.cancel()
        let work = DispatchWorkItem { [weak self] in
            guard let self, !self.moving else { return }
            self.delegate?.mapDidSettle(self)
        }
        settling = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.15, execute: work)
    }

    @objc private func motionChanged() {
        core.setStill(NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
    }

    /// Anything that moves the map other than two fingers on the trackpad.
    func navigate(_ move: (Core) -> Void) {
        momentumIsStale = true
        hideTip()
        core.hover(nil)
        move(core)
        refresh()
    }

    override func keyDown(with event: NSEvent) {
        let plain = event.modifierFlags.intersection([.command, .option, .control]).isEmpty
        guard plain, let key = event.charactersIgnoringModifiers?.unicodeScalars.first else {
            return super.keyDown(with: event)
        }
        switch Int(key.value) {
        case NSUpArrowFunctionKey: navigate { $0.move(HeftMoveOut) }
        case NSDownArrowFunctionKey: navigate { $0.move(HeftMoveIn) }
        case NSLeftArrowFunctionKey: navigate { $0.move(HeftMoveLeft) }
        case NSRightArrowFunctionKey: navigate { $0.move(HeftMoveRight) }
        case NSHomeFunctionKey: navigate { $0.move(HeftMoveTop) }
        case 0x1b where core.status.in_picker: navigate { $0.move(HeftMoveLeavePicker) }
        case 0x0d, 0x03: delegate?.mapWantsToOpen(self)
        case 0x20: delegate?.mapWantsQuickLook(self)
        case 0x2b, 0x3d: navigate { $0.move(HeftMoveIn) }
        case 0x2d: navigate { $0.move(HeftMoveOut) }
        default: super.keyDown(with: event)
        }
    }

    private func point(_ event: NSEvent) -> CGPoint { convert(event.locationInWindow, from: nil) }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }

    override func mouseDown(with event: NSEvent) {
        if event.modifierFlags.contains(.control) { return super.mouseDown(with: event) }
        window?.makeFirstResponder(self)
        pressed = point(event)
        dragging = false
        hideTip()
    }

    override func mouseDragged(with event: NSEvent) {
        guard let pressed else { return }
        let p = point(event)
        if !dragging {
            guard hypot(p.x - pressed.x, p.y - pressed.y) > 3 else { return }
            dragging = true
            trace = []
            NSCursor.closedHand.push()
            navigate { $0.dragBegin(pressed) }
            delegate?.map(self, didTry: .drag)
        }
        trace.append((event.timestamp, p))
        trace.removeAll { event.timestamp - $0.time > 0.08 }
        core.drag(to: p)
        refresh()
    }

    override func mouseUp(with event: NSEvent) {
        guard let pressed else { return }
        self.pressed = nil
        if dragging {
            dragging = false
            NSCursor.pop()
            core.dragEnd(speed(at: event.timestamp))
            refresh()
        } else if core.hit(pressed) != nil {
            navigate { $0.click(pressed) }
            delegate?.map(self, didTry: .click)
        }
    }

    /// How fast the pointer went over its last 80 ms, in points per second;
    /// nothing after a pause, which means "put it here", not "throw it".
    private func speed(at now: TimeInterval) -> CGVector {
        guard let first = trace.first, let last = trace.last, now - last.time < 0.05,
            last.time - first.time > 0.008
        else { return .zero }
        let dt = last.time - first.time
        return CGVector(dx: (last.at.x - first.at.x) / dt, dy: (last.at.y - first.at.y) / dt)
    }

    override func otherMouseDown(with event: NSEvent) {
        switch event.buttonNumber {
        case 3: navigate { $0.move(HeftMoveBack) }
        case 4: navigate { $0.move(HeftMoveForward) }
        default: super.otherMouseDown(with: event)
        }
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        hideTip()
        return core.hit(point(event)).flatMap { delegate?.map(self, menuFor: $0) }
    }

    override func scrollWheel(with event: NSEvent) {
        if event.phase == .mayBegin || event.phase == .began {
            momentumIsStale = false
            core.halt()
            refresh()
        }
        let coasting = !event.momentumPhase.isEmpty
        if coasting && (momentumIsStale || NSWorkspace.shared.accessibilityDisplayShouldReduceMotion) {
            return
        }
        // A wheel counts in lines, not points.
        let unit: CGFloat = event.hasPreciseScrollingDeltas ? 1 : 12
        let by = CGVector(dx: event.scrollingDeltaX * unit, dy: event.scrollingDeltaY * unit)
        guard by.dx != 0 || by.dy != 0 else { return }
        hideTip()
        core.hover(nil)
        core.pan(by)
        refresh()
        if !coasting { delegate?.map(self, didTry: .scroll) }
    }

    override func magnify(with event: NSEvent) {
        switch event.phase {
        case .began:
            navigate { $0.pinchBegin() }
            delegate?.map(self, didTry: .pinch)
        case .changed:
            core.pinch(log(max(1 + event.magnification, 0.1)), at: point(event))
            refresh()
        case .ended, .cancelled:
            core.pinchEnd()
            refresh()
        default: break
        }
    }

    /// A double tap with two fingers: into what's under them, or back out if
    /// that's where the view already is.
    override func smartMagnify(with event: NSEvent) {
        let status = core.status
        guard let node = core.hit(point(event)) else { return }
        if !status.in_picker && node == Int(status.current) {
            navigate { $0.move(HeftMoveOut) }
        } else {
            navigate { $0.click(self.point(event)) }
        }
    }

    override func swipe(with event: NSEvent) {
        if event.deltaX > 0 { navigate { $0.move(HeftMoveBack) } }
        if event.deltaX < 0 { navigate { $0.move(HeftMoveForward) } }
    }

    override func quickLook(with event: NSEvent) { delegate?.mapWantsQuickLook(self) }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(
            NSTrackingArea(
                rect: .zero, options: [.mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect],
                owner: self))
    }

    override func mouseMoved(with event: NSEvent) { hover(point(event)) }

    override func mouseExited(with event: NSEvent) {
        core.hover(nil)
        hideTip()
        refresh()
    }

    private func hoverAgain() {
        guard let window, window.isKeyWindow else { return }
        let p = convert(window.mouseLocationOutsideOfEventStream, from: nil)
        if bounds.contains(p), window.contentView?.hitTest(window.mouseLocationOutsideOfEventStream) === self {
            DispatchQueue.main.async { [weak self] in self?.hover(p) }
        }
    }

    private func hover(_ p: CGPoint) {
        guard !moving, !dragging else { return }
        let before = core.status.hovered
        core.hover(p)
        let status = core.status
        if status.hovered != before { refresh() }
        guard status.hovered >= 0, !status.in_picker, let item = core.item(UInt32(status.hovered)) else {
            return hideTip()
        }
        if !tip.isHidden {
            tip.show(item, at: p, in: clear)
        } else if tipDelay == nil {
            let work = DispatchWorkItem { [weak self] in
                guard let self else { return }
                self.tipDelay = nil
                let hovered = self.core.status.hovered
                guard hovered >= 0, !self.moving, let window = self.window,
                    let item = self.core.item(UInt32(hovered))
                else { return }
                let p = self.convert(window.mouseLocationOutsideOfEventStream, from: nil)
                self.tip.show(item, at: p, in: self.clear)
            }
            tipDelay = work
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.25, execute: work)
        }
    }

    private func hideTip() {
        tipDelay?.cancel()
        tipDelay = nil
        tip.isHidden = true
    }

    private func files(_ info: NSDraggingInfo) -> [URL] {
        info.draggingPasteboard.readObjects(
            forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        files(sender).isEmpty ? [] : .generic
    }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        let files = files(sender)
        delegate?.map(self, didReceive: files)
        return !files.isEmpty
    }
}

/// The cross in the middle of the map, in the accent color. A layer of its
/// own: it never moves with the map.
private final class Crosshair {
    var color: UInt32 = 0 {
        didSet {
            let c = [16, 8, 0].map { CGFloat(color >> $0 & 0xff) / 255 }
            shape.strokeColor = CGColor(srgbRed: c[0], green: c[1], blue: c[2], alpha: 1)
        }
    }
    var center = CGPoint.zero
    /// There's text in the middle, which marks the spot as well and would
    /// be hard to read under a cross.
    var isCovered = false

    private let shape: CAShapeLayer = {
        let shape = CAShapeLayer()
        let path = CGMutablePath()
        path.addLines(between: [CGPoint(x: -6, y: 0), CGPoint(x: 6, y: 0)])
        path.addLines(between: [CGPoint(x: 0, y: -6), CGPoint(x: 0, y: 6)])
        shape.path = path
        shape.lineWidth = 1.5
        shape.lineCap = .round
        return shape
    }()

    func place(in layer: CALayer, scale: CGFloat) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if shape.superlayer !== layer { layer.addSublayer(shape) }
        shape.contentsScale = scale
        shape.position = center
        CATransaction.commit()
        let opacity: Float = isCovered ? 0 : 1
        if shape.opacity != opacity { shape.opacity = opacity }
    }
}
