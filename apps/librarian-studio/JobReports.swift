import Foundation

/// One-based PDF pages. Omission alone means the whole project. A malformed
/// selection must never broaden a request or turn an OCR plan into a scan.
struct OCRRequest {
    enum Mode: String {
        case missing, focused, all, scan, selective, structure

        var isRefinement: Bool { self == .selective || self == .structure }
    }

    /// A saved reread keeps the entire source PDF, including skipped pages.
    struct Child {
        let sourceDigest: String
        let revision: String
        let pageCount: Int

        func matches(_ snapshot: Object, pages: [Object], page: Any?) -> Bool {
            guard let version = snapshot["version"] as? Object,
                  version["revision"] as? String == revision,
                  version["source_blake3"] as? String == sourceDigest,
                  (snapshot["source"] as? Object)?["blake3"] as? String == sourceDigest,
                  pages.count == pageCount else { return false }
            guard let page else { return true }
            guard let n = OCRRequest.count(page), n > 0, n <= pages.count else { return false }
            return OCRRequest.count(pages[n - 1]["page"]) == n
        }
    }

    let mode: Mode
    let revision: String
    let sourceDigest: String
    let pageCount: Int
    private let selection: [Int]?
    private let sensitive: [Int]
    private let reader: String?
    private let cache: String

    init?(_ data: Object, revision: String, sourceDigest: String, pageCount: Int, sensitive: [Int]) {
        guard let rawMode = data["mode"] as? String, let mode = Mode(rawValue: rawMode), pageCount > 0,
              let cache = (data["cache"] ?? "reuse") as? String,
              cache == "off" || cache == "reuse" || (cache == "fresh" && !mode.isRefinement) else { return nil }
        self.mode = mode
        self.revision = revision
        self.sourceDigest = sourceDigest
        self.pageCount = pageCount
        self.sensitive = sensitive
        self.cache = mode.isRefinement ? "off" : cache
        if mode == .structure {
            guard data["reader"] == nil else { return nil }
            reader = nil
        } else {
            guard let name = (data["reader"] ?? "vision") as? String,
                  ["vision", "vision-fast", "vision-detect"].contains(name) else { return nil }
            reader = name
        }
        if let value = data["pages"] {
            guard let pages = value as? [Any], !pages.isEmpty, pages.count <= 2_000,
                  let checked = Self.indices(pages, through: pageCount) else { return nil }
            selection = checked
        } else {
            guard mode != .scan else { return nil }
            selection = nil
        }
    }

    var arguments: [String] {
        var args = mode == .scan ? [] : ["--mode", mode.rawValue]
        if let selection {
            args += [mode == .scan ? "--scan-pages" : "--pages", selection.map(String.init).joined(separator: ",")]
        }
        if let reader { args += ["--reader", reader] }
        if cache == "off" { args.append("--no-cache") }
        if cache == "fresh" { args.append("--fresh") }
        return args
    }

    // WebKit can send an integral JavaScript Number as a double. Require
    // an exact, in-range Int and exclude bridging of true and false to 1 and 0.
    fileprivate static func count(_ value: Any?) -> Int? {
        guard let number = value as? NSNumber, CFGetTypeID(number) != CFBooleanGetTypeID(),
              let n = number as? Int, n >= 0 else { return nil }
        return n
    }

    static func indices(_ values: [Any], through limit: Int) -> [Int]? {
        var pages: [Int] = []
        for value in values {
            guard let page = count(value), page > (pages.last ?? 0), page <= limit else { return nil }
            pages.append(page)
        }
        return pages
    }

    private func optionalPages(_ value: Any?) -> [Int]? {
        guard let values = (value ?? []) as? [Any] else { return nil }
        return Self.indices(values, through: pageCount)
    }

    // Structure and scan account for every requested page. Selective can
    // omit unprotected pages with no eligible unread placements.
    private func covers(_ pages: [Int], protected: [Int], skipped: [String: String]) -> Bool {
        var covered = Set(pages)
        guard covered.isDisjoint(with: protected) else { return false }
        covered.formUnion(protected)
        for (key, reason) in skipped {
            guard let page = Int(key), String(page) == key, page > 0, page <= pageCount,
                  ["unopened", "no_readable_words", "sideways"].contains(reason),
                  covered.insert(page).inserted else { return false }
        }
        let wanted = selection.map { Set($0) }
        if let wanted, !covered.isSubset(of: wanted) { return false }
        if mode == .structure || mode == .scan {
            guard covered.count == (selection?.count ?? pageCount) else { return false }
        }
        if mode.isRefinement || mode == .scan {
            let selectedSensitive = wanted?.intersection(sensitive) ?? Set(sensitive)
            guard selectedSensitive.isSubset(of: protected) else { return false }
        }
        return true
    }

