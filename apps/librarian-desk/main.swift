import AppKit
import WebKit

private let requestLimit = 256 * 1024
private let replyLimit = 8 * 1024 * 1024

private enum BridgeError: Error {
    case invalidReply
}

private final class Host {
    private let task = Process()
    private let input = Pipe()
    private let output = Pipe()
    private let queue = DispatchQueue(label: "librarian.library")
    private var buffered = Data()
    private var pending = 0
    private var changingSettings = 0
    private var draft = false
    var settingsAtRisk: Bool { active && (draft || changingSettings > 0) }
    private var active = false

    func start(_ path: URL) throws {
        var args = ["gui", "--pipe"]
        var rest = Array(CommandLine.arguments.dropFirst())
        while !rest.isEmpty {
            let flag = rest.removeFirst()
            if ["--library", "--config"].contains(flag), !rest.isEmpty {
                let value = rest.removeFirst()
                if (value as NSString).isAbsolutePath {
                    args.append(contentsOf: [flag, value])
                }
            }
        }
        task.executableURL = path
        task.currentDirectoryURL = FileManager.default.homeDirectoryForCurrentUser
        task.arguments = args
        task.standardInput = input
        task.standardOutput = output
        task.standardError = FileHandle.nullDevice
        try task.run()
        active = true
    }

    private func readReply() throws -> Any {
        let read = output.fileHandleForReading
        while true {
            if let end = buffered.firstIndex(of: 10) {
                let row = buffered[..<end]
                guard row.count <= replyLimit else { throw BridgeError.invalidReply }
                let object = try JSONSerialization.jsonObject(with: row)
                buffered.removeSubrange(...end)
                return object
            }
            if buffered.count > replyLimit { throw BridgeError.invalidReply }
            var packet = [UInt8](repeating: 0, count: 65536)
            let bytes = packet.withUnsafeMutableBytes { Darwin.read(read.fileDescriptor, $0.baseAddress, $0.count) }
            if bytes < 0 && errno == EINTR { continue }
            guard bytes > 0 else { throw BridgeError.invalidReply }
            buffered.append(contentsOf: packet.prefix(bytes))
        }
    }

    func request(_ data: Data, settings: Bool = false, _ reply: @escaping (Any?, String?) -> Void) {
        guard active, task.isRunning else {
            reply(nil, "The library connection closed. Reopen Librarian and check the queue before repeating a change.")
            return
        }
        guard pending < 12 else {
            reply(nil, "The library is busy. Wait for the current operation to finish."); return
        }
        pending += 1
        if settings { changingSettings += 1 }
        queue.async {
            do {
                do {
                    var line = data
                    line.append(10)
                    defer { if settings { line.resetBytes(in: 0..<line.count) } }
                    try self.input.fileHandleForWriting.write(contentsOf: line)
                }
                let value = try self.readReply()
                DispatchQueue.main.async {
                    self.pending -= 1
                    if settings { self.changingSettings -= 1 }
                    if let object = value as? [String:Any], let revision = object["pending_setup"] {
                        self.draft = revision is NSNumber
                    }
                    reply(value, nil)
                }
            } catch {
                try? self.input.fileHandleForWriting.close()
                DispatchQueue.main.async {
                    self.pending -= 1
                    if settings { self.changingSettings -= 1 }
                    self.active = false
                    reply(nil, "Librarian lost the local connection. Reopen and check your library before repeating a change.")
                }
            }
        }
    }

    func close() {
        active = false
        try? input.fileHandleForWriting.close()
    }
}

private final class Page: WKWebView {
    func send(_ name: String, data: String = "") {
        callAsyncJavaScript("window.dispatchEvent(new CustomEvent(eventName,{detail:value}))",
                            arguments: ["eventName": "library:" + name, "value": data],
                            in: nil, in: .page, completionHandler: nil)
    }

