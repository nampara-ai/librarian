import Foundation
import Darwin

final class StudioJob {
    // Main queue only. Cancellation may arrive while the result is in transit.
    private var started = false
    private var cancelled = false
    private var pressure: DispatchSourceMemoryPressure?
    private var memoryStop = false
    private var progress: ((String) -> Void)?
    private var completion: (([String: Any]) -> Void)?

    // After start, the worker owns the process, sources and buffers.
    private let worker = DispatchQueue(label: "librarian.studio.job", qos: .userInitiated)
    private let process = Process()
    private let watchHost: Bool
    private var hostWriter: FileHandle?
    private enum Stream: CaseIterable { case out, err }
    private var readers: [Stream: DispatchSourceRead] = [:]
    private var status: Int?
    private var finished = false
    private var stdout = Data()
    private var stderr = Data()
    private var incomplete = false
    private var clipped = false
    private var line = Data()
    private var progressPending = false
    private var latest: String?

    init(executable: URL, arguments: [String], environment: [String: String], watchHost: Bool) {
        self.watchHost = watchHost
        process.executableURL = executable
        process.arguments = watchHost ? ["--watch-host"] + arguments : arguments
        process.environment = environment
    }

    func start(image: FileHandle? = nil, progress: @escaping (String) -> Void,
               completion: @escaping ([String: Any]) -> Void) {
        guard !started else { try? image?.close(); return }
        started = true
        self.progress = progress
        self.completion = completion
        let skip = cancelled
        worker.async {
            // The child owns its duplicate once run() returns. Also close on every early exit.
            defer { try? image?.close() }
            if skip { self.finish("Cancelled before launch.") }
            else { self.launch(image: image) }
        }
    }

    /// Let the CLI unwind through the same host pipe as an operator stop.
    /// Scope the memory watch to the running model or parallel publication.
    func watchPublicationMemory() {
        guard started, completion != nil, pressure == nil else { return }
        let source = DispatchSource.makeMemoryPressureSource(eventMask: .critical, queue: .main)
        source.setEventHandler { [weak self] in
            guard let self, self.completion != nil, !self.cancelled else { return }
            self.memoryStop = true
            self.cancel()
        }
        pressure = source
        source.activate()
    }

    func cancel() {
        guard !cancelled else { return }
        cancelled = true
        guard completion != nil else { return }
        // Serialized behind run(), even during launch. Never cache or signal a PID.
        worker.async {
            if !self.finished, self.status == nil, self.process.isRunning {
                if self.watchHost { self.closeHost() }
                else { self.process.terminate() }
            }
        }
    }

    private func closeHost() {
        try? hostWriter?.close()
        hostWriter = nil
    }

    private func launch(image: FileHandle?) {
        let out = Pipe(), err = Pipe()
        defer {
            try? out.fileHandleForWriting.close()
            try? err.fileHandleForWriting.close()
        }
        guard watch(out.fileHandleForReading, .out), watch(err.fileHandleForReading, .err) else {
            finish("Could not prepare command pipes.")
            return
        }
        // Keep only the parent writer. A forced exit produces the same EOF as
        // Cancel, even during model startup. Only image jobs have a separate input file.
        let control = watchHost ? Pipe() : nil
        defer { try? control?.fileHandleForReading.close() }
        if let control {
            let writer = control.fileHandleForWriting
            let fd = writer.fileDescriptor
            let flags = fcntl(fd, F_GETFD)
            guard flags >= 0, fcntl(fd, F_SETFD, flags | FD_CLOEXEC) == 0 else {
                finish("Could not secure the job control pipe.")
                return
            }
            hostWriter = writer
        }
        process.standardInput = control?.fileHandleForReading ?? image ?? FileHandle.nullDevice
        process.standardOutput = out.fileHandleForWriting
        process.standardError = err.fileHandleForWriting
        process.terminationHandler = { [weak self] child in
            guard let self else { return }
            let code = Int(child.terminationStatus) + (child.terminationReason == .exit ? 0 : 128)
            self.worker.async { self.exited(code) }
        }
        do { try process.run() }
        catch { finish("Could not start Librarian.") }
    }

    private func watch(_ handle: FileHandle, _ stream: Stream) -> Bool {
        let fd = handle.fileDescriptor
        let flags = fcntl(fd, F_GETFL)
        guard flags >= 0, fcntl(fd, F_SETFL, flags | O_NONBLOCK) == 0 else { return false }
        let source = DispatchSource.makeReadSource(fileDescriptor: fd, queue: worker)
        source.setEventHandler { [weak self] in self?.drain(stream) }
        source.setCancelHandler { try? handle.close() }
        readers[stream] = source
        source.activate()
        return true
    }

    // Both pipes stay armed. Bound each turn so a continuous writer cannot
    // starve the other pipe, cancellation or the post-exit deadline.
    private func drain(_ stream: Stream, finalPass: Bool = false) {
        guard let source = readers[stream] else { return }
        var bytes = [UInt8](repeating: 0, count: 16384)
        for _ in 0..<16 {
            let n = bytes.withUnsafeMutableBytes { Darwin.read(Int32(source.handle), $0.baseAddress!, $0.count) }
            if n > 0 {
                consume(bytes.prefix(n), stream)
                continue
            }
            if n < 0 {
                if errno == EINTR { continue }
                if errno == EAGAIN {
                    if !finalPass { return }
                } else {
                    markLoss(stream)
                }
            }
            closeReader(stream)
            return
        }
        if finalPass {
            markLoss(stream)
            closeReader(stream)
        }
    }

