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

/// Match Web/base.css and the book in Web/icons.js without loading bundled assets.
private final class LaunchSurface: NSView {
    private static func color(_ rgb: Int) -> NSColor {
        NSColor(srgbRed: CGFloat(rgb >> 16) / 255, green: CGFloat((rgb >> 8) & 255) / 255,
                blue: CGFloat(rgb & 255) / 255, alpha: 1)
    }

    static let background = color(0x11161c)
    let status = NSTextField(labelWithString: "Verifying local resources…")
    override var isFlipped: Bool { true }

    override init(frame: NSRect) {
        super.init(frame: frame)
        autoresizingMask = [.width, .height]
        wantsLayer = true
        layerContentsRedrawPolicy = .duringViewResize
        layer?.backgroundColor = Self.background.cgColor
        let brand = NSMutableAttributedString(string: "Librarian", attributes: [
            .font: NSFont.systemFont(ofSize: 32, weight: .semibold), .kern: -0.9,
            .foregroundColor: Self.color(0xe8edf3)])
        brand.append(NSAttributedString(string: " Studio", attributes: [
            .font: NSFont.systemFont(ofSize: 32), .kern: -0.9, .foregroundColor: Self.color(0xa2adbc)]))
        let title = NSTextField(labelWithAttributedString: brand)
        status.font = .systemFont(ofSize: 15)
        status.textColor = Self.color(0xacbaca)
        for label in [title, status] {
            label.translatesAutoresizingMaskIntoConstraints = false
            addSubview(label)
            label.centerXAnchor.constraint(equalTo: centerXAnchor).isActive = true
        }
        title.centerYAnchor.constraint(equalTo: centerYAnchor, constant: 14).isActive = true
        status.topAnchor.constraint(equalTo: title.bottomAnchor, constant: 10).isActive = true
    }

    required init?(coder: NSCoder) { return nil }

    override func draw(_ dirtyRect: NSRect) {
        let glow = NSGradient(starting: Self.color(0x162333), ending: Self.background)
        glow?.draw(in: bounds, relativeCenterPosition: .zero)
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        context.saveGState()
        defer { context.restoreGState() }
        context.translateBy(x: bounds.midX.rounded() - 24, y: bounds.midY.rounded() - 70)
        context.scaleBy(x: 2, y: 2)
        context.setStrokeColor(Self.color(0x67b1ff).cgColor)
        context.setLineWidth(1.8)
        context.setLineJoin(.round)
        context.setLineCap(.round)
        context.addLines(between: [.init(x: 3, y: 5), .init(x: 8, y: 3), .init(x: 21, y: 6),
                                   .init(x: 21, y: 18), .init(x: 8, y: 15), .init(x: 3, y: 17)])
        context.closePath()
        context.addLines(between: [.init(x: 8, y: 3), .init(x: 8, y: 15)])
        context.addLines(between: [.init(x: 3, y: 17), .init(x: 3, y: 20), .init(x: 8, y: 18), .init(x: 20, y: 21)])
        context.addLines(between: [.init(x: 12, y: 7), .init(x: 18, y: 8.4)])
        context.strokePath()
    }
}

