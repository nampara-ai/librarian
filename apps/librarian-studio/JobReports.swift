import Foundation

/// One-based PDF pages. Omission alone means the whole project. A malformed
/// selection must never broaden a request or turn an OCR plan into a scan.
struct OCRRequest {
    let mode: String
    let revision: String
    let pageCount: Int
    let selection: [Int]?

    init?(_ data: Object, revision: String, pageCount: Int) {
        guard let mode = data["mode"] as? String, ["missing", "focused", "all", "scan"].contains(mode),
              pageCount > 0 else { return nil }
        self.mode = mode
        self.revision = revision
        self.pageCount = pageCount
        if let value = data["pages"] {
            guard let pages = value as? [Any], !pages.isEmpty, pages.count <= 2_000,
                  let checked = Self.indices(pages, through: pageCount) else { return nil }
            selection = checked
        } else {
            guard mode != "scan" else { return nil }
            selection = nil
        }
    }

    var arguments: [String] {
        var args = mode == "scan" ? [] : ["--mode",mode]
        if let selection {
            args += [mode == "scan" ? "--scan-pages" : "--pages", selection.map(String.init).joined(separator: ",")]
        }
        return args
    }

    // WebKit can send an integral JavaScript Number as a double. Require
    // an exact, in-range Int and exclude bridging of true and false to 1 and 0.
    fileprivate static func indices(_ values: [Any], through limit: Int) -> [Int]? {
        var pages: [Int] = []
        for value in values {
            guard let number = value as? NSNumber, CFGetTypeID(number) != CFBooleanGetTypeID(),
                  let page = number as? Int, page > (pages.last ?? 0), page <= limit else { return nil }
            pages.append(page)
        }
        return pages
    }

    /// Retain page numbers and counts only. No file paths, coordinates or
    /// OCR readings enter the confirmation sheet.
    func summary(_ raw: Object, planOnly: Bool) -> Object? {
        guard let plan = planOnly ? raw : raw["plan"] as? Object,
              (plan["parent"] as? Object)?["revision"] as? String == revision,
              plan["mode"] as? String == mode, let jobs = plan["pages"] as? [Object],
              let skipped = plan["protected"] as? [Any],
              let protected = Self.indices(skipped, through: pageCount),
              let pages = Self.indices(jobs.compactMap { $0["page"] }, through: pageCount),
              pages.count == jobs.count, Set(pages).isDisjoint(with: protected) else { return nil }
        let covered = Set(pages + protected)
        let scan = mode == "scan"
        if let selection {
            guard covered.isSubset(of: selection), !scan || selection.count == covered.count else { return nil }
        }
        var regions = 0, probes = 0
        for job in jobs {
            guard let crops = job["regions"] as? [Any],
                  let markers = (job["marker_probes"] ?? []) as? [Any],
                  !crops.isEmpty || !markers.isEmpty else { return nil }
            regions += crops.count
            probes += markers.count
        }
        guard plan["regions"] as? Int == regions, plan["marker_probes"] as? Int == probes else { return nil }
        var result: Object = [
            "plan_only": planOnly, "scan": scan, "pages": pages.count, "protected": protected.count,
            "page_numbers": pages, "protected_pages": protected,
            "regions": regions, "marker_probes": probes
        ]
        if scan && !planOnly {
            guard protected.isEmpty, let replaced = raw["words_replaced"] as? Int, replaced >= 0,
                  let empty = (raw["scan_no_text"] ?? []) as? [Any],
                  let missing = Self.indices(empty, through: pageCount),
                  Set(missing).isSubset(of: pages) else { return nil }
            result["words_replaced"] = replaced
            result["scan_no_text"] = missing
        }
        return result
    }
}

enum JobReports {
    static func inventory(_ raw: Object) -> Object? {
        guard let ready = raw["rip_ready"] as? Bool,
              let pdf = raw["pdfium"] as? Object, pdf["loadable"] as? Bool == ready,
              let apple = (raw["ocr"] as? Object)?["apple"] as? Object else { return nil }
        func installed(_ name: String) -> Bool {
            guard let engine = raw[name] as? Object else { return false }
            return engine["sibling_present"] as? Bool == true && engine["execute_bit"] as? Bool == true
        }
        return ["rip_ready": ready, "vision_present": apple["status"] as? String == "present_not_run",
                "ranker_present": installed("ranker"), "server_present": installed("llama_server")]
    }

    static func recovery(_ raw: Object?) -> String? {
        guard let raw, raw["schema"] as? String == "librarian.failure.v1",
              raw["ok"] as? Bool == false, let code = raw["error_code"] as? String else { return nil }
        switch code {
        case "busy": return "Another operation holds this project. Wait for it to finish, then try again."
        case "stale": return "The project changed on disk. Refresh and review the latest revision before retrying."
        case "marks_changed", "inspections_changed":
            return "Review decisions changed on disk. Refresh the project and check those decisions again."
        case "unsupported_reading": return "This version of Studio cannot use the saved reading. Check the project and application versions."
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
    let revision: String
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
        guard raw["schema"] as? String == "librarian.held.v1",
              raw["revision"] as? String == revision,
              raw["plan_id"] as? String == plan,
              raw["mark_revision"] as? String == marks,
              Self.flag(raw["plan_only"]) == false,
              let values = raw["pages"] as? [Any],
              let pages = OCRRequest.indices(values, through: pageCount),
              let questions = raw["questions"] as? Object else { return nil }
        if pages.isEmpty {
            guard raw["reader"] is NSNull else { return nil }
        } else {
            guard raw["reader"] as? String == "vision" else { return nil }
        }

        let scanned = Set(pages)
        var accounted = Set<Int>()
        var records: Object = [:]
        for (key, value) in questions {
            guard let id = Int(key), id > 0, String(id) == key,
                  let entry = value as? Object, let status = entry["status"] as? String,
                  let n = Self.slot(entry["page"]), n > 0, Int(n) <= pageCount else { return nil }
            let page = Int(n)
            var record: Object = ["page": page, "status": status]
            switch status {
            case "protected":
                if scanned.contains(page) { accounted.insert(page) }
            case "not_comparable":
                break
            case "no_text", "no_distinct_match", "difference":
                guard scanned.contains(page) else { return nil }
                accounted.insert(page)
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
        guard scanned == accounted else { return nil }
        return ["revision":revision, "plan_id":plan, "mark_revision":marks,
                "pages":pages, "questions":records]
    }
}
