import AppKit
import WebKit

typealias Object = [String: Any]
typealias Reply = (Any?, String?) -> Void

/// Accept Finder drops over the whole workspace. The web document never gets a file handle.
private final class DropSurface: NSView {
    var open: (([URL]) -> Void)?
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { .copy }
    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        guard let files = sender.draggingPasteboard.readObjects(
            forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]
        ) as? [URL], !files.isEmpty else { return false }
        open?(files)
        return true
    }
}

final class StudioApp: NSObject, NSApplicationDelegate, NSWindowDelegate,
                      WKNavigationDelegate, WKScriptMessageHandlerWithReply {
    private var window: NSWindow!
    private var view: WKWebView!
    private var entry: URL!
    private var workspace: Workspace!
    private var ready = false
    private var received = [URL]()

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.appearance = NSAppearance(named: .darkAqua)
        NSWindow.allowsAutomaticWindowTabbing = false
        installMenu()
        guard let resources = Bundle.main.resourceURL else { return failLaunch() }
        DispatchQueue.global(qos: .userInitiated).async {
            let result = Result { try RuntimeInventory.verify(resources: resources) }
            DispatchQueue.main.async {
                switch result {
                case .success(let runtime): self.openWorkspace(resources: resources, runtime: runtime)
                case .failure(let error): self.failLaunch(error.localizedDescription)
                }
            }
        }
    }

    private func openWorkspace(resources: URL, runtime: RuntimeInventory.Verified) {
        entry = resources.appendingPathComponent("Web/index.html")
        guard FileManager.default.isReadableFile(atPath: entry.path) else {
            return failLaunch("Cannot read Web/index.html.")
        }
        let bounds = NSScreen.main?.visibleFrame.size ?? NSSize(width: 1280, height: 820)
        let rect = NSRect(x: 0, y: 0, width: min(1570, bounds.width - 48), height: min(990, bounds.height - 48))
        window = NSWindow(contentRect: rect, styleMask: [.titled,.closable,.miniaturizable,.resizable,.fullSizeContentView],
                          backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.title = "Librarian Studio"
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.backgroundColor = NSColor(srgbRed: 0.086, green: 0.102, blue: 0.125, alpha: 1)
        window.minSize = NSSize(width: min(1000,bounds.width), height: min(620,bounds.height))
        window.center()
        window.setFrameAutosaveName("StudioWindow")
        window.delegate = self
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.preferences.javaScriptCanOpenWindowsAutomatically = false
        config.preferences.isFraudulentWebsiteWarningEnabled = false
        config.userContentController.addScriptMessageHandler(self, contentWorld: .page, name: "studio")
        let container = NSView(frame: rect)
        window.contentView = container
        view = WKWebView(frame: container.bounds, configuration: config)
        view.navigationDelegate = self
        view.allowsMagnification = false
        view.allowsBackForwardNavigationGestures = false
        view.autoresizingMask = [.width, .height]
        view.underPageBackgroundColor = window.backgroundColor
        container.addSubview(view)
        let drop = DropSurface(frame: container.bounds)
        drop.autoresizingMask = [.width, .height]
        drop.registerForDraggedTypes([.fileURL])
        drop.open = { [weak self] in self?.offer($0) }
        container.addSubview(drop)
        workspace = Workspace(window: window, runtime: runtime) { [weak self] in self?.send($0) }
        view.loadFileURL(entry, allowingReadAccessTo: entry.deletingLastPathComponent())
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    private func failLaunch(_ reason: String = "Cannot locate the app’s resources.") {
        NSApp.activate(ignoringOtherApps: true)
        let box = NSAlert()
        box.alertStyle = .critical
        box.messageText = "Librarian Studio cannot start"
        box.informativeText = "\(reason)\n\nReplace the entire app with a fresh copy of the same edition from your installation media. Keep your projects and libraries."
        box.addButton(withTitle: "Quit")
        box.runModal()
        NSApp.terminate(nil)
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        let trusted = action.request.url?.standardizedFileURL == entry.standardizedFileURL
        decisionHandler(trusted && action.targetFrame?.isMainFrame == true && !ready ? .allow : .cancel)
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage,
                               replyHandler reply: @escaping Reply) {
        guard message.webView === view, message.frameInfo.isMainFrame,
              message.frameInfo.request.url?.standardizedFileURL == entry.standardizedFileURL,
              let data = message.body as? Object, let op = data["op"] as? String else {
            return reply(nil, "Unexpected Studio request.")
        }
        if op == "ready" && !ready {
            ready = true
            reply(["drafts":workspace.recoveredCount, "rankOnly":workspace.runtime.rankOnly,
                   "localProfiles":workspace.runtime.localProfiles], nil)
            let pending = received
            received.removeAll()
            DispatchQueue.main.async {
                self.workspace.sendPendingOffer()
                if !pending.isEmpty { self.offer(pending) }
            }
            return
        }
        guard ready else { return reply(nil, "The workspace is still opening.") }
        workspace.dispatch(op, data, reply)
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        ready = false
        let detail = workspace.interrupted()
        let alert = NSAlert()
        alert.messageText = "The document view stopped"
        alert.informativeText = detail
        alert.addButton(withTitle: "Reload workspace")
        alert.beginSheetModal(for: window) { [weak self] _ in
            guard let self else { return }
            view.loadFileURL(entry, allowingReadAccessTo: entry.deletingLastPathComponent())
        }
    }

    private func send(_ event: Object) {
        guard ready else { return }
        view.callAsyncJavaScript("window.receive(event)", arguments: ["event": event],
                                 in: nil, in: .page, completionHandler: nil)
    }

    func application(_ sender: NSApplication, openFiles filenames: [String]) {
        offer(filenames.map { URL(fileURLWithPath: $0) })
        sender.reply(toOpenOrPrint: .success)
    }

    private func offer(_ urls: [URL]) {
        guard ready else { received.append(contentsOf: urls.prefix(2)); return }
        window.makeKeyAndOrderFront(nil)
        workspace.offer(urls)
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        window?.makeKeyAndOrderFront(nil)
        return true
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        NSApp.terminate(nil)
        return false
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard let workspace else { return .terminateNow }
        return workspace.canExit() ? .terminateNow : .terminateCancel
    }

    func applicationWillTerminate(_ notification: Notification) {
        workspace?.close()
        view?.configuration.userContentController.removeScriptMessageHandler(forName: "studio", contentWorld: .page)
    }

    private func installMenu() {
        let bar = NSMenu()
        NSApp.mainMenu = bar
        func menu(_ title: String) -> NSMenu {
            let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
            let result = NSMenu(title: title)
            bar.addItem(item)
            item.submenu = result
            return result
        }
        func command(_ m: NSMenu, _ title: String, _ id: String, _ key: String = "",
                     _ modifiers: NSEvent.ModifierFlags = .command) {
            let item = m.addItem(withTitle: title, action: #selector(runCommand(_:)), keyEquivalent: key)
            item.representedObject = id
            item.keyEquivalentModifierMask = modifiers
            item.target = self
        }
        let app = menu("Librarian Studio")
        app.addItem(withTitle: "About Librarian Studio", action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)), keyEquivalent: "")
        command(app, "Local models…", "models", ",")
        command(app, "System check…", "doctor")
        app.addItem(.separator())
        app.addItem(withTitle: "Hide Librarian Studio", action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        app.addItem(withTitle: "Quit Librarian Studio", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        let file = menu("File")
        command(file, "Open PDF…", "open", "o")
        command(file, "Open project…", "project", "o", [.shift,.command])
        command(file, "Import PDF to…", "importTo")
        command(file, "Scan from pixels…", "scanPdf")
        command(file, "Show project in Finder", "reveal")
        file.addItem(.separator())
        command(file, "Save block", "save", "s")
        command(file, "Recover drafts…", "recover")
        command(file, "OCR or Structure…", "reread")
        command(file, "Clean with AI…", "clean")
        command(file, "Export Markdown…", "export", "e")
        command(file, "Verify edition…", "verify")
        command(file, "Close project", "close", "w")
        let edit = menu("Edit")
        for (title, action, key) in [("Undo","undo:","z"), ("Redo","redo:","Z"),
                                      ("Cut","cut:","x"), ("Copy","copy:","c"),
                                      ("Paste","paste:","v"), ("Select All","selectAll:","a")] {
            edit.addItem(withTitle: title, action: Selector(action), keyEquivalent: key)
        }
        edit.addItem(.separator())
        command(edit, "Undo project change", "undo", "z", [.option,.command])
        command(edit, "Redo project change", "redo", "z", [.option,.shift,.command])
        command(edit, "Find in document…", "find", "f")
        let document = menu("View")
        command(document, "Go to page…", "go", "g")
        command(document, "Toggle inspector", "inspector", "i", [.shift,.command])
        command(document, "Actual size", "actual", "1")
        command(document, "Fit page", "fit", "0")
        command(document, "Zoom in", "zoomIn", "=")
        command(document, "Zoom out", "zoomOut", "-")
        command(document, "Refresh from disk", "refresh", "r")
        let windows = menu("Window")
        windows.addItem(withTitle: "Minimize", action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        windows.addItem(withTitle: "Zoom", action: #selector(NSWindow.performZoom(_:)), keyEquivalent: "")
        NSApp.windowsMenu = windows
        let help = menu("Help")
        command(help, "Studio guide", "help", "/", [.shift,.command])
        NSApp.helpMenu = help
    }

    @objc private func runCommand(_ sender: NSMenuItem) {
        if let id = sender.representedObject as? String, window?.attachedSheet == nil {
            send(["type":"command", "id":id])
        }
    }
}
