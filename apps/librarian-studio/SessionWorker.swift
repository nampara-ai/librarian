import Foundation
import Darwin

/// Main-thread API. Hand off only the head of the queue, including during callbacks.
final class SessionWorker {
    private typealias Object = [String: Any]
    private struct Job {
        let id: Int
        let request: Object
        let complete: (Object) -> Void
    }

    private let channel: Channel
    private var next = 1
    private var jobs: [Job] = []
    private var closed = false

    init(executable: URL, arguments: [String], environment: [String: String]) {
        channel = Channel(executable, arguments, environment)
    }

    func send(_ request: [String: Any], completion: @escaping ([String: Any]) -> Void) {
        let id = next
        guard id <= 9_007_199_254_740_991 else {
            DispatchQueue.main.async { completion(Self.failure(NSNull(), "Session IDs exhausted.")) }
            return
        }
        next += 1
        guard !closed, jobs.count < 16 else {
            let reason = closed ? "Session closed." : "Session queue full."
            DispatchQueue.main.async { completion(Self.failure(id, reason)) }
            return
        }
        jobs.append(Job(id: id, request: request, complete: completion))
        if jobs.count == 1 { startFirst() }
    }

    func close() {
        guard !closed else { return }
        closed = true
        channel.close()
    }

    deinit { channel.close() }

    private func startFirst() {
        guard let job = jobs.first else { return }
        channel.send(job.id, job.request) { [self] reply, terminal in
            if terminal { closed = true }
            job.complete(reply)
            jobs.removeFirst()
            if closed {
                let rest = jobs
                jobs.removeAll()
                for item in rest { item.complete(Self.failure(item.id, "Session closed.")) }
            } else {
                startFirst()
            }
        }
    }

    private static func failure(_ id: Any, _ message: String) -> Object {
        ["id": id, "ok": false, "error": ["code": "transport", "message": message, "outcome": "unknown"]]
    }

    /// Nonblocking descriptors, deadline and process state all belong to io.
    private final class Channel {
        private let io = DispatchQueue(label: "studio.session.io", qos: .userInitiated, autoreleaseFrequency: .workItem)
        private let process = Process()
        private var started = false
        private var stopped = false
        private var input: FileHandle?
        private var writer: DispatchSourceWrite?
        private var reader: DispatchSourceRead?
        private var diagnostics: DispatchSourceRead?
        private var diagnosticFD: Int32 = -1
        private var tail = Data()
        private var timer: DispatchSourceTimer?
        private var id = 0
        private var mayPublish = false
        private var callback: ((Object, Bool) -> Void)?
        private var outgoing = Data()
        private var offset = 0
        private var incoming = Data()
        private var scratch = [UInt8](repeating: 0, count: 65536)

        init(_ executable: URL, _ arguments: [String], _ environment: [String: String]) {
            process.executableURL = executable
            process.arguments = arguments
            process.environment = environment
        }

        func close() { io.async { self.stop("Session closed.") } }

        func send(_ number: Int, _ request: Object, _ done: @escaping (Object, Bool) -> Void) {
            io.async { [self] in
                id = number
                callback = done
                let op = (request["action"] as? Object)?["op"] as? String ?? ""
                mayPublish = ["edit", "accept", "mark", "inspection", "undo", "redo"].contains(op)
                guard !stopped else { finish(SessionWorker.failure(id, "Session closed.")); return }
                let envelope: Object = ["id": id, "request": request]
                guard JSONSerialization.isValidJSONObject(envelope),
                      var bytes = try? JSONSerialization.data(withJSONObject: envelope, options: .withoutEscapingSlashes) else {
                    finish(SessionWorker.failure(id, "Invalid JSON request.")); return
                }
                guard bytes.count <= 16 * 1024 * 1024 else {
                    finish(SessionWorker.failure(id, "Request exceeds 16 MiB.")); return
                }
                if !started {
                    do { try launch() } catch { stop("Cannot start session."); return }
                }
                bytes.append(10)
                outgoing = bytes
                offset = 0
                let deadline = DispatchSource.makeTimerSource(queue: io)
                deadline.schedule(deadline: .now() + .seconds(120))
                deadline.setEventHandler { [weak self] in self?.stop("Session request timed out.") }
                timer = deadline
                deadline.activate()
                guard let handle = input else { stop("Session input unavailable."); return }
                let fd = handle.fileDescriptor
                let source = DispatchSource.makeWriteSource(fileDescriptor: fd, queue: io)
                source.setEventHandler { [weak self] in self?.writeChunk(fd) }
                writer = source
                source.activate()
            }
        }

        private func launch() throws {
            let stdinPipe = Pipe(), stdoutPipe = Pipe(), stderrPipe = Pipe()
            let sink = stdinPipe.fileHandleForWriting
            let out = stdoutPipe.fileHandleForReading, err = stderrPipe.fileHandleForReading
            for handle in [sink, out, err] {
                let fd = handle.fileDescriptor
                let flags = fcntl(fd, F_GETFL)
                guard flags >= 0, fcntl(fd, F_SETFL, flags | O_NONBLOCK) == 0 else {
                    throw CocoaError(.fileReadUnknown)
                }
            }
            process.standardInput = stdinPipe
            process.standardOutput = stdoutPipe
            process.standardError = stderrPipe
            try process.run()
            started = true
            input = sink
            diagnosticFD = err.fileDescriptor
            diagnostics = watch(err) { [weak self] in self?.drainDiagnostics() }
            let fd = out.fileDescriptor
            reader = watch(out) { [weak self] in self?.readChunk(fd) }
        }

