import SwiftUI

/// What's under the pointer, next to it.
final class TipView: NSHostingView<Tip> {
    init() { super.init(rootView: Tip(name: "", lines: [])) }
    required init(rootView: Tip) { super.init(rootView: rootView) }
    required init?(coder: NSCoder) { fatalError("made in code") }

    /// The pointer goes through it to the map.
    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    func show(_ item: Core.Item, at p: CGPoint, in area: CGRect) {
        let raw = item.raw
        var lines = [Format.bytes(raw.size)]
        if raw.parent_size > 0 {
            let share = Format.percent(Double(raw.size) / Double(raw.parent_size))
            lines[0] += " · \(share) of \(item.parentName)"
        }
        if raw.is_folder {
            lines.append(Format.files(raw.files))
            if raw.size > 0, let label = Category(rawValue: Int(raw.category))?.label {
                let share = raw.category_share
                lines.append(
                    share > 0.95 ? "All \(label)" : "Mostly \(label) (\(Format.percent(share)))")
            }
        }
        let tip = Tip(name: item.name, lines: lines)
        if tip != rootView { rootView = tip }
        let size = fittingSize
        // To the lower right of the pointer, or whichever side has room.
        var origin = CGPoint(x: p.x + 14, y: p.y + 16)
        if origin.x + size.width > area.maxX - 4 { origin.x = p.x - 10 - size.width }
        if origin.y + size.height > area.maxY - 4 { origin.y = p.y - 10 - size.height }
        frame = CGRect(origin: origin, size: size)
        isHidden = false
    }
}

struct Tip: View, Equatable {
    var name: String
    var lines: [String]

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(name).fontWeight(.semibold).lineLimit(2)
            ForEach(lines, id: \.self) { Text($0).foregroundStyle(.secondary) }
        }
        .font(.callout)
        .frame(maxWidth: 280, alignment: .leading)
        .fixedSize()
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 9, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(.separator))
    }
}
