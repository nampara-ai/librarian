import AppKit

extension Workspace {
    /// Requests carry a closed set of choices. Paths and the optional token stay in the host.
    func runJob(_ data: Object, _ reply: @escaping Reply) {
        guard let kind = data["kind"] as? String else { return reply(nil, "Choose an operation.") }
        guard kind == "reread" || (data["pages"] == nil && data["planOnly"] == nil) else {
            return reply(nil, "Page selection is available only for standalone OCR or Structure.")
        }
        let target = resolve(data["ticket"])
        let route: [String] = ["studio",kind]
        switch kind {
        case "doctor":
            return launch(kind, route, reply: reply)
        case "import":
            guard let source = target, source.kind == .pdf, source.url.pathExtension.lowercased() == "pdf" else {
                return reply(nil, "Choose a PDF file.")
            }
            let scan = data["scan"] as? Bool == true
            let ocr = scan ? ["--ocr","scan","--reader","auto"] : ["--ocr","off"]
            let start: (URL, Bool) -> Void = { [self] destination, recover in
                let args = ["rip",source.url.path] + ocr + ["--progress","--output",destination.path]
                launch(kind, args, output: destination, privateOCR: recover, reply: reply)
            }
            if scan {
                return savePanel(source.url, ".librarian", "Import PDF to", reply) { start($0, false) }
            }
            if data["custom"] as? Bool == true {
                return Panels.importDestination(for: source.url, in: window) { target, recover, error in
                    guard let target else { return reply(NSNull(),error) }
                    start(target, recover)
                }
            }
            do { start(try Panels.localProject(for: source.url), false) }
            catch { reply(nil, "Cannot create a local project. Use Import PDF to… to choose a writable folder.") }
            return
        case "verify":
            guard let item = target, item.kind == .edition else { return reply(nil, "Choose an edition to verify.") }
            var args = route + [item.url.path]
            if let issued = data["publicationSource"] as? String {
                guard let digest = data["digest"] as? String, isDigest(digest) else {
                    return reply(nil, "The original receipt digest is missing. Use Verify edition with a separately saved digest.")
                }
                guard let source = resolve(issued), source.kind == .project else {
                    return reply(nil,"Select the edition and its project again to compare them.")
                }
                args += ["--project",source.url.path]
            } else if data["withProject"] as? Bool == true {
                guard matches(data), let project = current else { return reply(nil, "Reopen the source project.") }
                args += ["--project",project.url.path]
            }
            if let digest = data["digest"] as? String, !digest.isEmpty {
                guard isDigest(digest) else { return reply(nil,"Enter a 64-character lowercase receipt digest.") }
                args += ["--expected-receipt",digest]
            }
            return launch(kind,args,reply:reply)
        default: break
        }

        guard matches(data), let project = current, let pin = data["revision"] as? String, pin == revision else {
            return reply(nil, "Project revision changed. Refresh and inspect it before continuing.")
        }
        if kind == "check-held" {
            guard let mode = data["scope"] as? String, let scope = HeldRequest.Scope(rawValue:mode),
                  let edition = project.edition, isDigest(pin), isDigest(sourceDigest),
                  let plan = data["plan_id"] as? String, isDigest(plan),
                  let marks = data["mark_revision"] as? String, isDigest(marks) else {
                return reply(nil,"Attach a clean edition and refresh the review before checking these words.")
            }
            guard let name = (data["reader"] ?? "vision") as? String,
                  let reader = HeldRequest.Reader(rawValue: name) else {
                return reply(nil,"Choose macOS Vision or Paddle OCR to check print.")
            }
            guard reader != .paddle || paddleAssetsPresent else {
                return reply(nil,"Run System check to confirm this copy of Studio includes Paddle OCR.")
            }
            let held = HeldRequest(scope:scope, reader:reader, revision:pin, sourceDigest:sourceDigest,
                                   plan:plan, marks:marks, pageCount:pageCount)
            var args = route + [project.url.path,"--edition",edition.path,"--reader",reader.rawValue,
                                "--plan-id",plan,"--mark-revision",marks,"--include-reading","--progress"]
            if scope == .manual { args.append("--manual-only") }
            return launch(kind, args, held:held, reply:reply)
        }
        if kind == "image" {
            return Panels.pick(.image, in: window) { [self] url in
                guard let url else { return reply(NSNull(),nil) }
                guard matches(data), revision == pin else { return reply(nil,"Project changed during image selection.") }
                guard isDigest(pin) else { return reply(nil,"Refresh the project before staging an image.") }
                launch(kind, route + [project.url.path], image:(url, pin), reply:reply)
            }
        }
        var args = route + [project.url.path,"--revision",pin]
        var title = "", suffix = ""
        var confirm: [String] = []
        var child = false
        #if RANK_ONLY
        let access: String? = nil
        #else
        var access: String?
        #endif
        var request: OCRRequest?
        switch kind {
        case "clean":
            let mode = data["mode"] as? String ?? "focused"
            let modes = ["focused","missing","all"]
            let reader = data["reader"] as? String ?? "vision"
            guard ["vision", "vision-fast", "vision-detect"].contains(reader) else { return reply(nil,"Choose a bundled reader.") }
            if modes.contains(mode) {
                args += ["--reread",mode,"--reader",reader]
                child = true
            } else if mode != "off" {
                return reply(nil,"Choose a recognition mode.")
            }
            switch data["cache"] as? String {
            case "fresh": args += ["--fresh"]
            case "off": args += ["--no-cache"]
            default: break
            }
            args += ["--progress"]
            title = "Save proposed edition"
            suffix = " — Proposal"
            guard let marks = data["marks"] as? String, isDigest(marks) else {
                return reply(nil,"Refresh the review list before cleaning.")
            }
            args += ["--mark-revision",marks]
            if let model {
                guard model.isFileURL, model.pathExtension.lowercased() == "gguf" else {
                    return reply(nil, "Choose a GGUF file on this Mac first.")
                }
                let requested = data["profile"]
                guard let profile = requested == nil ? runtime.localProfiles.first : requested as? String,
                      runtime.localProfiles.contains(profile) else {
                    return reply(nil, "This installation does not support that GGUF comparison method.")
                }
                args += ["--model-file",model.path,"--threads","2","--profile",profile]
                break
            }
            #if RANK_ONLY
            return reply(nil, "Choose a GGUF file on this Mac first.")
            #else
            if let service {
                guard data["profile"] == nil || (data["profile"] as? String) == service.profile else {
                    return reply(nil, "The comparison method does not match the configured service.")
                }
                confirm.append("Studio will send text excerpts from this project to \(service.model) at \(service.endpoint). Confirm this is the approved local service for this document.")
                args += ["--endpoint",service.endpoint,"--model",service.model,"--profile",service.profile]
                if !service.revision.isEmpty { args += ["--service-revision",service.revision] }
                if let ca = service.ca { args += ["--ca",ca.path] }
                if !service.token.isEmpty {
                    confirm.append("Studio will save the edition and review. Model decisions will bypass the project cache.")
                    args += ["--use-local-token"]
                    access = service.token
                }
            } else {
                return reply(nil, "Choose a local model or configure an approved service first.")
            }
            #endif
        case "reread":
            guard isDigest(pin), isDigest(sourceDigest) else {
                return reply(nil, "Refresh the project before rereading it.")
            }
            guard let pass = OCRRequest(data, revision: pin, sourceDigest: sourceDigest,
                                        pageCount: pageCount, sensitive: sensitive) else {
                return reply(nil, "Check the reread mode, reader, cache setting and PDF pages.")
            }
            request = pass
            args += pass.arguments + ["--progress"]
            switch pass.mode {
            case .structure:
                guard structureInstalled == true else {
                    return reply(nil, "Structure requires the bundled layout and table models and ONNX Runtime.")
                }
                title = "Create a project with inferred structure"
                suffix = " — Structure.librarian"
            case .selective:
                title = "Create a project with selective OCR"
                suffix = " — Selective OCR.librarian"
            default:
                title = pass.mode == .scan ? "Save a new project with scanned pages" : "Create a project with additional OCR"
                suffix = " — OCR.librarian"
            }
            if let planOnly = data["planOnly"] {
                guard let flag = planOnly as? NSNumber, CFGetTypeID(flag) == CFBooleanGetTypeID(),
                      flag.boolValue else { return reply(nil,"Choose whether to review the reread plan again.") }
                return launch(kind,args + ["--plan-only"],ocr:pass,reply:reply)
            }
        case "export":
            args += ["--progress"]
            title = "Export Markdown"
            if let refs = uncertainReferences, !refs.isEmpty {
                let pages = refs.prefix(12).map(String.init).joined(separator: ", ") + (refs.count > 12 ? "…" : "")
                let label = refs.count == 1 ? "page" : "pages"
                confirm.append("Check edited table references on PDF \(label) \(pages). Raised or lowered digits can run into a date or amount. Compare the Markdown with the printed cell.")
            } else {
                // Insist on a check at publication even when the current
                // revision has no warning in the inspector.
                args.append("--fail-on-uncertain-reference")
            }
            suffix = " — Markdown"
            if data["transcript"] as? Bool == true { args.append("--transcript") }
            if data["textOnly"] as? Bool == true { args.append("--text-only") }
        default: return reply(nil, "Unknown operation.")
        }

        if !sensitive.isEmpty {
            let pages = sensitive.prefix(14).map(String.init).joined(separator: ", ") + (sensitive.count > 14 ? "…" : "")
            let AI = kind == "clean" ? " Model requests can include this material." : ""
            let label = sensitive.count == 1 ? "page" : "pages"
            confirm.append("Check \(label) \(pages). Redactions, covered text or incomplete checks mean this internal copy may expose protected material.\(AI) Studio does not remove confidential information.")
            if kind == "reread" {
                let scope = pageCount == 1 ? "the original PDF page" : "all \(pageCount) PDF pages, including skipped pages"
                confirm.append("The copy includes \(scope). Its raw Markdown can contain the original text before your edits.")
            } else {
                args += ["--sensitive-copy"]
            }
        }
        let proceed = { [self] in
            savePanel(project.url, suffix, title, reply) { [self] output in
                guard matches(data), revision == pin else { return reply(nil,"The project changed. Refresh it first.") }
                let read = child ? URL(fileURLWithPath: output.path + ".read.librarian") : nil
                guard read.map({ !FileManager.default.fileExists(atPath: $0.path) }) ?? true else {
                    return reply(nil,"An OCR project with that name exists. Choose a new name.")
                }
                launch(kind,args + ["--output",output.path],output:output,read:read,token:access,ocr:request,reply:reply)
            }
        }
        if !confirm.isEmpty {
            Panels.confirm("Check this document before continuing",confirm.joined(separator: "\n\n"),
                           button:"Continue",in:window) { ok in
                if ok { proceed() } else { reply(NSNull(),nil) }
            }
        } else { proceed() }
    }