    /// Keep only validated page numbers, skip reasons and counts. Paths,
    /// coordinates and OCR readings stay out of the confirmation sheet.
    func summary(_ raw: Object, planOnly: Bool) -> Object? {
        guard let plan = planOnly ? raw : raw["plan"] as? Object,
              let parent = plan["parent"] as? Object, parent["revision"] as? String == revision,
              parent["source_blake3"] as? String == sourceDigest, plan["mode"] as? String == mode.rawValue,
              let jobs = plan["pages"] as? [Object], let excluded = plan["protected"] as? [Any],
              let protected = Self.indices(excluded, through: pageCount),
              let ocr = Self.indices(jobs.compactMap { $0["page"] }, through: pageCount),
              ocr.count == jobs.count, plan["detached_pages"] == nil,
              let structure = optionalPages(plan["structure_pages"]),
              let skipped = (plan["structure_skipped"] ?? [String: String]()) as? [String: String],
              mode == .structure ? jobs.isEmpty : structure.isEmpty && skipped.isEmpty else { return nil }
        let pages = mode == .structure ? structure : ocr
        guard covers(pages, protected: protected, skipped: skipped) else { return nil }
        var regions = 0, probes = 0
        // A mapping job rereads a full page but replaces only nominated
        // slots. Keep its counts independent of destructive scan mode.
        var mapping = [Int: Int](), nominated = 0
        for (page, job) in zip(ocr, jobs) {
            guard let crops = job["regions"] as? [Any],
                  let markers = (job["marker_probes"] ?? []) as? [Any],
                  mode == .focused || mode == .all || markers.isEmpty,
                  mode != .scan || crops.count == 1,
                  !crops.isEmpty || !markers.isEmpty else { return nil }
            if let value = job["mapping_words"] {
                guard mode == .missing || mode == .all, crops.count == 1, markers.isEmpty,
                      let n = Self.count(value), n > 0, n <= Int.max - nominated else { return nil }
                mapping[page] = n
                nominated += n
            }
            regions += crops.count
            probes += markers.count
        }
        guard Self.count(plan["regions"]) == regions, Self.count(plan["marker_probes"]) == probes else { return nil }
        var result: Object = [
            "plan_only": planOnly, "mode": mode.rawValue, "scan": mode == .scan,
            "pages": pages.count, "protected": protected.count,
            "page_numbers": pages, "protected_pages": protected,
            "structure_pages": structure, "structure_skipped": skipped,
            "regions": regions, "marker_probes": probes
        ]
        if !mapping.isEmpty {
            result["mapping_pages"] = ocr.filter { mapping[$0] != nil }
            result["mapping_words"] = nominated
        }
        if planOnly { return result }
        if mapping.isEmpty {
            guard raw["mapping_displaced"] == nil, raw["mapping_recovered"] == nil,
                  raw["mapping_retained"] == nil else { return nil }
        } else {
            guard let recovered = optionalPages(raw["mapping_recovered"]),
                  let retained = optionalPages(raw["mapping_retained"]),
                  Set(recovered).isDisjoint(with: retained),
                  Set(recovered).union(retained) == Set(mapping.keys),
                  let displaced = Self.count(raw["mapping_displaced"]),
                  displaced == recovered.compactMap({ mapping[$0] }).reduce(0, +) else { return nil }
            result["mapping_recovered"] = recovered
            result["mapping_retained"] = retained
            result["mapping_displaced"] = displaced
        }

        // The child has its own revision. It must retain the source PDF.
        // Detachment can affect pages outside this pass's selection.
        guard (raw["version"] as? Object)?["source_blake3"] as? String == sourceDigest,
              optionalPages(raw["structure_pages"]) == structure,
              let detached = optionalPages(raw["detached_pages"]),
              let counts = completionCounts(raw, pages: pages.count, regions: regions) else { return nil }
        result["detached_pages"] = detached
        for (key, value) in counts { result[key] = value }
        if mode == .scan {
            guard protected.isEmpty, let replaced = Self.count(raw["words_replaced"]),
                  let missing = optionalPages(raw["scan_no_text"]),
                  Set(missing).isSubset(of: pages) else { return nil }
            result["words_replaced"] = replaced
            result["scan_no_text"] = missing
        } else if raw["words_replaced"] != nil || raw["scan_no_text"] != nil {
            return nil
        }
        return result
    }

