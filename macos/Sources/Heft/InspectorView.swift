import SwiftUI

/// The panel beside the map: what's under the crosshair, its numbers, and
/// what can be done with it.
struct InspectorView: View {
    let model: Model

    var body: some View {
        ScrollView {
            if let subject = model.subject {
                VStack(alignment: .leading, spacing: 16) {
                    header(subject)
                    if let fullness = subject.fullness { Capacity(fullness: fullness) }
                    if subject.categories.contains(where: { $0 > 0 }) {
                        Breakdown(categories: subject.categories, palette: model.palette)
                    }
                    notes(subject)
                    if !subject.actions.isEmpty { Actions(actions: subject.actions, run: model.run) }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 12)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .scrollBounceBehavior(.basedOnSize)
    }

    @ViewBuilder
    private func header(_ subject: Model.Subject) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            if let preview = model.preview {
                Image(nsImage: preview)
                    .resizable()
                    .aspectRatio(contentMode: .fit)
                    .frame(maxWidth: .infinity, maxHeight: 200)
                    .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                    .padding(.bottom, 8)
                    .accessibilityHidden(true)
            }
            Text(subject.name)
                .font(.headline)
                .lineLimit(3)
                .textSelection(.enabled)
            Text(Format.bytes(subject.size))
                .font(.system(size: 30, weight: .semibold, design: .rounded))
                .monospacedDigit()
            if !subject.note.isEmpty { Text(subject.note).foregroundStyle(.secondary) }
            if let category = subject.category {
                HStack(spacing: 6) {
                    Swatch(color: model.palette.color(category))
                    Text(category.label)
                }
                .padding(.top, 2)
            }
            ForEach(subject.facts, id: \.self) { Text($0).foregroundStyle(.secondary) }
        }
    }

    @ViewBuilder
    private func notes(_ subject: Model.Subject) -> some View {
        if model.changed {
            // Quiet on purpose: the map stays as scanned until asked, so it
            // never shifts by itself.
            HStack {
                Label("Changed since the scan", systemImage: "clock.arrow.circlepath")
                    .foregroundStyle(.secondary)
                Spacer()
                Button("Rescan") { model.run(.rescan) }.controlSize(.small)
            }
        }
        if subject.incomplete {
            HStack(alignment: .firstTextBaseline) {
                Label("Some of it couldn’t be read", systemImage: "lock")
                    .foregroundStyle(.secondary)
                Spacer()
                if !model.hasFullAccess {
                    Button("Give Access…", action: model.giveAccess).controlSize(.small)
                }
            }
        }
    }
}

extension View {
    /// Menus size themselves to their label from macOS 26 on.
    @ViewBuilder
    fileprivate func fillingWidth() -> some View {
        if #available(macOS 26, *) { buttonSizing(.flexible) } else { self }
    }
}

private struct Swatch: View {
    var color: Color

    var body: some View {
        RoundedRectangle(cornerRadius: 3, style: .continuous)
            .fill(color)
            .frame(width: 10, height: 10)
            .accessibilityHidden(true)
    }
}

private struct Capacity: View {
    var fullness: Double

    var body: some View {
        ProgressView(value: min(max(fullness, 0), 1))
            .tint(fullness > 0.9 ? .red : .accentColor)
            .accessibilityLabel("Used")
            .accessibilityValue(Format.percent(fullness))
    }
}

/// The kinds of files in a folder: a bar, and a row for each.
private struct Breakdown: View {
    var categories: [UInt64]
    var palette: Palette

    private var total: UInt64 { categories.reduce(0, +) }

    private var shown: [(category: Category, bytes: UInt64)] {
        Category.allCases
            .map { (category: $0, bytes: categories[$0.rawValue]) }
            .filter { Double($0.bytes) >= 0.001 * Double(total) }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            GeometryReader { space in
                HStack(spacing: 0) {
                    ForEach(shown, id: \.category) { part in
                        palette.color(part.category)
                            .frame(width: space.size.width * Double(part.bytes) / Double(total))
                    }
                }
            }
            .frame(height: 10)
            .background(.quaternary)
            .clipShape(Capsule())
            .accessibilityHidden(true)
            Grid(alignment: .leading, horizontalSpacing: 8, verticalSpacing: 7) {
                ForEach(shown, id: \.category) { part in
                    GridRow {
                        HStack(spacing: 7) {
                            Swatch(color: palette.color(part.category))
                            Text(part.category.label).lineLimit(1)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        Text(Format.bytes(part.bytes))
                            .monospacedDigit()
                            .gridColumnAlignment(.trailing)
                        Text(
                            (Double(part.bytes) / Double(total))
                                .formatted(.percent.precision(.fractionLength(0)))
                        )
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                        .gridColumnAlignment(.trailing)
                    }
                    .accessibilityElement(children: .combine)
                }
            }
            .font(.callout)
        }
    }
}

/// The first things to do with an item as buttons, the rest in a menu.
private struct Actions: View {
    var actions: [Model.Action]
    var run: (Model.Action) -> Void

    private var prominent: [Model.Action] {
        let first: [Model.Action] = [.enter, .open, .quickLook, .reveal]
        return Array(first.filter { actions.contains($0) }.prefix(3))
    }

    private var others: [Model.Action] {
        actions.filter { !prominent.contains($0) && $0 != .trash }
    }

    var body: some View {
        VStack(spacing: 8) {
            ForEach(prominent, id: \.self) { action in button(action) }
            if actions.contains(.trash) { button(.trash) }
            if others.count == 1 {
                button(others[0])
            } else if !others.isEmpty {
                Menu {
                    ForEach(others, id: \.self) { action in
                        Button(action.label, systemImage: action.symbol) { run(action) }
                    }
                } label: {
                    Text("More").frame(maxWidth: .infinity)
                }
                .controlSize(.large)
                .fillingWidth()
            }
        }
    }

    private func button(_ action: Model.Action) -> some View {
        Button(role: action == .trash ? .destructive : nil) {
            run(action)
        } label: {
            Label(action.label, systemImage: action.symbol).frame(maxWidth: .infinity)
        }
        .controlSize(.large)
    }
}
