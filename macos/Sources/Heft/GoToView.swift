import SwiftUI

/// The Finder's Go to Folder, for the map: type a path, Tab finishes a name.
struct GoToView: View {
    /// Relative paths start here: the folder on screen.
    var base: String
    var go: (String) -> Void
    var cancel: () -> Void
    @State private var text = ""
    @State private var problem: String?
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Go to Folder").font(.headline)
            TextField("Path", text: $text, prompt: Text("~/Movies"))
                .textFieldStyle(.roundedBorder)
                .focused($focused)
                .onKeyPress(.tab) {
                    if let first = matches.first { text = first }
                    return .handled
                }
                .onChange(of: text) { problem = nil }
            VStack(alignment: .leading, spacing: 0) {
                ForEach(matches.prefix(6), id: \.self) { match in
                    Button {
                        text = match
                    } label: {
                        Label(match, systemImage: "folder").lineLimit(1).truncationMode(.head)
                            .padding(.vertical, 3)
                    }
                    .buttonStyle(.plain)
                    .focusable(false)
                }
                Spacer(minLength: 0)
            }
            .frame(height: 138, alignment: .top)
            HStack {
                if let problem { Text(problem).foregroundStyle(.red).lineLimit(1) }
                Spacer()
                Button("Cancel", role: .cancel, action: cancel).keyboardShortcut(.cancelAction)
                Button("Go", action: submit).keyboardShortcut(.defaultAction).disabled(text.isEmpty)
            }
        }
        .padding(20)
        .frame(width: 460)
        .onAppear { focused = true }
    }

    private var matches: [String] { PathText.completions(of: text, base: base) }

    private func submit() {
        let path = PathText.expand(text, base: base)
        if FileManager.default.fileExists(atPath: path) {
            go(path)
        } else {
            problem = "There’s nothing at that path."
        }
    }
}

enum PathText {
    /// A typed path as a full one: `~` is the home folder, and anything not
    /// starting with `/` is taken from `base`.
    static func expand(_ text: String, base: String) -> String {
        let text = text.trimmingCharacters(in: .whitespaces)
        let path = (text as NSString).expandingTildeInPath
        let full = path.hasPrefix("/") ? path : base + "/" + path
        return (full as NSString).standardizingPath
    }

    /// The folders a typed path could be the start of, as typed. Hidden ones
    /// only when the name starts with a dot.
    static func completions(of text: String, base: String) -> [String] {
        guard !text.isEmpty else { return [] }
        let cut = text.lastIndex(of: "/").map { text.index(after: $0) } ?? text.startIndex
        let (folder, partial) = (String(text[..<cut]), text[cut...].lowercased())
        let url = URL(fileURLWithPath: expand(folder.isEmpty ? "." : folder, base: base), isDirectory: true)
        let options: FileManager.DirectoryEnumerationOptions =
            partial.hasPrefix(".") ? [] : .skipsHiddenFiles
        let inside = try? FileManager.default.contentsOfDirectory(
            at: url, includingPropertiesForKeys: [.isDirectoryKey], options: options)
        return (inside ?? [])
            .filter { (try? $0.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true }
            .map(\.lastPathComponent)
            .filter { $0.lowercased().hasPrefix(partial) }
            .sorted { $0.localizedStandardCompare($1) == .orderedAscending }
            .map { folder + $0 + "/" }
    }
}