    private func completionCounts(_ raw: Object, pages: Int, regions: Int) -> [String: Int]? {
        var counts = [String: Int]()
        for key in ["cached", "recognized", "words_added", "new_conflicts", "pages_rendered",
                    "list_markers_found", "marker_pages_cached"] {
            guard let n = Self.count(raw[key]) else { return nil }
            counts[key] = n
        }
        guard mode.isRefinement else { return counts }
        guard raw["cache"] as? String == "off", counts["cached"] == 0,
              counts["pages_rendered"] == pages, counts["recognized"] == regions,
              counts["list_markers_found"] == 0, counts["marker_pages_cached"] == 0 else { return nil }
        if regions == 0 {
            guard raw["reader"] is NSNull, raw["reader_id"] is NSNull,
                  counts["words_added"] == 0, counts["new_conflicts"] == 0 else { return nil }
        } else {
            // Match the requested mode exactly. Clap uses hyphens and Serde uses underscores.
            guard let reader else { return nil }
            let expected = reader.replacingOccurrences(of: "-", with: "_")
            guard raw["reader"] as? String == expected else { return nil }
        }
        return counts
    }
}

enum JobReports {
    static func inventory(_ raw: Object) -> Object? {
        guard let ready = raw["rip_ready"] as? Bool,
              let pdf = raw["pdfium"] as? Object, pdf["loadable"] as? Bool == ready,
              let structure = raw["structure"] as? Object,
              let installedStructure = structure["installed"] as? NSNumber,
              CFGetTypeID(installedStructure) == CFBooleanGetTypeID(),
              let ocr = raw["ocr"] as? Object, let apple = ocr["apple"] as? Object else { return nil }
        func installed(_ name: String) -> Bool {
            guard let engine = raw[name] as? Object else { return false }
            return engine["sibling_present"] as? Bool == true && engine["execute_bit"] as? Bool == true
        }
        var result: Object = ["rip_ready": ready, "vision_present": apple["status"] as? String == "present_not_run",
                              "structure_installed": installedStructure.boolValue,
                              "ranker_present": installed("ranker"), "server_present": installed("llama_server")]
        // Doctor checks the staged files without starting an OCR session.
        if let assets = (ocr["paddle"] as? Object)?["assets_present"] as? NSNumber,
           CFGetTypeID(assets) == CFBooleanGetTypeID() {
            result["paddle_assets_present"] = assets.boolValue
        }
        return result
    }

    // Import only. Never provide the raw receipt, free text or file references to WebKit.
    static func privateReview(_ raw: Object?) -> Object? {
        guard let raw, raw["schema"] as? String == "librarian.failure.v1",
              let ok = raw["ok"] as? NSNumber, CFGetTypeID(ok) == CFBooleanGetTypeID(), !ok.boolValue,
              let code = raw["error_code"] as? String,
              ["cover_budget", "unsupported_reading", "failed"].contains(code),
              let receipt = raw["recovery"] as? Object, let status = receipt["status"] as? String
        else { return nil }
        switch status {
        case "saved_unconfirmed": return ["status": "unconfirmed"]
        case "failed":
            guard let cause = receipt["code"] as? String else { return nil }
            return ["status": cause == "destination" ? "occupied" : "failed"]
        case "saved":
            guard let totals = receipt["totals"] as? Object,
                  totals["schema"] as? String == "librarian.private-recovery.summary.v1",
                  let review = totals["requires_review"] as? NSNumber,
                  CFGetTypeID(review) == CFBooleanGetTypeID(), review.boolValue,
                  let pages = OCRRequest.count(totals["page_count"]), (1...65_536).contains(pages),
                  OCRRequest.count(totals["requested"]) == pages else { return nil }
            var counts: [String: Int] = [:]
            for key in ["recognized", "partial", "white_render", "no_text", "held", "failed"] {
                guard let n = OCRRequest.count(totals[key]), n <= pages else { return nil }
                counts[key] = n
            }
            guard counts.values.reduce(0, +) == pages,
                  let retries = OCRRequest.count(totals["empty_retries"]), retries <= pages,
                  let fragments = OCRRequest.count(totals["retry_fragments"]),
                  fragments <= retries, fragments <= (counts["partial"] ?? 0) else { return nil }
            return ["status": "saved", "pages": pages, "counts": counts]
        default: return nil
        }
    }

