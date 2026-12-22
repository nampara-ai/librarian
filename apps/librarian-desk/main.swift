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

    func request(_ data: Data, _ reply: @escaping (Any?, String?) -> Void) {
        guard active, task.isRunning else {
            reply(nil, "The library connection closed. Reopen Librarian and check the queue before repeating a change.")
            return
        }
        guard pending < 12 else {
            reply(nil, "The library is busy. Wait for the current operation to finish."); return
        }
        pending += 1
        queue.async {
            do {
                try self.input.fileHandleForWriting.write(contentsOf: data + Data([10]))
                let value = try self.readReply()
                DispatchQueue.main.async {
                    self.pending -= 1
                    reply(value, nil)
                }
            } catch {
                try? self.input.fileHandleForWriting.close()
                DispatchQueue.main.async {
                    self.pending -= 1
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

private final class Application: NSObject, NSApplicationDelegate, WKNavigationDelegate, WKScriptMessageHandlerWithReply {
    private let host = Host()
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
        window.title = "Librarian"
        window.minSize = NSSize(width:470,height:420)
        window.isReleasedWhenClosed = false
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

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage,
                               replyHandler: @escaping (Any?, String?) -> Void) {
        guard message.frameInfo.isMainFrame, message.webView === page, windowAllowed(page.url),
              windowAllowed(message.frameInfo.request.url), let body = message.body as? [String:Any] else {
            replyHandler(nil, "Unavailable page.");return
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
        host.request(bytes,replyHandler)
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
        let main = menu("Librarian")
        main.addItem(withTitle:"About Librarian",action:#selector(NSApplication.orderFrontStandardAboutPanel(_:)),keyEquivalent:"")
        main.addItem(.separator())
        main.addItem(withTitle:"Hide Librarian",action:#selector(NSApplication.hide(_:)),keyEquivalent:"h")
        main.addItem(withTitle:"Quit Librarian",action:#selector(NSApplication.terminate(_:)),keyEquivalent:"q")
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
