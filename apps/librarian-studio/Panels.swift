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

/// A private receipt authorizes one Finder selection, never a project.
/// Pin the physical parent before the job and the new folder and files
/// after a saved receipt. Check them again when the user clicks Show.
struct PrivateReviewDestination {
    private struct Identity: Equatable {
        let device: dev_t
        let inode: ino_t
        let birth, nanos, change, changeNanos: Int
    }

    private static func identity(_ url: URL, directory: Bool) -> Identity? {
        var info = stat()
        guard lstat(url.path, &info) == 0,
              info.st_mode & S_IFMT == (directory ? S_IFDIR : S_IFREG),
              directory || (info.st_nlink == 1 && info.st_size > 0) else { return nil }
        return Identity(device: info.st_dev, inode: info.st_ino,
                        birth: info.st_birthtimespec.tv_sec, nanos: info.st_birthtimespec.tv_nsec,
                        change: directory ? 0 : info.st_ctimespec.tv_sec,
                        changeNanos: directory ? 0 : info.st_ctimespec.tv_nsec)
    }

    private let parent: URL
    private let original: Identity
    private let folder: URL

    init?(_ output: URL) {
        let parent = output.deletingLastPathComponent()
        let folder = parent.appendingPathComponent(output.lastPathComponent + ".private-recovery",
                                                    isDirectory: false)
        var info = stat()
        guard let original = Self.identity(parent, directory: true),
              lstat(folder.path, &info) != 0, errno == ENOENT else { return nil }
        self.parent = parent
        self.original = original
        self.folder = folder
    }

    private func contents() -> [Identity]? {
        guard Self.identity(parent, directory: true) == original,
              let dir = Self.identity(folder, directory: true),
              let mark = Self.identity(folder.appendingPathComponent(".librarian-private-recovery"), directory: false),
              let receipt = Self.identity(folder.appendingPathComponent("recovery.json"), directory: false)
        else { return nil }
        return [dir, mark, receipt]
    }

    func selection() -> (() -> URL?)? {
        guard let saved = contents() else { return nil }
        return { contents() == saved ? folder : nil }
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

    static func importDestination(for url: URL, in window: NSWindow,
                                  then: @escaping (URL?, Bool, String?) -> Void) {
        // Consent is per PDF. Page scripts cannot select or remember this option.
        let choice = NSButton(checkboxWithTitle: "Try private OCR if Studio can’t verify the text",
                              target: nil, action: nil)
        choice.state = .off
        let note = NSTextField(wrappingLabelWithString:
            "Reads visible pages on this Mac. A separate .private-recovery folder may contain sensitive text. Choose a private location.")
        note.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        note.textColor = .secondaryLabelColor
        note.preferredMaxLayoutWidth = 356
        let options = NSStackView(views: [choice, note])
        options.orientation = .vertical
        options.alignment = .leading
        options.spacing = 4
        options.edgeInsets = NSEdgeInsets(top: 8, left: 0, bottom: 8, right: 0)
        options.setFrameSize(options.fittingSize)
        destination(for: url, suffix: ".librarian", title: "Import PDF to", in: window,
                    accessory: options) { target, error in
            guard let target, choice.state == .on else { return then(target, false, error) }
            // Keep the proposed leaf literal. Pin the same physical parent for
            // the worker and for a later Finder selection, even through an alias.
            let parent = target.deletingLastPathComponent().resolvingSymlinksInPath()
            then(parent.appendingPathComponent(target.lastPathComponent, isDirectory: false), true, nil)
        }
    }

    static func destination(for url: URL, suffix: String, title: String, in window: NSWindow,
                            accessory: NSView? = nil, then: @escaping (URL?, String?) -> Void) {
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
        if let accessory { panel.accessoryView = accessory }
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
