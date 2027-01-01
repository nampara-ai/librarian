import AppKit

/// File capabilities live as long as this workspace. Page scripts only receive opaque tickets.
/// All CLI calls use a private executable and individually constructed arguments.
@MainActor
final class Workspace {
    let window: NSWindow
    let runtime: RuntimeInventory.Verified
    var cli: URL { runtime.cli }
    let emit: (Object) -> Void
    var current: Location?
    var worker: SessionWorker?
    var active: StudioJob?
    // Only a validated CLI inventory can enable optional bundled engines.
    var structureInstalled: Bool?
    var paddleAssetsPresent = false
    private let pressure = DispatchSource.makeMemoryPressureSource(
        eventMask: [.normal, .warning, .critical], queue: .main)
    private var memoryPressure = false
    // After a renderer failure or critical pressure, wait for a successful
    // serial publication before asking for a helper again.
    var recoverWithOneRenderer = false
    var canSplitRendering: Bool {
        let info = ProcessInfo.processInfo
        return !memoryPressure && info.activeProcessorCount >= 4 &&
            info.physicalMemory >= 8 * 1024 * 1024 * 1024 &&
            !info.isLowPowerModeEnabled && [.nominal, .fair].contains(info.thermalState)
    }
    var model: URL?
    #if !RANK_ONLY
    var service: StudioService?
    #endif
    var revision = ""
    private(set) var sourceDigest = ""
    private(set) var pageCount = 0
    var sensitive: [Int] = []
    var uncertainReferences: [Int]?
    var dirty = false
    private var checkedReadings = false
    var writing = false
    var switching = false
    private var locations = [Location]()
    // This capability expires with the next private review. It is not a Location.
    var privateSelection: (ticket: String, resolve: () -> URL?)?
    private var generation = UUID()

    // The page process is disposable. Keep the most recent unsaved form on
    // the native side as well. Never journal drafts, expose paths to WebKit
    // or replay a change automatically after a lost acknowledgement.
    private struct Draft {
        let key = UUID().uuidString
        let location: Location
        let revision: String
        let fields: Object
    }
    private var editing: Draft?
    private var recovered: [Draft] = []
    var recoveredCount: Int { recovered.count }

    private func setDraft(_ data: Object, _ reply: Reply) {
        guard matches(data), let current else { return reply(nil,"This project is no longer open.") }
        dirty = data["value"] as? Bool == true
        guard dirty else {
            editing = nil
            return reply(true,nil)
        }
        guard let fields = data["draft"] as? Object,
              let kind = fields["kind"] as? String, ["block","insert"].contains(kind),
              let expected = data["revision"] as? String, expected == revision else {
            return reply(nil,"The project changed. Copy this draft before leaving.")
        }
        editing = Draft(location: current, revision: expected, fields: fields)
        reply(true,nil)
    }

    private func keepDraft() {
        if let editing {
            recovered.append(editing)
            self.editing = nil
        }
        dirty = false
    }

    private func readDraft(_ data: Object, _ reply: Reply) {
        let index = data["index"] as? Int ?? 0
        guard recovered.indices.contains(index) else { return reply(NSNull(),nil) }
        let item = recovered[index]
        let same = current?.url.standardizedFileURL == item.location.url.standardizedFileURL
            && item.location.binding != nil && current?.binding == item.location.binding
        let body: Object = ["key":item.key, "draft":item.fields, "count":recovered.count,
                            "project":item.location.brief, "revision":item.revision,
                            "here":same, "matches":same && revision == item.revision]
        reply(body,nil)
    }


    init(window: NSWindow, runtime: RuntimeInventory.Verified, emit: @escaping (Object) -> Void) {
        self.window = window
        self.runtime = runtime
        self.emit = emit
        pressure.setEventHandler { [weak self] in
            guard let self else { return }
            self.memoryPressure = self.pressure.data != .normal
        }
        pressure.activate()
    }

    var environment: [String: String] {
        // Don't pass provider keys, runtime overrides, loader paths or proxy configuration.
        ["PATH":"/usr/bin:/bin:/usr/sbin:/sbin", "HOME": NSHomeDirectory(),
         "TMPDIR": NSTemporaryDirectory(), "LANG":"en_US.UTF-8", "RAYON_NUM_THREADS":"2"]
    }