@MainActor
final class StudioApp: NSObject, NSApplicationDelegate, NSWindowDelegate,
                      WKNavigationDelegate, WKScriptMessageHandlerWithReply {
    private var window: NSWindow!
    private var view: WKWebView!
    private var entry: URL!
    private var workspace: Workspace!
    private var launch: LaunchSurface?
    private var opening: WKNavigation?
    private var stopping = false
    private var ready = false
    private var received = [URL]()

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.appearance = NSAppearance(named: .darkAqua)
        NSWindow.allowsAutomaticWindowTabbing = false
        installMenu()
        showWindow()
        guard let resources = Bundle.main.resourceURL else { return failLaunch() }
        DispatchQueue.global(qos: .userInitiated).async {
            let result = Result { try RuntimeInventory.verify(resources: resources) }
            DispatchQueue.main.async {
                guard !self.stopping else { return }
                switch result {
                case .success(let runtime): self.openWorkspace(resources: resources, runtime: runtime)
                case .failure(let error): self.failLaunch(error.localizedDescription)
                }
            }
        }
    }

    private func showWindow() {
        let bounds = NSScreen.main?.visibleFrame.size ?? NSSize(width: 1280, height: 820)
        let rect = NSRect(x: 0, y: 0, width: min(1570, bounds.width - 48), height: min(990, bounds.height - 48))
        window = NSWindow(contentRect: rect, styleMask: [.titled,.closable,.miniaturizable,.resizable,.fullSizeContentView],
                          backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.title = "Librarian Studio"
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.backgroundColor = LaunchSurface.background
        window.minSize = NSSize(width: min(1000,bounds.width), height: min(620,bounds.height))
        window.center()
        window.setFrameAutosaveName("StudioWindow")
        window.delegate = self
        let container = NSView(frame: rect)
        window.contentView = container
        let surface = LaunchSurface(frame: container.bounds)
        launch = surface
        container.addSubview(surface)
        let drop = DropSurface(frame: container.bounds)
        drop.autoresizingMask = [.width, .height]
        drop.registerForDraggedTypes([.fileURL])
        drop.open = { [weak self] in self?.offer($0) }
        container.addSubview(drop)
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    private func openWorkspace(resources: URL, runtime: RuntimeInventory.Verified) {
        entry = resources.appendingPathComponent("Web/index.html")
        guard FileManager.default.isReadableFile(atPath: entry.path) else {
            return failLaunch("Cannot read Web/index.html.")
        }
        guard let launch, let container = launch.superview else { return }
        launch.status.stringValue = "Opening workspace…"
        window.displayIfNeeded()
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.preferences.javaScriptCanOpenWindowsAutomatically = false
        config.preferences.isFraudulentWebsiteWarningEnabled = false
        config.userContentController.addScriptMessageHandler(self, contentWorld: .page, name: "studio")
        view = WKWebView(frame: container.bounds, configuration: config)
        view.navigationDelegate = self
        view.allowsMagnification = false
        view.allowsBackForwardNavigationGestures = false
        view.autoresizingMask = [.width, .height]
        view.underPageBackgroundColor = window.backgroundColor
        container.addSubview(view, positioned: .below, relativeTo: launch)
        workspace = Workspace(window: window, runtime: runtime) { [weak self] in self?.send($0) }
        loadPage()
    }

    private func loadPage() {
        opening = view.loadFileURL(entry, allowingReadAccessTo: entry.deletingLastPathComponent())
        if opening == nil { pageFailed("Cannot open Web/index.html.") }
    }

    private func failLaunch(_ reason: String = "Cannot locate the app’s resources.") {
        guard !stopping else { return }
        stopping = true
        window?.orderOut(nil)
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
        let trusted = webView === view && action.request.url?.standardizedFileURL == entry.standardizedFileURL
        decisionHandler(trusted && action.targetFrame?.isMainFrame == true && !ready && !stopping ? .allow : .cancel)
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        if let opening, navigation === opening { pageFailed(error.localizedDescription) }
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        if let opening, navigation === opening { pageFailed(error.localizedDescription) }
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        guard let opening, navigation === opening else { return }
        // The deferred script posts ready before load, but neither event guarantees a paint.
        // Wait for WebKit's screen update without copying the full window.
        let update = WKSnapshotConfiguration()
        update.afterScreenUpdates = true
        update.rect = CGRect(x: 0, y: 0, width: 1, height: 1)
        webView.takeSnapshot(with: update) { [weak self] image, error in
            guard let self, self.opening === opening else { return }
            guard image != nil, self.ready else {
                return self.pageFailed(error?.localizedDescription ?? "The workspace did not connect.")
            }
            self.opening = nil
            self.launch?.removeFromSuperview()
            self.launch = nil
            self.window.makeFirstResponder(self.view)
            self.workspace.sendPendingOffer()
            let pending = self.received
            self.received.removeAll()
            if !pending.isEmpty { self.offer(pending) }
        }
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage,
                               replyHandler reply: @escaping Reply) {
        guard !stopping, message.webView === view, message.frameInfo.isMainFrame,
              message.frameInfo.request.url?.standardizedFileURL == entry.standardizedFileURL,
              let data = message.body as? Object, let op = data["op"] as? String else {
            return reply(nil, "Unexpected Studio request.")
        }
        if op == "ready" && !ready && opening != nil {
            ready = true
            reply(["drafts":workspace.recoveredCount, "rankOnly":workspace.runtime.rankOnly,
                   "localProfiles":workspace.runtime.localProfiles], nil)
            return
        }
        guard ready else { return reply(nil, "The workspace is still opening.") }
        workspace.dispatch(op, data, reply)
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        guard !stopping, webView === view, ready || opening != nil else { return }
        ready = false
        pageFailed(workspace.interrupted())
    }

    private func pageFailed(_ detail: String) {
        opening = nil
        ready = false
        launch?.status.stringValue = "Workspace unavailable"
        let alert = NSAlert()
        alert.messageText = launch == nil ? "The document view stopped" : "The workspace could not open"
        alert.informativeText = detail
        alert.addButton(withTitle: "Reload workspace")
        if launch != nil { alert.addButton(withTitle: "Quit") }
        alert.beginSheetModal(for: window) { [weak self] choice in
            guard let self, !self.stopping else { return }
            if choice == .alertSecondButtonReturn { return NSApp.terminate(nil) }
            guard choice == .alertFirstButtonReturn else { return }
            launch?.status.stringValue = "Opening workspace…"
            loadPage()
        }
    }

    private func send(_ event: Object) {
        guard ready, opening == nil else { return }
        view.callAsyncJavaScript("window.receive(event)", arguments: ["event": event],
                                 in: nil, in: .page, completionHandler: nil)
    }

    func application(_ sender: NSApplication, openFiles filenames: [String]) {
        offer(filenames.map { URL(fileURLWithPath: $0) })
        sender.reply(toOpenOrPrint: .success)
    }

    private func offer(_ urls: [URL]) {
        guard !stopping else { return }
        guard ready, opening == nil else {
            // Two URLs already identify a multi-file offer. Keep the opening queue bounded.
            received.append(contentsOf: urls.prefix(2 - received.count))
            return
        }
        window.makeKeyAndOrderFront(nil)
        workspace.offer(urls)
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        guard !stopping else { return false }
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
        stopping = true
        ready = false
        opening = nil
        view?.navigationDelegate = nil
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
        command(document, "Sections…", "sections", "j")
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
