import CryptoKit
import Darwin
import Foundation

/// Checks consistency with the packaged inventory. Verify the publisher separately.
enum RuntimeInventory {
    private struct Failure: LocalizedError {
        let reason: String
        init(_ reason: String) { self.reason = reason }
        var errorDescription: String? { reason }
    }

    private struct Build: Decodable {
        struct Inference: Decodable {
            struct Ranker: Decodable {
                let sha256: String
            }
            let sha256: String? // Installed llama-server, independent of the ranker.
            let ranker: Ranker?
        }
        let rank_only: Bool
        let cli_rank_only: Bool
        let studio_version: String
        let studio_protocol: Int
        let scorer_protocol: String
        let inference: Inference?
    }

    private static let pdfium = "engines/pdfium/lib/libpdfium.dylib"
    private static let commands: Set<String> = ["librarian", "librarian-vision", "librarian-rank", "llama-server"]
    private static let flags = O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK

    struct Verified: Sendable {
        let cli: URL
        let rankOnly: Bool
        let localProfiles: [String]
    }

    static func verify(resources: URL) throws -> Verified {
        let parent = open(resources.path, flags | O_DIRECTORY)
        guard parent >= 0 else { throw Failure("Cannot open the app’s Resources folder.") }
        defer { close(parent) }
        let root = openat(parent, "Runtime", flags | O_DIRECTORY)
        guard root >= 0 else { throw Failure("Runtime is missing, linked or unreadable.") }
        defer { close(root) }

        let sums = try readFile(root, name: "SHA256SUMS", path: "SHA256SUMS", limit: 256 * 1024)
        var pending = try parse(sums)
        let ranker = pending["librarian-rank"]
        let server = pending["llama-server"]
        #if RANK_ONLY
        let rankOnly = true
        guard ranker != nil, server == nil else { throw Failure("The rank-only Runtime requires only librarian-rank for inference.") }
        #else
        let rankOnly = false
        #endif
        let required = ["librarian", "librarian-vision", pdfium, "build.json"]
        for path in required where pending[path] == nil {
            throw Failure("Runtime/SHA256SUMS does not list \(path).")
        }
        let metadata = try readFile(root, name: "build.json", path: "build.json", limit: 64 * 1024,
                                    digest: pending["build.json"])
        guard let build = try? JSONDecoder().decode(Build.self, from: metadata) else {
            throw Failure("Runtime/build.json is invalid.")
        }
        guard build.rank_only == rankOnly, build.cli_rank_only == rankOnly,
              build.studio_version == Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String,
              build.studio_protocol == 1, build.scorer_protocol == "librarian.rank.v1" else {
            throw Failure("This Runtime uses a different app version, protocol or model mode.")
        }
        guard build.inference?.ranker?.sha256 == ranker, build.inference?.sha256 == server,
              (build.inference != nil) == (ranker != nil || server != nil) else {
            throw Failure("The local model tools differ from the packaged build.")
        }

        // Only directory entries, never manifest strings, become filesystem arguments.
        var remaining = 512 * 1024 * 1024
        var entries = 4096
        var foundSums = false
        func visit(_ directory: Int32, prefix: String, depth: Int) throws {
            let copy = dup(directory)
            guard copy >= 0, let stream = fdopendir(copy) else {
                if copy >= 0 { close(copy) }
                throw Failure("Cannot inspect Runtime/\(prefix).")
            }
            defer { closedir(stream) }
            while true {
                errno = 0
                guard let entry = readdir(stream) else {
                    if errno != 0 { throw Failure("Cannot list Runtime/\(prefix).") }
                    return
                }
                let length = Int(entry.pointee.d_namlen)
                let name = withUnsafeBytes(of: &entry.pointee.d_name) {
                    String(bytes: $0.prefix(length), encoding: .utf8)
                }
                guard let name else { throw Failure("Invalid filename in Runtime.") }
                if name == "." || name == ".." { continue }
                entries -= 1
                let path = prefix + name
                guard entries >= 0, depth <= 16, path.utf8.count <= 1024 else {
                    throw Failure("Runtime exceeds the inventory limits.")
                }
                var info = stat()
                guard fstatat(directory, name, &info, AT_SYMLINK_NOFOLLOW) == 0 else {
                    throw Failure("Cannot inspect Runtime/\(path).")
                }
                switch info.st_mode & S_IFMT {
                case S_IFDIR:
                    let child = openat(directory, name, flags | O_DIRECTORY)
                    guard child >= 0 else { throw Failure("Cannot open Runtime/\(path).") }
                    defer { close(child) }
                    try visit(child, prefix: path + "/", depth: depth + 1)
                case S_IFREG:
                    if path == "SHA256SUMS" { foundSums = true; continue }
                    guard let expected = pending.removeValue(forKey: path) else {
                        throw Failure("Unlisted file in Runtime: \(path).")
                    }
                    if path == "build.json" { continue } // Already hashed before decoding.
                    guard info.st_size >= 0, info.st_size <= remaining else {
                        throw Failure("Runtime exceeds the startup size limit.")
                    }
                    remaining -= Int(info.st_size)
                    _ = try readFile(directory, name: name, path: path, limit: Int(info.st_size), digest: expected)
                default:
                    throw Failure("Runtime/\(path) is a link or special file.")
                }
            }
        }
        try visit(root, prefix: "", depth: 0)
        guard foundSums else { throw Failure("Runtime/SHA256SUMS is missing.") }
        if let missing = pending.keys.sorted().first { throw Failure("Runtime/\(missing) is missing.") }
        // Ordered by default preference, matching the CLI's sibling selection.
        var profiles = [String]()
        if ranker != nil { profiles.append("likelihood") }
        if server != nil { profiles += ["scored", "portable", "structured"] }
        return Verified(cli: resources.appendingPathComponent("Runtime/librarian"),
                        rankOnly: build.rank_only, localProfiles: profiles)
    }