        private func watch(_ handle: FileHandle, _ action: @escaping () -> Void) -> DispatchSourceRead {
            let source = DispatchSource.makeReadSource(fileDescriptor: handle.fileDescriptor, queue: io)
            source.setEventHandler(handler: action)
            source.setCancelHandler { try? handle.close() }
            source.activate()
            return source
        }

        private func writeChunk(_ fd: Int32) {
            guard !stopped, offset < outgoing.count else { return }
            let n = outgoing.withUnsafeBytes { (buffer: UnsafeRawBufferPointer) in
                Darwin.write(fd, buffer.baseAddress!.advanced(by: offset), min(65536, buffer.count - offset))
            }
            if n < 0 && (errno == EINTR || errno == EAGAIN) { return }
            guard n > 0 else { stop("Session write failed."); return }
            offset += n
            if offset == outgoing.count {
                writer?.cancel()
                writer = nil
                outgoing = Data()
            }
        }

        private func readChunk(_ fd: Int32) {
            guard !stopped else { return }
            let n = scratch.withUnsafeMutableBytes { Darwin.read(fd, $0.baseAddress, $0.count) }
            if n < 0 && (errno == EINTR || errno == EAGAIN) { return }
            guard n > 0 else { stop("Session output ended."); return }
            guard callback != nil, writer == nil else { stop("Unexpected session output."); return }
            // Scan only fresh bytes. No second frame is legal with one request outstanding.
            let end = scratch[..<n].firstIndex(of: 10) ?? n
            guard incoming.count + end <= 48 * 1024 * 1024 else { stop("Reply exceeds 48 MiB."); return }
            incoming.append(contentsOf: scratch[..<end])
            guard end < n else { return }
            guard end == n - 1, let reply = decode() else { stop("Invalid session reply."); return }
            if mayPublish, let error = reply["error"] as? Object, error["outcome"] as? String == "unknown" {
                // A synchronized size failure may still hide a committed write.
                stop("Session needs reconciliation.", reply: reply)
            } else {
                finish(reply)
            }
        }

        private func decode() -> Object? {
            guard incoming.first == 123, !incoming.contains(0),
                  let reply = (try? JSONSerialization.jsonObject(with: incoming)) as? Object,
                  reply.count == 3, let ok = reply["ok"] as? NSNumber,
                  CFGetTypeID(ok) == CFBooleanGetTypeID() else { return nil }
            let number = reply["id"] as? NSNumber
            let matches = number.map {
                CFGetTypeID($0) != CFBooleanGetTypeID() && !["d", "f"].contains(String(cString: $0.objCType)) && $0.stringValue == String(id)
            } ?? false
            if ok.boolValue { return matches && reply["result"] is Object ? reply : nil }
            guard let error = reply["error"] as? Object, let code = error["code"] as? String,
                  !code.isEmpty, error["message"] is String, let outcome = error["outcome"] as? String,
                  ["not_committed", "committed", "unknown"].contains(outcome) else { return nil }
            if ["invalid_request", "request_too_large", "truncated_request"].contains(code) {
                return reply["id"] is NSNull && outcome == "not_committed" ? reply : nil
            }
            return matches ? reply : nil
        }

        private func drainDiagnostics() {
            guard diagnosticFD >= 0 else { return }
            let fd = diagnosticFD
            // Bound each turn so a noisy child cannot starve stdout or the deadline.
            for _ in 0..<4 {
                let n = scratch.withUnsafeMutableBytes { Darwin.read(fd, $0.baseAddress, $0.count) }
                if n < 0 && (errno == EINTR || errno == EAGAIN) { return }
                guard n > 0 else {
                    diagnostics?.cancel()
                    diagnostics = nil
                    diagnosticFD = -1
                    return
                }
                tail.append(contentsOf: scratch[..<n].suffix(1024))
                if tail.count > 1024 { tail.removeFirst(tail.count - 1024) }
            }
        }

        private func diagnosticHint() -> String {
            // Only disclose known diagnostic phrases, never paths, keys or backtraces.
            let text = String(decoding: tail, as: UTF8.self)
            for hint in ["Permission denied", "No such file or directory", "No space left on device", "Too many open files", "Read-only file system"] {
                if text.contains(hint) { return " \(hint)." }
            }
            return ""
        }

        private func finish(_ reply: Object) {
            timer?.cancel()
            timer = nil
            incoming = Data()
            outgoing = Data()
            tail = Data()
            guard let done = callback else { return }
            callback = nil
            let terminal = stopped
            DispatchQueue.main.async { done(reply, terminal) }
        }

        private func stop(_ reason: String, reply: Object? = nil) {
            guard !stopped else { return }
            stopped = true
            drainDiagnostics()
            let sink = input
            if let writer {
                writer.setCancelHandler { try? sink?.close() }
                writer.cancel()
                self.writer = nil
            } else {
                try? sink?.close()
            }
            input = nil
            reader?.cancel()
            diagnostics?.cancel()
            diagnosticFD = -1
            if started && process.isRunning {
                let child = process
                let pid = child.processIdentifier
                if callback != nil { child.terminate() }
                io.asyncAfter(deadline: .now() + .milliseconds(750)) {
                    // Leave reaping to Foundation. Check child ownership again before escalation.
                    guard pid > 1, child.isRunning, child.processIdentifier == pid else { return }
                    var info = siginfo_t()
                    guard waitid(P_PID, id_t(pid), &info, WEXITED | WNOHANG | WNOWAIT) == 0,
                          info.si_pid == 0, child.isRunning else { return }
                    _ = Darwin.kill(pid, SIGKILL)
                }
            }
            finish(reply ?? SessionWorker.failure(id, reason + diagnosticHint()))
        }
    }
}