    private func source(_ sender: NSDraggingInfo) -> URL? {
        let values = sender.draggingPasteboard.readObjects(forClasses: [NSURL.self],
            options: [.urlReadingFileURLsOnly: true]) as? [URL]
        guard let values, values.count == 1 else {return nil}
        return values.first
    }

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        guard source(sender) != nil else {return super.draggingEntered(sender)}
        send("drag")
        return .copy
    }

    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
        source(sender) == nil ? super.draggingUpdated(sender) : .copy
    }

    override func draggingExited(_ sender: NSDraggingInfo?) {
        send("leave")
        super.draggingExited(sender)
    }

    override func prepareForDragOperation(_ sender: NSDraggingInfo) -> Bool {
        source(sender) != nil || super.prepareForDragOperation(sender)
    }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        if let value = source(sender) {
            send("source",data:value.path)
            return true
        }
        return super.performDragOperation(sender)
    }
}

private final class Application: NSObject, NSApplicationDelegate, NSWindowDelegate, WKNavigationDelegate, WKScriptMessageHandlerWithReply {
    private let host = Host()
    private let displayName = Bundle.main.object(forInfoDictionaryKey: "CFBundleDisplayName") as? String ?? "Librarian"
    private var window: NSWindow!
    private var page: Page!
    private var home: URL!
    private var choosing = false

    func applicationDidFinishLaunching(_ notification: Notification) {
        guard let bundle = Bundle.main.resourceURL else {NSApp.terminate(nil); return}
        let web = bundle.appendingPathComponent("Web", isDirectory: true)
        home = web.appendingPathComponent("index.html")
        do {
            try host.start(bundle.appendingPathComponent("Runtime/librarian"))
        } catch {
            let alert = NSAlert()
            alert.messageText = "Librarian could not open its library engine."
            alert.informativeText = "Check that the application is installed with its matching command-line program."
            alert.runModal()
            NSApp.terminate(nil)
            return
        }
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.preferences.javaScriptCanOpenWindowsAutomatically = false
        config.userContentController.addScriptMessageHandler(self, contentWorld:.page, name:"desk")
        page = Page(frame:.zero,configuration:config)
        page.navigationDelegate = self
        page.allowsLinkPreview = false
        page.registerForDraggedTypes([.fileURL])
        window = NSWindow(contentRect:NSRect(x:0,y:0,width:1120,height:745),
            styleMask:[.titled,.closable,.miniaturizable,.resizable],
            backing:.buffered,defer:false)
        window.title = displayName
        window.minSize = NSSize(width:470,height:420)
        window.isReleasedWhenClosed = false
        window.delegate = self
        window.contentView = page
        window.center()
        window.setFrameAutosaveName("LibraryWindow")
        setupMenus()
        page.loadFileURL(home, allowingReadAccessTo: web)
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(page)
        if #available(macOS 14.0, *) { NSApp.activate() }
        else { NSApp.activate(ignoringOtherApps:true) }
    }

    func windowAllowed(_ url: URL?) -> Bool {
        guard let url, url.isFileURL else {return false}
        return url.standardizedFileURL.path == home.standardizedFileURL.path
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        decisionHandler(windowAllowed(action.request.url) && action.targetFrame?.isMainFrame == true ? .allow : .cancel)
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        webView.loadFileURL(home, allowingReadAccessTo:home.deletingLastPathComponent())
    }

