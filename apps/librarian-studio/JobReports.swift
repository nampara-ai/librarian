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
    private static func indices(_ values: [Any], through limit: Int) -> [Int]? {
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
