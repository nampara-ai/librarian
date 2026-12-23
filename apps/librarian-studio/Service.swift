import AppKit
import Darwin

struct StudioService {
    let endpoint: String
    let model: String
    let revision: String
    let ca: URL?
    let token: String
    let profile: String

    @MainActor
    static func configure(in window: NSWindow, current: StudioService?,
                          completion: @escaping (StudioService?) -> Void) {
        let form = ServiceForm(current: current)
        window.beginSheet(form.panel) { response in
            completion(response == .OK ? form.result : nil)
        }
    }
}

// Inspect the original spelling before URL normalization, as in studio/inference.rs.
private func endpointIssue(_ value: String) -> String? {
    guard !value.unicodeScalars.contains(where: { $0.properties.isWhitespace || $0.properties.generalCategory == .control }) else {
        return "Remove whitespace and controls from the endpoint."
    }
    if value.hasPrefix("unix://") {
        let path = value.utf8.dropFirst(7)
        guard path.first == 47, !path.contains(where: { "?#%\\".utf8.contains($0) }),
              path.dropFirst().split(separator: 47, omittingEmptySubsequences: false).allSatisfy({ part in
                  !part.isEmpty && !part.elementsEqual(".".utf8) && !part.elementsEqual("..".utf8)
              }) else {
            return "Use an absolute Unix socket path without escapes, empty parts or dot segments."
        }
        return nil
    }
    let tls = value.hasPrefix("https://")
    guard tls || value.hasPrefix("http://") else {
        return "Start the endpoint with http://, https:// or unix:///."
    }
    let rest = value.dropFirst(tls ? 8 : 7)
    let authority = rest.prefix { $0 != "/" }
    let path = rest.dropFirst(authority.count)
    guard path.isEmpty || path == "/" || path == "/v1" || path == "/v1/" else {
        return "Use only the optional /v1 base path."
    }
    let suffix: Substring
    let loopback: Bool
    let local: Bool
    let badIP = "Use a literal IPv4 or bracketed IPv6 address without a name or credentials."
    if authority.first == "[" {
        guard let end = authority.firstIndex(of: "]") else { return badIP }
        let host = String(authority[..<end].dropFirst())
        var address = in6_addr()
        guard inet_pton(AF_INET6, host, &address) == 1 else { return badIP }
        let bytes = withUnsafeBytes(of: address) { Array($0) }
        loopback = bytes.dropLast().allSatisfy { $0 == 0 } && bytes.last == 1
        local = bytes[0] & 0xfe == 0xfc
        suffix = authority[end...].dropFirst()
    } else {
        let host = authority.prefix { $0 != ":" }
        let parts = host.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 4, parts.allSatisfy({ part in
            guard let octet = UInt8(part) else { return false }
            return String(octet) == part
        }) else { return badIP }
        loopback = parts[0] == "127"
        local = parts[0] == "10" || (parts[0] == "192" && parts[1] == "168")
            || (parts[0] == "172" && (16...31).contains(Int(parts[1]) ?? -1))
        suffix = authority.dropFirst(host.count)
    }
    guard loopback || (tls && local) else {
        return "Use loopback or HTTPS to an RFC1918 or IPv6 unique-local address."
    }
    if !suffix.isEmpty {
        let port = suffix.dropFirst()
        guard suffix.first == ":", port.utf8.count <= 5, port.utf8.allSatisfy({ (48...57).contains($0) }),
              let number = UInt16(port), number > 0 else {
            return "Use a port from 1 to 65535."
        }
    }
    return nil
}