    func isDigest(_ value: String) -> Bool {
        value.utf8.count == 64 && value.utf8.allSatisfy { (48...57).contains($0) || (97...102).contains($0) }
    }

    private func savePanel(_ source: URL, _ suffix: String, _ title: String, _ reply: @escaping Reply,
                           _ next: @escaping (URL) -> Void) {
        Panels.destination(for: source, suffix: suffix, title: title, in: window) { target, error in
            guard let target else { return reply(NSNull(),error) }
            next(target)
        }
    }

    // Keep page geometry, observations and paths out of the result dialog.
    private func publicReport(_ kind: String, _ raw: Object, planOnly: Bool, ocr: OCRRequest?, imageRevision: String?) -> Object? {
        var result: Object = [:]
        func counts(_ source: Object, _ keys: [String]) -> Bool {
            for key in keys {
                guard let value = source[key] as? NSNumber, CFGetTypeID(value) != CFBooleanGetTypeID(),
                      let n = value as? Int, n >= 0 else { return false }
                result[key] = n
            }
            return true
        }
        switch kind {
        case "doctor":
            return JobReports.inventory(raw)
        case "import":
            guard counts(raw, ["pages","words","blocks","findings"]) else { return nil }
        case "image":
            guard let pin = imageRevision, revision == pin,
                  (raw["version"] as? Object)?["revision"] as? String == pin,
                  let asset = raw["asset"] as? String, isDigest(asset) else { return nil }
            result["version"] = ["revision":pin]
            result["asset"] = asset
        case "reread":
            guard let ocr, revision == ocr.revision, sourceDigest == ocr.sourceDigest,
                  pageCount == ocr.pageCount else { return nil }
            return ocr.summary(raw, planOnly: planOnly)
        case "clean", "export":
            guard let sensitiveCopy = raw["sensitive_copy"] as? Bool, counts(raw, ["images"]),
                  let receipt = raw["receipt_blake3"] as? String, isDigest(receipt) else { return nil }
            result["receipt_blake3"] = receipt
            result["sensitive_copy"] = sensitiveCopy
            if kind == "export" {
                guard let pending = raw["pages_needing_ocr"] as? [Any],
                      let affected = raw["sensitive_pages"] as? [Any],
                      let replacements = raw["replacement_character_pages"] as? [Any],
                      let pages = OCRRequest.indices(replacements, through: pageCount) else { return nil }
                result["replacement_character_pages"] = pages
                guard let refs = raw["uncertain_reference_pages"] as? [Any],
                      let numbers = OCRRequest.indices(refs, through: pageCount) else { return nil }
                result["uncertain_reference_pages"] = numbers
                if let value = raw["recovery_pages"] {
                    guard let review = value as? Object else { return nil }
                    var groups = [String: [Int]]()
                    for key in ["missing", "weak", "unmeasured"] {
                        guard let values = review[key] as? [Any],
                              let numbers = OCRRequest.indices(values, through: pageCount) else { return nil }
                        groups[key] = numbers
                    }
                    let unknown = Set(groups["unmeasured"] ?? [])
                    guard unknown.isDisjoint(with: groups["missing"] ?? []),
                          unknown.isDisjoint(with: groups["weak"] ?? []) else { return nil }
                    result["recovery_pages"] = groups
                }
                result["pages_needing_ocr"] = pending.count
                result["sensitive_page_count"] = affected.count
            } else {
                if let value = raw["detached_pages"] {
                    guard raw["parent_revision"] as? String == revision,
                          let indices = value as? [Any],
                          let pages = OCRRequest.indices(indices, through: pageCount) else { return nil }
                    result["detached_pages"] = pages
                }
                guard counts(raw, ["sensitive_page_count","recommended","kept","review","unresolved",
                                   "questions","requests","cached","invalid_answers","abstentions"]) else { return nil }
                if let coverage = raw["coverage"] as? Object {
                    guard counts(coverage, ["manual_only","human_kept","human_deferred","inspect_source","eligible",
                                            "fresh_comparisons","cached_comparisons","model_kept",
                                            "withheld_recommendations","withheld_keeps","inconclusive",
                                            "document_protected_blocks"]),
                          let pending = coverage["document_pages_pending_ocr"] as? [Int] else { return nil }
                    result["pages_needing_ocr"] = pending.count
                    let marks = ["open_at_cleanup", "keep_at_cleanup", "later_at_cleanup"]
                    if marks.contains(where: { coverage[$0] != nil }) {
                        guard counts(coverage, marks),
                              let open = result["open_at_cleanup"] as? Int,
                              let keep = result["keep_at_cleanup"] as? Int,
                              let later = result["later_at_cleanup"] as? Int,
                              let questions = result["questions"] as? Int,
                              let suggested = result["recommended"] as? Int,
                              suggested <= open, open <= questions, keep <= questions - open,
                              later == questions - open - keep else { return nil }
                    }
                }
            }
        case "verify":
            guard counts(raw, ["files","bytes"]), let receipt = raw["receipt_blake3"] as? String,
                  isDigest(receipt), let pinned = raw["pinned"] as? Bool,
                  let checked = raw["project_checked"] as? Bool, let proposal = raw["proposal"] as? Bool else { return nil }
            result["receipt_blake3"] = receipt
            result["pinned"] = pinned
            result["project_checked"] = checked
            result["proposal"] = proposal
            if let value = raw["print_summary"], !(value is NSNull) {
                guard let summary = value as? Object else { return nil }
                // Expose only numeric totals. Keep source and page data in the host.
                var totals: [String: Int] = [:]
                for key in ["pages", "ink_measured", "ink_unmeasured", "contrasting_ink", "math_signs"] {
                    guard let n = summary[key] as? NSNumber,
                          CFGetTypeID(n) != CFBooleanGetTypeID(),
                          let count = n as? Int, count >= 0 else { return nil }
                    totals[key] = count
                }
                guard let contrasting = totals["contrasting_ink"],
                      let measured = totals["ink_measured"], contrasting <= measured else { return nil }
                result["print_summary"] = totals
            }
            if proposal {
                guard counts(raw, ["proposed_changes"]) else { return nil }
                if checked {
                    guard let current = raw["marks_current"] as? Bool else { return nil }
                    result["marks_current"] = current
                }
            }
        default: return nil
        }
        return result
    }