    private func secureKey(_ body: [String:Any], reply: @escaping (Any?,String?) -> Void) {
        guard !choosing, let id = body["id"] as? Int,
              let params = body["params"] as? [String:Any], params.count == 2,
              let workspace = params["workspace"] as? String, let revision = params["revision"] as? Int,
              let check = try? JSONSerialization.data(withJSONObject: [
                "id": id, "action": "setup_state", "params": ["workspace": workspace]
              ]), check.count <= requestLimit else {
            reply(nil, "Finish the current selection and open setup again.")
            return
        }
        choosing = true
        host.request(check) { value, error in
            guard let row = value as? [String:Any], row["id"] as? Int == id,
                  let draft = row["result"] as? [String:Any], draft["revision"] as? Int == revision,
                  let provider = draft["provider"] as? [String:Any],
                  let endpoint = provider["base_url"] as? String, !endpoint.isEmpty else {
                self.choosing = false
                reply(nil, error ?? "Setup changed. Check the selected provider and try again.")
                return
            }
            if let task = draft["task"] as? [String:Any], let status = task["status"] as? String,
               ["running","stopping"].contains(status) {
                self.choosing = false
                reply(nil, "Wait for the current setup task to finish, or stop it.")
                return
            }
            let key = NSSecureTextField(frame: NSRect(x:0, y:0, width:330, height:26))
            key.placeholderString = "API key"
            key.setAccessibilityLabel("API key")
            let prompt = NSAlert()
            prompt.messageText = "Use a key for this provider?"
            prompt.informativeText = endpoint + "\n\nUse only a key for this address. Choose whether to remember it when you save setup."
            prompt.accessoryView = key
            prompt.addButton(withTitle:"Use Key")
            prompt.addButton(withTitle:"Cancel").keyEquivalent = "\u{1b}"
            prompt.window.initialFirstResponder = key
            prompt.beginSheetModal(for:self.window) { choice in
                self.choosing = false
                defer { key.stringValue = "" }
                guard choice == .alertFirstButtonReturn else {
                    reply(nil, "Key entry cancelled. Your previous choice is unchanged.")
                    return
                }
                let secret = key.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
                guard !secret.isEmpty, secret.utf8.count <= 8192, !secret.contains(where: \.isNewline),
                      let bytes = try? JSONSerialization.data(withJSONObject: [
                        "id": id, "action": "setup_key",
                        "params": ["workspace": workspace, "key": secret, "revision": revision, "endpoint": endpoint] as [String:Any]
                      ]), bytes.count <= requestLimit else {
                    reply(nil, "Enter a key on one line, up to 8,192 bytes.")
                    return
                }
                self.host.request(bytes, settings:true, reply)
            }
        }
    }

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage,
                               replyHandler: @escaping (Any?, String?) -> Void) {
        guard message.frameInfo.isMainFrame, message.webView === page, windowAllowed(page.url),
              windowAllowed(message.frameInfo.request.url), let body = message.body as? [String:Any] else {
            replyHandler(nil, "Unavailable page.");return
        }
        if let action = body["action"] as? String {
            if action == "setup_key" {
                replyHandler(nil, "Use the secure key dialog.")
                return
            }
            if action == "secure_key" {
                secureKey(body, reply:replyHandler)
                return
            }
        }
        if let pick = body["choose"] as? String {
            guard ["file","folder","sourceFolder","output"].contains(pick), !choosing else {
                replyHandler(nil, "Finish the current selection first.");return
            }
            choosing = true
            let panel = NSOpenPanel()
            panel.canChooseDirectories = pick != "file"
            panel.canChooseFiles = pick == "file"
            panel.allowsMultipleSelection = false
            panel.canCreateDirectories = pick == "output" || pick == "folder"
            panel.prompt = "Choose"
            panel.beginSheetModal(for:window) { response in
                self.choosing = false
                replyHandler(response == .OK ? panel.url?.path ?? "" : "", nil)
            }
            return
        }
        if let path = body["reveal"] as? String, (path as NSString).isAbsolutePath,
           FileManager.default.fileExists(atPath:path) {
            NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath:path)])
            replyHandler(true,nil)
            return
        }
        guard let bytes = try? JSONSerialization.data(withJSONObject:body), bytes.count <= requestLimit,
              body["id"] as? Int != nil, body["action"] as? String != nil, body["params"] as? [String:Any] != nil else {
            replyHandler(nil,"Choose a smaller selection and try again.")
            return
        }
        let action = body["action"] as? String ?? ""
        let settings = action.hasPrefix("setup_") && !["setup_state","setup_open","setup_diagnose","setup_task"].contains(action)
        host.request(bytes,settings:settings,replyHandler)
    }

    @objc func action(_ item: NSMenuItem) {
        if let command = item.representedObject as? String {
            switch command {
            case "larger": page.pageZoom = min(1.6,page.pageZoom + 0.1)
            case "smaller": page.pageZoom = max(0.75,page.pageZoom - 0.1)
            case "reset": page.pageZoom = 1
            default: page.send(command)
            }
        }
    }

    private func setupMenus() {
        let bar = NSMenu()
        NSApp.mainMenu = bar
        func menu(_ title: String) -> NSMenu {
            let item = NSMenuItem(title:title,action:nil,keyEquivalent:"")
            bar.addItem(item)
            let group = NSMenu(title:title)
            item.submenu = group
            return group
        }
        func send(_ group: NSMenu,_ title: String,_ key: String,_ id: String,
                  _ flags: NSEvent.ModifierFlags = [.command]) {
            let item = group.addItem(withTitle:title,action:#selector(action(_:)),keyEquivalent:key)
            item.representedObject = id
            item.keyEquivalentModifierMask = flags
            item.target = self
        }
        let main = menu(displayName)
        main.addItem(withTitle:"About " + displayName,action:#selector(NSApplication.orderFrontStandardAboutPanel(_:)),keyEquivalent:"")
        main.addItem(.separator())
        main.addItem(withTitle:"Hide " + displayName,action:#selector(NSApplication.hide(_:)),keyEquivalent:"h")
        main.addItem(withTitle:"Quit " + displayName,action:#selector(NSApplication.terminate(_:)),keyEquivalent:"q")
        let file = menu("File")
        send(file,"Import…","o","import")
        send(file,"Open Library…","o","workspace",[.command,.shift])
        file.addItem(.separator())
        file.addItem(withTitle:"Close Window",action:#selector(NSWindow.performClose(_:)),keyEquivalent:"w")
        let edit = menu("Edit")
        edit.addItem(withTitle:"Undo",action:Selector(("undo:")),keyEquivalent:"z")
        edit.addItem(withTitle:"Redo",action:Selector(("redo:")),keyEquivalent:"Z")
        edit.addItem(.separator())
        edit.addItem(withTitle:"Cut",action:#selector(NSText.cut(_:)),keyEquivalent:"x")
        edit.addItem(withTitle:"Copy",action:#selector(NSText.copy(_:)),keyEquivalent:"c")
        edit.addItem(withTitle:"Paste",action:#selector(NSText.paste(_:)),keyEquivalent:"v")
        edit.addItem(withTitle:"Select All",action:#selector(NSText.selectAll(_:)),keyEquivalent:"a")
        edit.addItem(.separator())
        send(edit,"Search Library…","f","search")
        let view = menu("View")
        send(view,"Library","1","shelf")
        send(view,"Queue","2","queue")
        send(view,"PDF Layout","3","parse")
        view.addItem(.separator())
        send(view,"Actual Size","0","reset")
        send(view,"Zoom In","=","larger")
        send(view,"Zoom Out","-","smaller")
        let win = menu("Window")
        win.addItem(withTitle:"Minimize",action:#selector(NSWindow.performMiniaturize(_:)),keyEquivalent:"m")
        win.addItem(withTitle:"Zoom",action:#selector(NSWindow.performZoom(_:)),keyEquivalent:"")
        NSApp.windowsMenu = win
        let help = menu("Help")
        send(help,"Librarian Help","/","help",[.command,.shift])
        NSApp.helpMenu = help
    }

    private func mayQuit() -> Bool {
        if choosing { return false }
        guard host.settingsAtRisk else { return true }
        let alert = NSAlert()
        alert.messageText = "Quit before saving settings?"
        alert.informativeText = "Unsaved setup changes and any new key will be lost. Quitting stops the connection check. A request already sent may still be billed. An engine download may be interrupted."
        alert.addButton(withTitle:"Keep Editing").keyEquivalent = "\r"
        let exit = alert.addButton(withTitle:"Quit Anyway")
        if #available(macOS 11.0, *) { exit.hasDestructiveAction = true }
        return alert.runModal() == .alertSecondButtonReturn
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        NSApp.terminate(nil)
        return false
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        mayQuit() ? .terminateNow : .terminateCancel
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {true}
    func applicationWillTerminate(_ notification: Notification) {
        host.close()
        page?.configuration.userContentController.removeScriptMessageHandler(forName:"desk",contentWorld:.page)
    }
}

signal(SIGPIPE,SIG_IGN)
let app = NSApplication.shared
private let controller = Application()
app.setActivationPolicy(.regular)
app.delegate = controller
app.run()