@MainActor
private final class ServiceForm: NSObject, NSTextFieldDelegate {
    let panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 690, height: 532),
                        styleMask: [.titled], backing: .buffered, defer: false)
    private(set) var result: StudioService?
    private let endpoint = NSTextField()
    private let model = NSTextField()
    private let revision = NSTextField()
    private let profile = NSPopUpButton(frame: .zero, pullsDown: false)
    private let profiles = ["portable", "structured", "scored"]
    private let token = NSSecureTextField()
    private let omit = NSButton(checkboxWithTitle: "Connect without a token", target: nil, action: nil)
    private let certificate = NSTextField(labelWithString: "")
    private let choose = NSButton(title: "Choose…", target: nil, action: nil)
    private let remove = NSButton(title: "Remove", target: nil, action: nil)
    private let status = NSTextField(wrappingLabelWithString: "")
    private var ca: URL?

    init(current: StudioService?) {
        super.init()
        panel.title = "Local model service"
        panel.appearance = NSAppearance(named: .darkAqua)
        panel.isReleasedWhenClosed = false
        panel.isRestorable = false
        panel.hidesOnDeactivate = false
        panel.autorecalculatesKeyViewLoop = false
        let heading = NSTextField(labelWithString: "Use an approved local service")
        heading.font = .systemFont(ofSize: 19, weight: .semibold)
        place(heading, 24, 20, 642, 28)
        let warning = NSTextField(wrappingLabelWithString: "Cleaning sends document excerpts to this endpoint. The service may log or forward them.\nCheck operator policy and verify who controls the listener before use.")
        place(warning, 24, 54, 642, 40)
        endpoint.stringValue = current?.endpoint ?? ""
        model.stringValue = current?.model ?? ""
        revision.stringValue = current?.revision ?? ""
        ca = current?.ca
        row("Endpoint", endpoint, 107)
        hint("Use unix:/// with a protected socket or numeric loopback over HTTP or HTTPS.\nPrivate IPv4 and IPv6 unique-local addresses require HTTPS. Bracket IPv6.\nTCP allows an optional port and /v1. HTTP is unencrypted.", 136, 53)
        row("Model ID", model, 200)
        row("Revision", revision, 236)
        revision.placeholderString = "Optional. Change when the weights change."
        profile.addItems(withTitles: ["Portable", "Structured — requires strict JSON Schema", "Scored — requires token log probabilities"])
        profile.selectItem(at: profiles.firstIndex(of: current?.profile ?? "portable") ?? 0)
        row("Profile", profile, 272)
        row("Additional CA", certificate, 309, width: 310)
        certificate.lineBreakMode = .byTruncatingMiddle
        button(choose, #selector(pickCA), 472, 306, 96)
        button(remove, #selector(removeCA), 568, 306, 98)
        choose.setAccessibilityLabel("Choose additional CA bundle")
        remove.setAccessibilityLabel("Remove additional CA bundle")
        hint("Optional PEM bundle for HTTPS. The certificate must cover the IP address.", 336, 20)
        row("Bearer token", token, 365)
        token.placeholderString = "Enter again each time. Kept in memory only."
        omit.target = self
        omit.action = #selector(toggleAuth)
        place(omit, 149, 395, 390, 23)
        for field in [endpoint, model, revision, token] {
            field.isAutomaticTextCompletionEnabled = false
            field.usesSingleLineMode = true
            field.lineBreakMode = .byClipping
            field.cell?.isScrollable = true
            field.delegate = self
        }
        place(status, 24, 428, 642, 39)
        status.textColor = .systemOrange
        let cancel = NSButton(title: "Cancel", target: nil, action: nil)
        let save = NSButton(title: "Save", target: nil, action: nil)
        button(cancel, #selector(cancelSheet), 464, 478, 100)
        button(save, #selector(saveSheet), 566, 478, 100)
        cancel.keyEquivalent = "\u{1b}"
        save.keyEquivalent = "\r"
        panel.defaultButtonCell = save.cell as? NSButtonCell
        let order: [NSView] = [endpoint, model, revision, profile, choose, remove, token, omit, cancel, save]
        for (index, view) in order.enumerated() { view.nextKeyView = order[(index + 1) % order.count] }
        panel.initialFirstResponder = endpoint
        refreshCA()
    }

    private func place(_ view: NSView, _ x: CGFloat, _ top: CGFloat, _ width: CGFloat, _ height: CGFloat) {
        guard let content = panel.contentView else { return }
        view.frame = NSRect(x: x, y: content.bounds.height - top - height, width: width, height: height)
        content.addSubview(view)
    }

    private func hint(_ text: String, _ top: CGFloat, _ height: CGFloat) {
        let field = NSTextField(wrappingLabelWithString: text)
        field.font = .systemFont(ofSize: 12)
        field.textColor = .secondaryLabelColor
        place(field, 150, top, 516, height)
    }

    private func row(_ name: String, _ view: NSView, _ top: CGFloat, width: CGFloat = 516) {
        let title = NSTextField(labelWithString: name)
        title.alignment = .right
        place(title, 24, top + 3, 112, 21)
        view.setAccessibilityLabel(name)
        place(view, 150, top, width, 25)
    }

    private func button(_ control: NSButton, _ action: Selector, _ x: CGFloat, _ top: CGFloat, _ width: CGFloat) {
        control.target = self
        control.action = action
        control.bezelStyle = .rounded
        place(control, x, top, width, 32)
    }

    private func refreshCA() {
        certificate.stringValue = ca?.path ?? "Standard trust roots only"
        choose.isEnabled = endpoint.stringValue.hasPrefix("https://")
        remove.isEnabled = ca != nil
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy command: Selector) -> Bool {
        guard !textView.hasMarkedText() else { return false }
        switch command {
        case #selector(NSResponder.cancelOperation(_:)):
            cancelSheet()
        case #selector(NSResponder.insertNewline(_:)):
            saveSheet()
        default:
            return false
        }
        return true
    }

    func controlTextDidChange(_ notification: Notification) {
        status.stringValue = ""
        if let field = notification.object as? NSTextField, field === endpoint {
            token.stringValue = ""
            refreshCA()
        }
    }

    @objc private func toggleAuth() {
        token.stringValue = ""
        token.isEnabled = omit.state != .on
        status.stringValue = ""
        if token.isEnabled { panel.makeFirstResponder(token) }
    }

    private func setCA(_ url: URL?) {
        ca = url
        token.stringValue = ""
        status.stringValue = ""
        refreshCA()
    }

    @objc private func removeCA() { setCA(nil) }

    @objc private func pickCA() {
        let picker = NSOpenPanel()
        picker.message = "Choose an approved PEM certificate bundle"
        picker.canChooseDirectories = false
        picker.canChooseFiles = true
        picker.allowsMultipleSelection = false
        picker.beginSheetModal(for: panel) { [weak self] response in
            if response == .OK, let url = picker.url, url.isFileURL { self?.setCA(url) }
        }
    }

    private func reject(_ message: String, _ view: NSView) {
        status.stringValue = message
        panel.makeFirstResponder(view)
        NSAccessibility.post(element: panel, notification: .announcementRequested,
                             userInfo: [.announcement: message, .priority: NSAccessibilityPriorityLevel.high.rawValue])
    }

    @objc private func cancelSheet() {
        panel.makeFirstResponder(nil)
        token.stringValue = ""
        panel.sheetParent?.endSheet(panel, returnCode: .cancel)
    }

    @objc private func saveSheet() {
        guard panel.makeFirstResponder(nil) else { return }
        let base = endpoint.stringValue
        if let issue = endpointIssue(base) { return reject(issue, endpoint) }
        if ca != nil && !base.hasPrefix("https://") {
            return reject("Remove the additional CA or use HTTPS.", remove)
        }
        let id = model.stringValue
        let version = revision.stringValue
        func valid(_ text: String) -> Bool {
            !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty &&
                !text.unicodeScalars.contains { $0.properties.generalCategory == .control }
        }
        guard valid(id) else { return reject("Enter a model ID without control characters.", model) }
        guard version.isEmpty || (valid(version) && version.utf8.count <= 256) else {
            return reject("Leave revision empty or use up to 256 UTF-8 bytes without control characters.", revision)
        }
        let secret = omit.state == .on ? "" : token.stringValue
        guard omit.state == .on || (!secret.isEmpty && secret.utf8.allSatisfy({ (33...126).contains($0) })) else {
            return reject("Enter a visible ASCII token without spaces or select Connect without a token.", token)
        }
        result = StudioService(endpoint: base, model: id, revision: version, ca: ca, token: secret,
                               profile: profiles[profile.indexOfSelectedItem])
        token.stringValue = ""
        panel.sheetParent?.endSheet(panel, returnCode: .OK)
    }
}