    @discardableResult
    func remember(_ url: URL, as kind: ItemKind, edition: URL? = nil, reread: OCRRequest.Child? = nil,
                  revealOnly: Bool = false, binding: String? = nil) -> Location {
        let location = Location(url: url, kind: kind, edition: edition, reread: reread, revealOnly: revealOnly, binding: binding)
        locations.append(location)
        if locations.count > 96 { locations.removeFirst() }
        return location
    }

    func resolve(_ ticket: Any?, forReveal: Bool = false) -> Location? {
        guard let key = ticket as? String else { return nil }
        if current?.ticket == key { return current }
        if let draft = recovered.last(where: { $0.location.ticket == key }) { return draft.location }
        return locations.last { $0.ticket == key && (forReveal || !$0.revealOnly) }
    }

    private var pendingOffer: Location?

    func sendPendingOffer() {
        if let item = pendingOffer { emit(["type":"offer","item":item.brief]) }
    }

    func offer(_ urls: [URL]) {
        guard pendingOffer == nil else {
            return emit(["type":"notice","message":"A document is already waiting. Try opening this one after it."])
        }
        guard !busy else { return emit(["type":"notice","message":"Finish the current operation before opening another document."]) }
        let message = "Drop one PDF or Librarian project. Use the terminal queue for a folder of PDFs."
        guard urls.count == 1, let url = urls.first, url.isFileURL else {
            return emit(["type":"notice", "message":message])
        }
        let ext = url.pathExtension.lowercased()
        if ext != "pdf" && ext != "librarian" {
            // Older save panels and the terminal can create plain project
            // folders. Accept a recognizable folder here. The CLI still
            // validates the entire project before it can be viewed.
            guard ["blocks.json", "history.json", "source.pdf"].allSatisfy({ name in
                let file = url.appendingPathComponent(name)
                return (try? file.resourceValues(forKeys:[.isRegularFileKey]))?.isRegularFile == true
            }) else { return emit(["type":"notice", "message":message]) }
        }
        let item = remember(url, as: ext == "pdf" ? .pdf : .project)
        pendingOffer = item
        sendPendingOffer()
    }

    var busy: Bool { active != nil || switching || writing || window.attachedSheet != nil }