    // An advisory reason only. No paths or instructions from the source.
    static func privateRetryReason(_ raw: Object?) -> String? {
        guard let raw, raw["schema"] as? String == "librarian.failure.v1",
              let ok = raw["ok"] as? NSNumber, CFGetTypeID(ok) == CFBooleanGetTypeID(), !ok.boolValue,
              let code = raw["error_code"] as? String, raw["recovery"] == nil,
              let retry = raw["private_ocr_retry"] as? NSNumber,
              CFGetTypeID(retry) == CFBooleanGetTypeID(), retry.boolValue,
              ["failed", "cover_budget", "unsupported_reading"].contains(code)
        else { return nil }
        if code == "cover_budget", let value = raw["page"],
           let page = OCRRequest.indices([value], through: Int(UInt32.max))?.first {
            return "Studio reached its inspection limit on page \(page). A drawing may hide text. Inspect the original privately."
        }
        return "Studio could not verify the visible text in this PDF. Inspect the original privately."
    }

    static func recovery(_ raw: Object?, kind: String) -> String? {
        guard let raw, raw["schema"] as? String == "librarian.failure.v1",
              raw["ok"] as? Bool == false, let code = raw["error_code"] as? String else { return nil }
        switch code {
        case "cover_budget":
            guard let value = raw["page"], let page = OCRRequest.indices([value], through: Int(UInt32.max))?.first else { return nil }
            return "Studio reached its inspection limit on page \(page). Text may be hidden under a drawing. Inspect the original PDF privately before sharing."
        case "protected_continuation", "refinement_check":
            guard let value = raw["page"], let page = OCRRequest.indices([value], through: Int(UInt32.max))?.first else { return nil }
            if code == "protected_continuation" {
                return "A continuation crosses into protected page \(page). The original is unchanged. Select pages away from that join."
            }
            return "Studio could not rule out covered text on page \(page). Inspect source.pdf and import it as a new project before refining."
        case "busy": return "Another operation holds this project. Wait for it to finish, then try again."
        case "stale": return "The project changed on disk. Refresh and review the latest revision before retrying."
        case "marks_changed", "inspections_changed":
            return "Review decisions changed on disk. Refresh the project and check those decisions again."
        case "unsupported_reading" where kind == "import":
            return "Studio could not confirm the extracted text against the visible page. Check the original PDF."
        case "unsupported_reading": return "This version of Studio cannot use the saved reading. Check the project and application versions."
        case "not_durable" where kind == "image":
            return "The image may already be stored. No block was changed. Reopen the intended project and check the image before trying again."
        case "not_durable": return "A change was written but could not be confirmed on disk. Inspect the saved copy before trying again."
        case "storage_full": return "The drive or its storage quota is full. Free space or choose another drive."
        case "read_only": return "This location is read-only. Choose a writable copy or destination."
        case "model_file": return "Studio could not read the model. Choose an accessible GGUF file in Local models."
        case "model_runtime": return "The local engine could not load or run the model. Check the installation, model and available memory."
        case "model_service": return "Studio could not use the local service. Check its address, access and model in Local models."
        case "invalid_replies": return "The model returned unusable comparisons. Check the model and comparison method before retrying."
        case "destination": return "Studio could not use this destination. Choose a new name in a writable folder."
        case "permission": return "Studio was denied access. Check permissions for the source and destination."
        case "missing_file": return "A required file is missing. Check the selection and reconnect any external drive."
        case "memory": return "Memory ran low. Close other applications or choose a smaller model."
        case "progress_failed": return "The progress connection closed. Check the destination before trying again."
        case "cancelled": return "The operation stopped. Check the destination before trying again."
        case "unsupported_job": return "This job is unsupported. Check that Studio and its bundled tools are the same version."
        default: return nil
        }
    }
}


