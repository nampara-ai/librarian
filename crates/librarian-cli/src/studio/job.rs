//! One failed desktop job may carry a bounded, path-free failure code.
//! Never classify a diagnostic by matching text supplied by a PDF or server.
use librarian_native::studio::{JobIssue, ProjectError};
use std::io::ErrorKind;

pub(crate) fn emit(code: &'static str) {
    // Failure to write this notice must not change a failing exit status.
    let _ = super::emit(&serde_json::json!({
        "schema": "librarian.failure.v1", "ok": false, "error_code": code
    }));
}

pub(crate) fn emit_error(error: &anyhow::Error) {
    let code = code(error);
    if let Some(JobIssue::ProtectedContinuation(page) | JobIssue::RefinementCheck(page)) =
        error.downcast_ref::<JobIssue>()
        && *page > 0
    {
        let _ = super::emit(&serde_json::json!({
            "schema": "librarian.failure.v1", "ok": false, "error_code": code, "page": page
        }));
    } else {
        emit(code);
    }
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
        None => match io {
            Some(ErrorKind::PermissionDenied) => "permission",
            Some(ErrorKind::NotFound) => "missing_file",
            Some(ErrorKind::OutOfMemory) => "memory",
            _ => "failed",
        },
    }
}