    func dispatch(_ op: String, _ data: Object, _ reply: @escaping Reply) {
        switch op {
        case "takeOffer":
            guard let pendingOffer, pendingOffer.ticket == data["ticket"] as? String else {
                return reply(nil, "Open the document again.")
            }
            self.pendingOffer = nil
            reply(true, nil)
        case "reviewSelection":
            // Only remember whether quitting would drop pending choices.
            if matches(data), let value = data["value"] as? Bool { checkedReadings = value }
            reply(true,nil)
        case "dirty":
            setDraft(data,reply)
        case "recover":
            readDraft(data,reply)
        case "retainDraft":
            guard matches(data), let editing, editing.revision == data["revision"] as? String else {
                return reply(nil,"No saved draft matches this version. Copy the fields before leaving.")
            }
            guard recovered.count < 12 else {
                return reply(nil,"Open Recover drafts and remove a draft before keeping another.")
            }
            keepDraft()
            reply(recovered.count,nil)
        case "discardDraft":
            guard let key = data["key"] as? String else { return reply(nil,"Select the draft again.") }
            recovered.removeAll { $0.key == key }
            reply(recovered.count,nil)
        case "cancel":
            active?.cancel()
            reply(active != nil, nil)
        case "session":
            guard matches(data), let worker, let request = data["request"] as? Object else {
                return reply(nil, "Open this project again.")
            }
            let action = (request["action"] as? Object)?["op"] as? String ?? ""
            let write = ["edit", "mark", "inspection", "accept", "undo", "redo"].contains(action)
            let refresh = request["op"] as? String == "refresh"
            let snapshot = request["op"] as? String == "snapshot"
            guard !switching, !(write || refresh) || !busy else { return reply(nil, "The project is busy.") }
            if write { writing = true }
            if refresh { switching = true }
            worker.send(request) { [weak self] response in
                guard let self, self.worker === worker else { return reply(nil, "The project changed.") }
                if write { self.writing = false }
                if refresh { self.switching = false }
                if let result = response["result"] as? Object {
                    if write || refresh {
                        self.adoptVersion(result)
                    } else if snapshot, let version = result["version"] as? Object,
                              !self.revision.isEmpty, !self.sourceDigest.isEmpty,
                              version["revision"] as? String == self.revision,
                              version["source_blake3"] as? String == self.sourceDigest {
                        // A write acknowledges the version. Its following snapshot
                        // carries the review pages. A late reply must never rewind it.
                        self.adoptReferencePages(result)
                    }
                }
                reply(response, nil)
            }
        case "reveal":
            if let link = privateSelection, data["ticket"] as? String == link.ticket {
                guard let folder = link.resolve() else {
                    return reply(nil, "The private review folder moved or changed. Check the saved files directly.")
                }
                NSWorkspace.shared.activateFileViewerSelecting([folder])
                return reply(true, nil)
            }
            guard let item = resolve(data["ticket"], forReveal: true) else { return reply(nil, "That item is no longer open.") }
            NSWorkspace.shared.activateFileViewerSelecting([item.url])
            reply(true, nil)
        default:
            guard !busy else { return reply(nil, "Finish the current operation first.") }
            switch op {
            case "pick":
                guard let name = data["kind"] as? String, let kind = ItemKind(rawValue: name),
                      [.pdf,.project,.edition].contains(kind) else { return reply(nil, "Choose a supported item.") }
                Panels.pick(kind, in: window) { url in
                    guard let url else { return reply(NSNull(),nil) }
                    reply(self.remember(url, as: kind).brief, nil)
                }
            case "open":
                guard let target = resolve(data["ticket"]), target.kind == .project else {
                    return reply(nil, "Select the project again.")
                }
                var edition = target.edition
                if let supplied = data["edition"] {
                    guard let folder = resolve(supplied), folder.kind == .edition else {
                        return reply(nil, "Select an edition folder.")
                    }
                    edition = folder.url
                }
                if data["detach"] as? Bool == true { edition = nil }
                let draft = data["draftAction"] as? String
                if let draft {
                    guard target.ticket == current?.ticket, ["keep","discard"].contains(draft) else {
                        return reply(nil,"The project changed. Check the draft and try again.")
                    }
                    if draft == "keep" {
                        guard let editing, editing.location.ticket == target.ticket else {
                            return reply(nil,"Copy the fields before leaving. The saved draft is unavailable.")
                        }
                        guard recovered.count < 12 else {
                            return reply(nil,"Remove a retained draft before keeping another.")
                        }
                    }
                }
                open(target, edition: edition, page: data["page"], draftAction: draft, reply)
            case "close":
                guard matches(data) else { return reply(nil, "This project has changed.") }
                close()
                reply(true,nil)
            case "configure":
                configure(data, reply)
            case "job":
                runJob(data, reply)
            default:
                reply(nil, "Unsupported Studio action.")
            }
        }
    }

    func matches(_ data: Object) -> Bool {
        guard let item = current else { return false }
        return item.ticket == data["project"] as? String
    }

    private func adoptVersion(_ summary: Object) {
        if let version = summary["version"] as? Object, let value = version["revision"] as? String {
            if revision != value { uncertainReferences = nil }
            revision = value
            sourceDigest = version["source_blake3"] as? String ?? ""
        }
        if let pages = summary["pages"] as? [Object] { pageCount = pages.count }
        if let pages = summary["sensitive_pages"] as? [Int] { sensitive = pages }
        if summary["uncertain_reference_pages"] != nil { adoptReferencePages(summary) }
    }

    private func adoptReferencePages(_ summary: Object) {
        uncertainReferences = (summary["uncertain_reference_pages"] as? [Any]).flatMap {
            OCRRequest.indices($0, through: pageCount)
        }
    }

