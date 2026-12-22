import AppKit
import CoreText
import Metal

/// The map's text. Each line is drawn once with Core Text into a shared
/// texture and shown from there, in the same pass as the cells it sits on,
/// so labels never trail behind the map while it moves.
final class TextAtlas {
    struct Style: Hashable {
        var size: Int
        var bold = false
    }

    struct Line {
        /// In pixels, in the texture.
        var origin: SIMD2<Float>
        var pixels: SIMD2<Float>
        /// In points, at the style's size.
        var size: CGSize
    }

    private struct Key: Hashable {
        var text: String
        var style: Style
    }

    private struct Measured {
        var width: CGFloat
        var line: CTLine
    }

    static let side = 2048
    private let device: MTLDevice
    private(set) var texture: MTLTexture
    private var lines: [Key: Line] = [:]
    private var measured: [Key: Measured] = [:]
    private var fonts: [Style: NSFont] = [:]
    private var scale: CGFloat = 2
    private var next = (x: 0, y: 0, row: 0)
    /// Ran out of room; the next frame starts with an empty texture.
    private(set) var full = false

    init(device: MTLDevice) {
        self.device = device
        texture = TextAtlas.makeTexture(device)
    }

    private static func makeTexture(_ device: MTLDevice) -> MTLTexture {
        let d = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .r8Unorm, width: side, height: side, mipmapped: false)
        d.usage = .shaderRead
        return device.makeTexture(descriptor: d)!
    }

    func beginFrame(scale: CGFloat) {
        if full || scale != self.scale {
            // A new texture: frames still on their way use the old one.
            texture = TextAtlas.makeTexture(device)
            lines.removeAll()
            next = (0, 0, 0)
            full = false
            self.scale = scale
        }
        if measured.count > 20_000 { measured.removeAll() }
    }

    private func font(_ style: Style) -> NSFont {
        if let font = fonts[style] { return font }
        let font = NSFont.systemFont(ofSize: CGFloat(style.size), weight: style.bold ? .semibold : .regular)
        fonts[style] = font
        return font
    }

    private func measure(_ text: String, _ style: Style) -> Measured {
        let key = Key(text: text, style: style)
        if let known = measured[key] { return known }
        let attributes: [NSAttributedString.Key: Any] = [
            .font: font(style),
            NSAttributedString.Key(kCTForegroundColorFromContextAttributeName as String): true,
        ]
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: attributes))
        let new = Measured(width: CTLineGetTypographicBounds(line, nil, nil, nil), line: line)
        measured[key] = new
        return new
    }

    func width(_ text: String, _ style: Style) -> CGFloat { measure(text, style).width }

    /// The text, or as much of its start as fits with an ellipsis; nil if
    /// that leaves next to nothing.
    func fit(_ text: String, _ style: Style, room: CGFloat) -> String? {
        let whole = measure(text, style)
        if whole.width <= room { return text }
        let left = room - width("…", style)
        guard left > 0 else { return nil }
        let end = CTLineGetStringIndexForPosition(whole.line, CGPoint(x: left, y: 0))
        let ns = text as NSString
        var length = min(max(end, 0), ns.length)
        // The nearest gap between letters may lie just past the room there is.
        while length > 0, CTLineGetOffsetForStringIndex(whole.line, length, nil) > left { length -= 1 }
        // Never half of an accented letter or an emoji.
        if length < ns.length { length = ns.rangeOfComposedCharacterSequence(at: length).location }
        let start = ns.substring(to: length).trimmingCharacters(in: .whitespaces)
        return start.count < 2 ? nil : start + "…"
    }

    func line(_ text: String, _ style: Style) -> Line? {
        let key = Key(text: text, style: style)
        if let known = lines[key] { return known }
        guard !full else { return nil }
        let font = font(style)
        let content = measure(text, style)
        let size = CGSize(width: ceil(content.width) + 2, height: ceil(font.ascender - font.descender) + 2)
        let (w, h) = (Int(ceil(size.width * scale)), Int(ceil(size.height * scale)))
        guard w <= TextAtlas.side else { return nil }
        if next.x + w > TextAtlas.side { next = (0, next.y + next.row, 0) }
        guard next.y + h <= TextAtlas.side else {
            full = true
            return nil
        }
        guard
            let context = CGContext(
                data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w,
                space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue)
        else { return nil }
        context.scaleBy(x: scale, y: scale)
        context.setFillColor(gray: 1, alpha: 1)
        context.textPosition = CGPoint(x: 1, y: 1 - font.descender)
        CTLineDraw(content.line, context)
        texture.replace(
            region: MTLRegionMake2D(next.x, next.y, w, h), mipmapLevel: 0, withBytes: context.data!,
            bytesPerRow: w)
        let line = Line(
            origin: [Float(next.x), Float(next.y)], pixels: [Float(w), Float(h)],
            size: CGSize(width: CGFloat(w) / scale, height: CGFloat(h) / scale))
        lines[key] = line
        next.x += w
        next.row = max(next.row, h)
        return line
    }
}