/// A fresh check is bound to the displayed review and its human marks.
/// Keep the disputed OCR word local. Never forward file paths or raw diagnostics.
struct HeldRequest {
    enum Reader: String { case vision, paddle }
    enum Scope: String {
        case held, manual

        var schema: String {
            switch self {
            case .held: return "librarian.held.v1"
            case .manual: return "librarian.manual_optical.v1"
            }
        }
    }
    let scope: Scope

    let reader: Reader
    let revision: String
    let sourceDigest: String
    let plan: String
    let marks: String
    let pageCount: Int

    private static func flag(_ value: Any?) -> Bool? {
        guard let number = value as? NSNumber, CFGetTypeID(number) == CFBooleanGetTypeID() else { return nil }
        return number.boolValue
    }

    private static func slot(_ value: Any?) -> UInt32? {
        guard let number = value as? NSNumber, CFGetTypeID(number) != CFBooleanGetTypeID() else { return nil }
        return number as? UInt32
    }

    func summary(_ raw: Object) -> Object? {
        guard raw["schema"] as? String == scope.schema,
              raw["revision"] as? String == revision,
              raw["source_blake3"] as? String == sourceDigest,
              raw["plan_id"] as? String == plan,
              raw["mark_revision"] as? String == marks,
              Self.flag(raw["plan_only"]) == false,
              let values = raw["pages"] as? [Any],
              let pages = OCRRequest.indices(values, through: pageCount),
              let used = raw["reader"],
              let questions = raw["questions"] as? Object else { return nil }
        if pages.isEmpty {
            guard used is NSNull else { return nil }
        } else {
            guard used as? String == reader.rawValue else { return nil }
        }

        let scanned = Set(pages)
        var pageOutcome: [Int:String] = [:]
        var records: Object = [:]
        for (key, value) in questions {
            guard let id = Int(key), id > 0, String(id) == key,
                  let entry = value as? Object, let status = entry["status"] as? String,
                  let n = Self.slot(entry["page"]), n > 0, Int(n) <= pageCount else { return nil }
            let page = Int(n)
            var record: Object = ["page": page, "status": status]
            // Noncomparable words are filtered before OCR. For the other words,
            // protection and missing text are outcomes of the entire page.
            if status != "not_comparable" && scanned.contains(page) {
                let outcome = (status == "protected" || status == "no_text") ? status : "read"
                if let prior = pageOutcome[page], prior != outcome { return nil }
                pageOutcome[page] = outcome
            }
            switch status {
            case "protected", "not_comparable":
                break
            case "no_text", "no_distinct_match", "difference":
                guard scanned.contains(page) else { return nil }
                if status == "no_distinct_match" {
                    guard let reason = entry["reason"] as? String, entry["reading"] == nil else { return nil }
                    switch reason {
                    case "matches_current":
                        guard let slot = Self.slot(entry["original"]), Self.slot(entry["optical"]) != nil else { return nil }
                        record["original"] = Int(slot)
                    case "ambiguous", "unlocated":
                        guard entry["original"] == nil, entry["optical"] == nil else { return nil }
                    default: return nil
                    }
                    record["reason"] = reason
                }
                if status == "difference" {
                    guard let original = Self.slot(entry["original"]), Self.slot(entry["optical"]) != nil,
                          let numeric = Self.flag(entry["numeric"]),
                          let alternative = Self.flag(entry["matches_alternative"]) else { return nil }
                    guard let reading = entry["reading"] as? Object,
                          let text = reading["text"] as? String, !text.isEmpty else { return nil }
                    // Do not echo either choice or show a truncated word.
                    if !alternative && text.utf8.count <= 256 { record["other"] = text }
                    record["original"] = Int(original)
                    record["numeric"] = numeric
                    record["matches_alternative"] = alternative
                }
            default: return nil
            }
            records[key] = record
        }
        guard scanned == Set(pageOutcome.keys) else { return nil }
        return ["scope":scope.rawValue, "revision":revision, "source_blake3":sourceDigest, "reader":used,
                "plan_id":plan, "mark_revision":marks,
                "pages":pages, "questions":records]
    }
}
