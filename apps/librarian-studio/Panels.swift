import AppKit
import UniformTypeIdentifiers

enum ItemKind: String {
    case pdf, project, edition, model, image
    var title: String {
        switch self {
        case .pdf: return "Choose a PDF"
        case .project: return "Open a Librarian project"
        case .edition: return "Choose a published edition folder"
        case .model: return "Choose a local GGUF model"
        case .image: return "Choose an image"
        }
    }
}

struct Location {
    let url: URL
    let kind: ItemKind
    var edition: URL?
    let reread: OCRRequest.Child?
    let revealOnly: Bool
    var ticket = UUID().uuidString
    var brief: Object {
        ["ticket": ticket, "kind": kind.rawValue, "name": url.lastPathComponent,
         "attached": edition != nil]
    }
}

@MainActor
enum Panels {
    static func pick(_ kind: ItemKind, in window: NSWindow, then: @escaping (URL?) -> Void) {
        let panel = NSOpenPanel()
        panel.title = kind.title
        panel.prompt = kind == .model ? "Use model" : "Open"
        panel.allowsMultipleSelection = false
        panel.canCreateDirectories = false
        panel.resolvesAliases = true
        panel.canChooseDirectories = kind == .project || kind == .edition
        panel.canChooseFiles = kind != .edition
        switch kind {
        case .pdf: panel.allowedContentTypes = [.pdf]
        case .project:
            // Opening a package can be reported as a file. The CLI validates its contents.
            panel.allowedContentTypes = [.folder, UTType(exportedAs: "com.nampara.librarian.studio.project", conformingTo: .package)]
        case .model: panel.allowedContentTypes = [UTType(filenameExtension: "gguf") ?? .data]
        case .image: panel.allowedContentTypes = [.png, .jpeg]
        case .edition: panel.treatsFilePackagesAsDirectories = true
        }
        panel.beginSheetModal(for: window) { response in
            then(response == .OK ? panel.url : nil)
        }
    }

    static func destination(for url: URL, suffix: String, title: String, in window: NSWindow,
                            then: @escaping (URL?, String?) -> Void) {
        let panel = NSSavePanel()
        panel.title = title
        panel.prompt = "Create"
        panel.nameFieldLabel = "New folder"
        panel.nameFieldStringValue = stem(url) + suffix
        panel.message = "Choose a new name. Studio never replaces an existing file or folder."
        panel.canCreateDirectories = true
        panel.isExtensionHidden = false
        panel.canSelectHiddenExtension = false
        panel.beginSheetModal(for: window) { response in
            guard response == .OK, let output = panel.url else { return then(nil, nil) }
            guard output.isFileURL, !FileManager.default.fileExists(atPath: output.path) else {
                return then(nil, "Choose a new name. The existing item was left in place.")
            }
            then(output, nil)
        }
    }

    static func stem(_ url: URL) -> String {
        var value = ""
        for c in url.deletingPathExtension().lastPathComponent {
            if value.utf8.count + c.utf8.count > 140 { break }
            if c == ":" || c.isNewline || c.asciiValue.map({ $0 < 32 }) == true { value += "_" }
            else { value.append(c) }
        }
        value = value.trimmingCharacters(in: .whitespacesAndNewlines.union(CharacterSet(charactersIn: ".")))
        return value.isEmpty ? "Document" : value
    }

    static func localProject(for source: URL) throws -> URL {
        let fm = FileManager.default
        let root = try fm.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
        let projects = root.appendingPathComponent("com.nampara.librarian.studio/Projects", isDirectory: true)
        try fm.createDirectory(at: projects, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let stem = stem(source)
        for i in 1...100 {
            let name = stem + (i == 1 ? "" : " \(i)") + ".librarian"
            let target = projects.appendingPathComponent(name)
            if !fm.fileExists(atPath: target.path) { return target }
        }
        return projects.appendingPathComponent(stem + "-" + UUID().uuidString + ".librarian")
    }

    static func confirm(_ title: String, _ detail: String, button: String, in window: NSWindow,
                        then: @escaping (Bool) -> Void) {
        let box = NSAlert()
        box.alertStyle = .warning
        box.messageText = title
        box.informativeText = detail
        box.addButton(withTitle: "Cancel")
        box.addButton(withTitle: button)
        box.beginSheetModal(for: window) { then($0 == .alertSecondButtonReturn) }
    }
}