    private func markLoss(_ stream: Stream) {
        if stream == .out { incomplete = true } else { clipped = true }
    }

    private func closeReader(_ stream: Stream) {
        readers.removeValue(forKey: stream)?.cancel()
        if readers.isEmpty, status != nil { finish() }
    }

    private func exited(_ code: Int) {
        guard !finished else { return }
        closeHost()
        status = code
        if readers.isEmpty { finish(); return }
        // A descendant may retain a writer. Take available bytes after the
        // grace period without requiring that descendant to deliver EOF.
        worker.asyncAfter(deadline: .now() + .milliseconds(500)) { [weak self] in
            for stream in Stream.allCases { self?.drain(stream, finalPass: true) }
        }
    }

    private func consume(_ bytes: ArraySlice<UInt8>, _ stream: Stream) {
        if stream == .out {
            let room = 16 * 1024 * 1024 - stdout.count
            if bytes.count > room { incomplete = true }
            stdout.append(contentsOf: bytes.prefix(room))
            return
        }
        let limit = 8192
        let excess = stderr.count + bytes.count - limit
        if excess > 0 {
            clipped = true
            stderr.removeFirst(min(stderr.count, excess))
        }
        stderr.append(contentsOf: bytes.suffix(limit))
        for byte in bytes {
            if byte == 10 {
                if line.count <= 512, line.first == 123 { recordProgress() }
                line.removeAll(keepingCapacity: true)
            } else if line.count <= 512 {
                line.append(byte)
            }
        }
    }

    // Forward only CLI progress fields, never arbitrary diagnostics.
    private enum Step: String, Codable {
        case checkPaint = "check_paint", checkInk = "check_ink", images, saving
        case checkingModel = "checking_model"
    }

    private struct Record: Codable {
        let phase: String
        let step: Step?
        let region, regions: UInt?
        let page, cached: UInt?
        let file, files, pages, done, total: UInt?
    }

    private func recordProgress() {
        guard let r = try? JSONDecoder().decode(Record.self, from: line) else { return }
        switch r.phase {
        case "read": guard r.page != nil, r.file != nil, r.files != nil, r.pages != nil else { return }
        case "recover":
            guard r.file == 1, r.files == 1, r.step == nil, r.total == nil, r.cached == nil,
                  r.region == nil, r.regions == nil, let pages = r.pages, pages <= 65_536,
                  let done = r.done, done > 0, done <= pages, r.page == done else { return }
        case "reread", "check_held":
            guard r.done != nil, r.total != nil, r.page != nil || r.step == .saving else { return }
        case "prepare", "connect", "compare", "publish":
            guard r.done != nil, r.total != nil, r.cached != nil else { return }
        default: return
        }
        switch r.step {
        case .checkPaint, .checkInk:
            guard r.phase == "prepare" || r.phase == "publish",
                  let page = r.page, let pages = r.pages, page > 0, page <= pages else { return }
        case .checkingModel:
            guard r.phase == "prepare" else { return }
        case .images:
            guard r.phase == "publish", let i = r.region, let n = r.regions, i > 0, i <= n else { return }
        case .saving:
            guard r.phase == "publish" || (r.phase == "reread" && r.page == nil && r.done == r.total) else { return }
        case nil: break
        }
        guard let data = try? JSONEncoder().encode(r) else { return }
        latest = String(decoding: data, as: UTF8.self)
        sendProgress()
    }

    // One in flight and one replaceable record, even when main is busy.
    private func sendProgress() {
        guard !finished, !progressPending, let value = latest else { return }
        latest = nil
        progressPending = true
        DispatchQueue.main.async {
            self.progress?(value)
            self.worker.asyncAfter(deadline: .now() + .milliseconds(100)) { [weak self] in
                self?.progressPending = false
                self?.sendProgress()
            }
        }
    }

    private func finish(_ failure: String = "") {
        guard !finished else { return }
        finished = true
        closeHost()
        for source in readers.values { source.cancel() }
        readers.removeAll()
        let code = status ?? -1
        let output: Any? = incomplete ? nil : (try? JSONSerialization.jsonObject(with: stdout))
        stdout = Data()
        // One-shot commands return bare objects (or an array for findings).
        let report = output as? [String: Any]
        let rejected = report?["ok"] as? Bool == false || report?["rip_ready"] as? Bool == false
        let ok = code == 0 && output != nil && !rejected
        let message: String
        if !failure.isEmpty { message = failure }
        else if incomplete { message = "Incomplete command output or result larger than 16 MiB." }
        else if code != 0 { message = "Librarian exited with status \(code)." }
        else if output == nil { message = "Librarian returned invalid JSON." }
        else if rejected { message = "Librarian reported a failure." }
        else { message = "" }
        let diagnostic = String(decoding: stderr, as: UTF8.self)
        let truncated = incomplete || clipped
        let last = latest
        DispatchQueue.main.async {
            if let last { self.progress?(last) }
            self.pressure?.cancel()
            self.pressure = nil
            let callback = self.completion
            self.completion = nil
            self.progress = nil
            callback?(["ok": ok, "exit": code, "cancelled": self.cancelled, "memory_stop": self.memoryStop,
                       "output": output ?? NSNull(), "message": message,
                       "diagnostic": diagnostic, "truncated": truncated])
        }
    }
}