    private func launch(_ kind: String, _ args: [String], output: URL? = nil, read: URL? = nil,
                        token: String? = nil, image: (url: URL, revision: String)? = nil, ocr: OCRRequest? = nil,
                        held: HeldRequest? = nil, privateOCR: Bool = false, reply: @escaping Reply) {
        guard active == nil, !writing, !switching else { return reply(nil,"Another operation is in progress.") }
        var arguments = ["--json","--job-errors"] + args
        let privateDestination: PrivateReviewDestination?
        if privateOCR, kind == "import", let output {
            privateSelection = nil
            privateDestination = PrivateReviewDestination(output)
            arguments.append("--recover-on-failure")
        } else { privateDestination = nil }
        if ["image", "export", "reread", "clean", "check-held"].contains(kind) {
            guard let binding = current?.binding, isDigest(binding) else {
                return reply(nil,"Open the intended project again before starting this job.")
            }
            arguments += ["--project-binding",binding]
        }
        var imageInput: FileHandle?
        let imageRevision = image?.revision
        if kind == "image" {
            guard let image, let selection = Panels.openImage(image.url) else {
                return reply(nil,"Choose a readable PNG or JPEG file up to 64 MiB.")
            }
            imageInput = selection.file
            arguments += ["--stdin","--stdin-stamp",selection.stamp,"--revision",image.revision]
        }
        var env = environment
        if let token { env["LIBRARIAN_LOCAL_TOKEN"] = token }
        // Decide at launch, after confirmation. The CLI checks the actual page
        // count and limits the size of the snapshot shared with the renderer.
        let publishing = kind == "clean" || kind == "export"
        let split = publishing && !recoverWithOneRenderer && canSplitRendering
        if split {
            // Auditing precedes illustration export. Each phase can use
            // one helper and keeps its own source and workload limits.
            arguments += ["--audit-workers", "2", "--image-workers", "2"]
        }
        let job = StudioJob(executable: cli, arguments: arguments, environment: env,
                            watchHost: ["import", "reread", "check-held", "clean", "export"].contains(kind))
        active = job
        emit(["type":"progress", "kind":kind, "started":true])
        let start = ProcessInfo.processInfo.systemUptime
        let origin = current
        job.start(image: imageInput, progress: { [weak self] record in
            guard let self, self.active === job else { return }
            self.emit(["type":"progress", "kind":kind, "record":record])
        }) { [self] outcome in
            active = nil
            let raw = outcome["output"] as? Object
            let cancelled = outcome["cancelled"] as? Bool == true ||
                (raw?["schema"] as? String == "librarian.failure.v1" && raw?["error_code"] as? String == "cancelled")
            // Doctor also returns a useful inventory with status 1 when PDFium cannot load.
            let completed = outcome["ok"] as? Bool == true
            let inventory = kind == "doctor" && outcome["exit"] as? Int == 1 && raw?["rip_ready"] as? Bool == false
            var rereadChild: OCRRequest.Child?
            let report: Object? = completed || inventory ? raw.flatMap {
                if let held {
                    guard !cancelled, let origin, current?.ticket == origin.ticket,
                          revision == held.revision, sourceDigest == held.sourceDigest,
                          pageCount == held.pageCount else { return nil }
                    return held.summary($0)
                }
                guard let report = publicReport(kind, $0, planOnly: output == nil,
                                                ocr: ocr, imageRevision: imageRevision) else { return nil }
                if kind == "reread", output != nil {
                    // OCRRequest.summary already matched the child's source to this request.
                    guard let ocr, let childRevision = ($0["version"] as? Object)?["revision"] as? String,
                          isDigest(childRevision) else { return nil }
                    rereadChild = OCRRequest.Child(sourceDigest: ocr.sourceDigest, revision: childRevision,
                                                   pageCount: ocr.pageCount)
                } else if kind == "clean", read != nil {
                    guard let origin, current?.ticket == origin.ticket,
                          $0["parent_revision"] as? String == revision,
                          let childRevision = $0["revision"] as? String, isDigest(childRevision),
                          isDigest(sourceDigest), pageCount > 0 else { return nil }
                    rereadChild = OCRRequest.Child(sourceDigest: sourceDigest, revision: childRevision,
                                                   pageCount: pageCount)
                }
                return report
            } : nil
            if kind == "doctor" {
                structureInstalled = cancelled ? nil : report?["structure_installed"] as? Bool
                paddleAssetsPresent = completed && !cancelled && report?["paddle_assets_present"] as? Bool == true
            }
            let started = outcome["exit"] as? Int != -1
            let success = completed && report != nil
            let critical = outcome["memory_stop"] as? Bool == true
            if publishing && success && !critical {
                recoverWithOneRenderer = false
            } else if publishing && (critical || (split && !cancelled && !success)) {
                // Do not retry a write or an inference request automatically.
                recoverWithOneRenderer = true
            }
            var response: Object = ["ok":success, "report":report ?? [:], "kind":kind,
                                  "elapsed": Int((ProcessInfo.processInfo.systemUptime - start)*1000),
                                  "cancelled":cancelled]
            if publishing && critical { response["memory_stop"] = true }
            if !success {
                // Neither stderr nor arbitrary command output is a public diagnostic.
                // A failed OCR preview may still allow a separate, revision-checked
                // clean using existing words. Never offer it after a stop or stale pin.
                if kind == "reread", ocr?.mode.isRefinement == false, output == nil, !cancelled,
                   (completed || (raw?["schema"] as? String == "librarian.failure.v1" &&
                                  raw?["error_code"] as? String == "failed")) {
                    response["existing_only"] = true
                }
                if !started {
                    response["message"] = "Studio could not start the command. Check the installation before retrying."
                } else if critical {
                    response["message"] = "The Mac reported critical memory pressure. Studio requested a stop. Check the destination and close other apps before retrying."
                } else if cancelled { response["message"] = "Stop requested. Completion was not confirmed." }
                else if inventory && report != nil { response["message"] = "PDFium could not load. Check the Studio installation before importing PDFs." }
                else if kind == "import", !privateOCR, outcome["exit"] as? Int == 1,
                        let reason = JobReports.privateRetryReason(raw) {
                    response["message"] = reason
                    response["privateOCRRetry"] = true
                }
                else if let advice = JobReports.recovery(raw, kind: kind) { response["message"] = advice }
                else if kind == "image" { response["message"] = "Could not confirm the image for this revision. Refresh the project and check the image." }
                else if kind == "verify" { response["message"] = "Verification did not complete successfully. Check the edition, any supplied receipt digest and the selected project revision." }
                else if outcome["ok"] as? Bool == true { response["message"] = "The command finished but its report was incomplete or unexpected." }
                else { response["message"] = "Check the source, current project revision, settings and destination before retrying." }
                // A late Stop may arrive on the main queue after the files
                // were committed. Suppress the ticket, but keep a warning.
                let projected = privateOCR && (outcome["exit"] as? Int == 1) ? JobReports.privateReview(raw) : nil
                if started, privateOCR, (cancelled || critical || raw == nil ||
                    (raw?["recovery"] != nil && projected == nil) ||
                    raw?["error_code"] as? String == "progress_failed"), let message = response["message"] as? String {
                    response["message"] = message + " A .private-recovery folder may contain sensitive files. Check the destination before retrying."
                }
                if privateOCR, kind == "import", !cancelled, !critical,
                   outcome["exit"] as? Int == 1, var review = projected {
                    if raw?["error_code"] as? String == "failed" {
                        response["message"] = "Studio could not verify the visible text in this PDF."
                    }
                    if review["status"] as? String == "saved", let selection = privateDestination?.selection() {
                        let ticket = UUID().uuidString
                        privateSelection = (ticket, selection)
                        review["ticket"] = ticket
                    }
                    response["privateReview"] = review
                }
                if publishing && recoverWithOneRenderer && (critical || split),
                   let message = response["message"] as? String {
                    response["message"] = message + " The next cleanup or export will use one renderer."
                }
            }
            // A stop or a late publication failure can still leave a durable OCR child.
            // Never infer successful publication only from the presence of that directory.
            if started, let output, FileManager.default.fileExists(atPath: output.path) {
                if kind == "reread" || kind == "import" {
                    // Existence after failure cannot establish who created the folder.
                    if success && (kind == "import" || rereadChild != nil) {
                        response["project"] = remember(output, as: .project, reread: rereadChild).brief
                    } else {
                        response["recovery"] = remember(output, as: .project, revealOnly: true).brief
                    }
                } else {
                    response["edition"] = remember(output,as:.edition).brief
                }
            }
            if let read {
                if FileManager.default.fileExists(atPath: read.appendingPathComponent("blocks.json").path) {
                    if success, let rereadChild {
                        response["project"] = remember(read, as: .project, edition: output, reread: rereadChild).brief
                    } else {
                        response["recovery"] = remember(read, as: .project, revealOnly: true).brief
                    }
                }
            } else if let origin, success && kind == "clean" {
                response["project"] = remember(origin.url, as:.project, edition:output).brief
            }
            reply(response,nil)
        }
        if split || (kind == "clean" && model != nil) { job.watchPublicationMemory() }
    }
}