    private func open(_ target: Location, edition: URL?, page: Any?, draftAction: String?, _ reply: @escaping Reply) {
        let url = target.url
        let pending = editing?.key
        switching = true
        let epoch = generation
        var args = ["--json","studio","session",url.path]
        if let edition { args += ["--edition",edition.path] }
        let next = SessionWorker(executable: cli, arguments: args, environment: environment)
        next.send(["op":"snapshot","include_binding":true]) { [self] response in
            guard epoch == generation else { next.close(); return reply(nil, "The view was closed.") }
            switching = false
            guard var summary = response["result"] as? Object, let pages = summary["pages"] as? [Object],
                  !pages.isEmpty, (summary["version"] as? Object)?["revision"] is String else {
                next.close()
                let error = (response["error"] as? Object)?["message"] as? String ?? "Check the project files in Finder."
                return reply(nil, "Could not open the project. \(error)")
            }
            // Compare before replacing the worker or touching the unsaved draft.
            // Only a fresh user selection may take us to a new copy at this URL.
            guard let binding = summary.removeValue(forKey:"binding") as? String, isDigest(binding),
                  target.binding == nil || target.binding == binding else {
                next.close()
                return reply(nil, "The project folder or block map changed. Keep your draft and choose the intended copy with Open project.")
            }
            if let child = target.reread, !child.matches(summary, pages: pages, page: page) {
                next.close()
                return reply(nil, "The reread copy changed or the requested page is unavailable. Open the project separately to inspect it.")
            }
            guard pending == editing?.key else {
                next.close()
                return reply(nil, "The draft changed. Check the fields and try again.")
            }
            // Commit the choice only when the replacement session is ready.
            // A failed reopen leaves the same unsaved fields available for retry.
            if draftAction == "discard" { editing = nil }
            worker?.close()
            worker = next
            // Only the result ticket stays pinned. The live project can advance to another revision.
            let item = remember(url, as: .project, edition: edition, binding: binding)
            current = item
            checkedReadings = false
            sensitive = []
            uncertainReferences = nil
            adoptVersion(summary)
            keepDraft()
            window.title = item.url.lastPathComponent + " — Librarian Studio"
            reply(["project":item.brief, "summary":summary, "drafts":recovered.count], nil)
        }
    }

    private func forgetModel() {
        model = nil
        #if !RANK_ONLY
        service = nil
        #endif
    }

    private func configure(_ data: Object, _ reply: @escaping Reply) {
        switch data["kind"] as? String {
        case "standalone":
            guard !runtime.localProfiles.isEmpty else {
                return reply(nil, "This installation has no bundled GGUF engine.")
            }
            Panels.pick(.model, in: window) { url in
                guard let url else { return reply(NSNull(),nil) }
                guard url.isFileURL, url.pathExtension.lowercased() == "gguf" else { return reply(nil,"Choose a GGUF file.") }
                self.forgetModel()
                self.model = url
                reply(["kind":"standalone","name":url.lastPathComponent],nil)
            }
        #if !RANK_ONLY
        case "service":
            StudioService.configure(in: window, current: service) { configured in
                guard let configured else { return reply(NSNull(),nil) }
                self.model = nil
                self.service = configured
                reply(["kind":"service", "name":configured.model, "profile":configured.profile,
                       "cacheDecisions":configured.token.isEmpty],nil)
            }
        #endif
        case "forget":
            forgetModel()
            reply(true,nil)
        default: reply(nil, runtime.rankOnly ? "Choose a GGUF file on this Mac." : "Choose a local runtime.")
        }
    }

    func close() {
        keepDraft()
        generation = UUID()
        worker?.close()
        current = nil
        checkedReadings = false
        worker = nil
        writing = false
        switching = false
        dirty = false
        revision = ""
        uncertainReferences = nil
        sourceDigest = ""
        pageCount = 0
        sensitive = []
        window.title = "Librarian Studio"
    }

    func interrupted() -> String {
        let location = current
        var message = editing != nil ? "The last received draft is in memory. Check it after reloading. " : dirty ? "Unsaved changes may have been lost. " : ""
        if writing { message += "A save may have finished. Check the project before editing again. " }
        if let active {
            active.cancel()
            message += "The running job was asked to stop. Check its destination before starting again. "
        }
        close()
        forgetModel()
        if let location { message += "\nOpen this project again to inspect saved changes.\n\(location.url.path)" }
        return message.isEmpty ? "Reload to open a document." : message
    }

    func canExit() -> Bool {
        guard !busy else {
            emit(["type":"notice","message":"Finish or cancel the current operation before quitting."])
            return false
        }
        guard dirty || checkedReadings || !recovered.isEmpty else { return true }
        let box = NSAlert()
        box.messageText = "Discard unsaved work and quit?"
        box.informativeText = recovered.isEmpty ? "Saved revisions stay in the project." :
            "Recover drafts contains unsaved work. It is held only in memory until you quit. Saved revisions stay in the project."
        if checkedReadings { box.informativeText += " Quitting clears your checked readings without applying them." }
        box.addButton(withTitle: "Keep editing")
        box.addButton(withTitle: "Discard and quit")
        return box.runModal() == .alertSecondButtonReturn
    }
}
