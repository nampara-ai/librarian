import AppKit
import Darwin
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
    let binding: String?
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
        panel.resolvesAliases = kind != .image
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

    // Pin the selection before returning to the event loop. Only the child reads the bytes.
    static func openImage(_ url: URL) -> (file: FileHandle, stamp: String)? {
        guard url.isFileURL else { return nil }
        let fd = Darwin.open(url.path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)
        guard fd >= 0 else { return nil }
        var info = stat()
        guard fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG,
              info.st_size >= 0, info.st_size <= 64 * 1024 * 1024 else {
            Darwin.close(fd)
            return nil
        }
        let m = info.st_mtimespec, c = info.st_ctimespec
        let stamp = "\(info.st_ino):\(info.st_size):\(m.tv_sec):\(m.tv_nsec):\(c.tv_sec):\(c.tv_nsec)"
        return (FileHandle(fileDescriptor: fd, closeOnDealloc: true), stamp)
    }

    static func destination(for url: URL, suffix: String, title: String, in window: NSWindow,
                            then: @escaping (URL?, String?) -> Void) {
        let panel = NSSavePanel()
        panel.title = title
        panel.prompt = "Create"
        panel.nameFieldLabel = "New folder"
        panel.nameFieldStringValue = stem(url) + suffix
        let project = suffix.hasSuffix(".librarian")
        if project {
            panel.allowedContentTypes = [UTType(exportedAs:"com.nampara.librarian.studio.project", conformingTo:.package)]
            panel.allowsOtherFileTypes = false
        }
        panel.message = project
            ? "Save a new .librarian project. The original stays unchanged."
            : "Choose a new name. Studio never replaces an existing file or folder."
        panel.canCreateDirectories = true
        panel.isExtensionHidden = false
        panel.canSelectHiddenExtension = false
        panel.beginSheetModal(for: window) { response in
            guard response == .OK, var output = panel.url else { return then(nil, nil) }
            if project && output.pathExtension.lowercased() != "librarian" {
                output = output.appendingPathExtension("librarian")
            }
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