    private static func parse(_ data: Data) throws -> [String: String] {
        let invalid = Failure("Runtime/SHA256SUMS is malformed or contains an unsafe or duplicate path.")
        guard data.last == 10 else { throw invalid }
        var result = [String: String]()
        for line in [UInt8](data).dropLast().split(separator: 10, maxSplits: 4096, omittingEmptySubsequences: false) {
            let hash = line.prefix(64)
            let tail = line.dropFirst(64)
            guard result.count < 4096, hash.count == 64,
                  hash.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) }),
                  tail.starts(with: [32, 32]), tail.count <= 1026,
                  let path = String(bytes: tail.dropFirst(2), encoding: .utf8),
                  !path.hasPrefix(" "), !path.contains("\\"), !path.contains(":"),
                  path.rangeOfCharacter(from: .controlCharacters) == nil,
                  path.split(separator: "/", omittingEmptySubsequences: false).allSatisfy({
                      !$0.isEmpty && $0 != "." && $0 != ".."
                  }), path != "SHA256SUMS", result[path] == nil else { throw invalid }
            result[path] = String(decoding: hash, as: UTF8.self)
        }
        return result
    }

    // Only the two bounded metadata files are retained. Hash payloads in fixed-size chunks.
    private static func readFile(_ directory: Int32, name: String, path: String, limit: Int,
                                 digest: String? = nil) throws -> Data {
        let invalid = Failure("Runtime/\(path) is missing, linked, unreadable or has an invalid size.")
        let fd = openat(directory, name, flags)
        guard fd >= 0 else { throw invalid }
        defer { close(fd) }
        var info = stat()
        guard fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG, info.st_nlink == 1,
              info.st_size >= 0, info.st_size <= limit else { throw invalid }
        if commands.contains(path) {
            guard info.st_size > 0, faccessat(directory, name, X_OK, 0) == 0 else {
                throw Failure("Runtime/\(path) is empty or cannot be executed.")
            }
        } else if path == pdfium && info.st_size == 0 { throw invalid }
        let retain = digest == nil || path == "build.json"
        var data = Data()
        var hash = SHA256()
        var left = Int(info.st_size)
        var buffer = [UInt8](repeating: 0, count: min(128 * 1024, left + 1))
        try buffer.withUnsafeMutableBytes { (bytes: UnsafeMutableRawBufferPointer) in
            while true {
                let count = Darwin.read(fd, bytes.baseAddress!, bytes.count)
                if count < 0 && errno == EINTR { continue }
                guard count >= 0, count <= left else { throw invalid }
                if count == 0 { break }
                left -= count
                let chunk = UnsafeRawBufferPointer(start: bytes.baseAddress, count: count)
                if digest != nil { hash.update(bufferPointer: chunk) }
                if retain { data.append(contentsOf: chunk) }
            }
        }
        guard left == 0 else { throw invalid }
        if let digest, hash.finalize().map({ String(format: "%02x", $0) }).joined() != digest {
            throw Failure("Runtime/\(path) does not match SHA256SUMS.")
        }
        return data
    }
}
