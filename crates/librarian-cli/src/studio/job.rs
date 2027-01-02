//! One failed desktop job may carry a bounded, path-free failure code.
//! Never classify a diagnostic by matching text supplied by a PDF or server.
use librarian_native::studio::{JobIssue, ProjectError};
use std::io::ErrorKind;

pub(crate) fn emit(code: &'static str) {
    emit_at(code, None, None, false);
}

pub(crate) fn emit_error(error: &anyhow::Error) {
    emit_at(code(error), page(error), None, false);
}

pub(super) fn page(error: &anyhow::Error) -> Option<u32> {
    match error.downcast_ref::<JobIssue>()? {
        JobIssue::ProtectedContinuation(p)
        | JobIssue::RefinementCheck(p)
        | JobIssue::CoverBudget(p)
            if *p > 0 =>
        {
            Some(*p)
        }
        _ => None,
    }
}

pub(super) fn emit_import_failure(failure: &super::batch::Failure) {
    emit_at(
        failure.code,
        failure.page,
        failure.recovery.as_ref(),
        failure.private_ocr_retry,
    );
}

fn emit_at(
    code: &'static str,
    page: Option<u32>,
    recovery: Option<&super::batch::RecoveryReceipt>,
    private_ocr_retry: bool,
) {
    use super::batch::RecoveryReceipt;
    let mut notice = serde_json::json!({
        "schema": "librarian.failure.v1", "ok": false, "error_code": code
    });
    if let Some(page) = page {
        notice["page"] = serde_json::json!(page);
    }
    if private_ocr_retry
        && recovery.is_none()
        && matches!(code, "failed" | "cover_budget" | "unsupported_reading")
    {
        notice["private_ocr_retry"] = serde_json::Value::Bool(true);
    }
    // The batch receipt also has a path and its enclosing failure has
    // untrusted diagnostics. Pass only fixed codes and page counts.
    if let Some(receipt) = recovery {
        notice["recovery"] = match receipt {
            RecoveryReceipt::Saved { totals, .. } => {
                serde_json::json!({"status": "saved", "totals": totals})
            }
            RecoveryReceipt::SavedUnconfirmed { .. } => {
                serde_json::json!({"status": "saved_unconfirmed"})
            }
            RecoveryReceipt::Failed { code } => {
                serde_json::json!({"status": "failed", "code": code})
            }
        };
    }
    // A closed result pipe must not change the failing exit status.
    let _ = super::emit(&notice);
}

/// A disconnected host may have stopped draining stderr. A timeout or
/// signal on a full progress pipe must not block again on the diagnostic.
/// The separate --job-errors channel remains available on stdout.
pub(crate) fn stderr_unavailable(error: &anyhow::Error) -> bool {
    if librarian_native::studio::host::disconnected() {
        return true;
    }
    if !matches!(
        error.downcast_ref::<JobIssue>(),
        Some(JobIssue::Progress | JobIssue::Cancelled(_))
    ) {
        return false;
    }
    #[cfg(windows)]
    if !std::io::IsTerminal::is_terminal(&std::io::stderr()) {
        return true;
    }
    #[cfg(unix)]
    {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        use std::io::IsTerminal;
        let err = std::io::stderr();
        if !err.is_terminal() {
            let mut fds = [PollFd::new(&err, PollFlags::OUT)];
            let now = Timespec {
                tv_sec: 0,
                tv_nsec: 0,
            };
            return !matches!(poll(&mut fds, Some(&now)), Ok(1))
                || fds[0].revents() != PollFlags::OUT;
        }
    }
    false
}

pub(crate) fn code(error: &anyhow::Error) -> &'static str {
    if matches!(
        error.downcast_ref::<librarian_native::NativeError>(),
        Some(librarian_native::NativeError::PublishedNotDurable { .. })
    ) {
        return "not_durable";
    }
    if let Some(project) = error.downcast_ref::<ProjectError>() {
        return match project {
            ProjectError::Busy => "busy",
            ProjectError::Stale | ProjectError::Moved => "stale",
            ProjectError::MarksChanged => "marks_changed",
            ProjectError::InspectionsChanged => "inspections_changed",
            ProjectError::UnsupportedReading(_) => "unsupported_reading",
            ProjectError::Published(_)
            | ProjectError::MarksPublished(_)
            | ProjectError::InspectionsPublished(_)
            | ProjectError::DirectoryPublished(_)
            | ProjectError::ImagePublished(_) => "not_durable",
        };
    }
    let io = error
        .downcast_ref::<std::io::Error>()
        .map(std::io::Error::kind);
    #[cfg(unix)]
    let io = io.or_else(|| {
        error
            .downcast_ref::<rustix::io::Errno>()
            .map(|e| std::io::Error::from(*e).kind())
    });
    match io {
        Some(ErrorKind::StorageFull | ErrorKind::QuotaExceeded) => return "storage_full",
        Some(ErrorKind::ReadOnlyFilesystem) => return "read_only",
        _ => {}
    }
    match error.downcast_ref::<JobIssue>() {
        Some(JobIssue::Cancelled(_)) => "cancelled",
        Some(JobIssue::Progress) => "progress_failed",
        Some(JobIssue::Model) => "model_file",
        Some(JobIssue::Runtime) => "model_runtime",
        Some(JobIssue::Service) => "model_service",
        Some(JobIssue::Replies) => "invalid_replies",
        Some(JobIssue::SinglePdf) => "unsupported_job",
        Some(JobIssue::Destination(_)) => "destination",
        Some(JobIssue::ProtectedContinuation(_)) => "protected_continuation",
        Some(JobIssue::RefinementCheck(_)) => "refinement_check",
        Some(JobIssue::CoverBudget(_)) => "cover_budget",
        None => match io {
            Some(ErrorKind::PermissionDenied) => "permission",
            Some(ErrorKind::NotFound) => "missing_file",
            Some(ErrorKind::OutOfMemory) => "memory",
            _ => "failed",
        },
    }
}
