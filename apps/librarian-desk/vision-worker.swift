import CoreGraphics
import Darwin
import Foundation
import Vision

private enum Failure: String, Error {
    case readFailed = "read-failed"
    case truncated = "truncated-frame"
    case dimensions = "invalid-dimensions"
    case image = "image-failed"
    case vision = "vision-failed"
    case geometry = "invalid-geometry"
    case encoding = "encoding-failed"
    case oversized = "reply-too-large"

    var reply: Data { Data("{\"error\":\"\(rawValue)\"}\n".utf8) }
}

// Only EOF before the first byte of a header is a normal shutdown.
private func readExactly(_ count: Int, header: Bool = false) throws -> Data? {
    var data = Data(count: count)
    let complete = try data.withUnsafeMutableBytes { (bytes: UnsafeMutableRawBufferPointer) -> Bool in
        var offset = 0
        while offset < count {
            let n = Darwin.read(STDIN_FILENO, bytes.baseAddress!.advanced(by: offset), count - offset)
            if n < 0 {
                if errno == EINTR { continue }
                throw Failure.readFailed
            }
            if n == 0 {
                if header && offset == 0 { return false }
                throw Failure.truncated
            }
            offset += n
        }
        return true
    }
    return complete ? data : nil
}

private func send(_ data: Data) -> Bool {
    data.withUnsafeBytes { (bytes: UnsafeRawBufferPointer) -> Bool in
        var offset = 0
        while offset < bytes.count {
            let n = Darwin.write(STDOUT_FILENO, bytes.baseAddress!.advanced(by: offset), bytes.count - offset)
            if n < 0 && errno == EINTR { continue }
            guard n > 0 else { return false }
            offset += n
        }
        return true
    }
}

private struct Frame {
    let width: Int
    let height: Int
    let rgba: Data

    static func next() throws -> Frame? {
        guard let header = try readExactly(8, header: true) else { return nil }
        let w = header.prefix(4).reduce(0) { ($0 << 8) | Int($1) }
        let h = header.suffix(4).reduce(0) { ($0 << 8) | Int($1) }
        guard (1...16384).contains(w), (1...16384).contains(h), w * h <= 12_000_000 else {
            throw Failure.dimensions
        }
        guard let pixels = try readExactly(w * h * 4) else { throw Failure.truncated }
        return Frame(width: w, height: h, rgba: pixels)
    }

    func image() throws -> CGImage {
        let format = CGBitmapInfo.byteOrder32Big.union(CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue))
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
              let provider = CGDataProvider(data: rgba as CFData),
              let image = CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
                                  bytesPerRow: width * 4, space: space, bitmapInfo: format,
                                  provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
        else { throw Failure.image }
        return image
    }

    // Vision uses normalized lower-left coordinates. Keep subpixel precision.
    func pixels(_ box: CGRect) -> [CGFloat]? {
        guard box.width > 0, box.height > 0, box.minX.isFinite, box.maxX.isFinite,
              box.minY.isFinite, box.maxY.isFinite else { return nil }
        let left = max(0, box.minX) * CGFloat(width)
        let right = min(1, box.maxX) * CGFloat(width)
        let top = max(0, 1 - box.maxY) * CGFloat(height)
        let bottom = min(1, 1 - box.minY) * CGFloat(height)
        guard right > left, bottom > top else { return nil }
        return [left, top, right - left, bottom - top]
    }
}

private struct Word: Encodable {
    let text: String
    let rect: [CGFloat]
    let line: Int
    let score: Float
}

private func recognize(_ frame: Frame, level: VNRequestTextRecognitionLevel, detect: Bool) throws -> Data {
    let request = VNRecognizeTextRequest()
    request.recognitionLevel = level
    if detect {
        guard #available(macOS 13.0, *) else { throw Failure.vision }
        request.automaticallyDetectsLanguage = true
    } else {
        request.recognitionLanguages = ["en-US"]
    }
    request.usesLanguageCorrection = level == .accurate
    let handler = VNImageRequestHandler(cgImage: try frame.image(), orientation: .up, options: [:])
    do { try handler.perform([request]) } catch { throw Failure.vision }
    guard let observations = request.results else { throw Failure.vision }

    // Encode incrementally, but publish nothing until the entire reply fits.
    let limit = 8 * 1024 * 1024
    let prefix = detect ? "{\"detected_v1\":[" : "{\"words\":["
    var reply = Data(prefix.utf8)
    let suffix = Data("]}\n".utf8)
    let encoder = JSONEncoder()
    var line = 0
    var first = true
    for observation in observations {
        guard let candidate = observation.topCandidates(1).first, candidate.confidence.isFinite else {
            throw Failure.vision
        }
        let text = candidate.string
        for row in text.split(whereSeparator: { $0.isNewline }) {
            var emitted = false
            for token in row.split(whereSeparator: { $0.isWhitespace }) {
                // Substrings retain the original indices even for repeated words.
                let range = token.startIndex..<token.endIndex
                let region = try? candidate.boundingBox(for: range)
                // Do not invent character widths when Vision lacks a range box.
                guard let rect = region.flatMap({ frame.pixels($0.boundingBox) }) ?? frame.pixels(observation.boundingBox)
                else { throw Failure.geometry }
                let word = Word(text: String(token), rect: rect, line: line, score: candidate.confidence)
                guard let encoded = try? encoder.encode(word) else { throw Failure.encoding }
                if !first { reply.append(0x2C) }
                guard encoded.count <= limit - reply.count - suffix.count else { throw Failure.oversized }
                reply.append(encoded)
                first = false
                emitted = true
            }
            if emitted { line += 1 }
        }
    }
    reply.append(suffix)
    return reply
}

private func run(_ level: VNRequestTextRecognitionLevel, detect: Bool = false) -> Int32 {
    while true {
        let status: Int32? = autoreleasepool {
            let frame: Frame
            do {
                guard let input = try Frame.next() else { return 0 }
                frame = input
            } catch {
                // Framing is lost. Never interpret a rejected payload as a header.
                return send(((error as? Failure) ?? .readFailed).reply) ? 1 : 2
            }
            let reply: Data
            do { reply = try recognize(frame, level: level, detect: detect) }
            catch { reply = ((error as? Failure) ?? .vision).reply }
            return send(reply) ? nil : 2
        }
        if let code = status { return code }
    }
}

signal(SIGPIPE, SIG_IGN)
guard CommandLine.arguments.count == 2 else { exit(64) }
switch CommandLine.arguments[1] {
case "accurate": exit(run(.accurate))
case "detect": exit(run(.accurate, detect: true))
case "fast": exit(run(.fast))
default: exit(64)
}
