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

pub(crate) fn code(error: &anyhow::Error) -> &'static str {
    if let Some(project) = error.downcast_ref::<ProjectError>() {
        return match project {
            ProjectError::Busy => "busy",
            ProjectError::Stale => "stale",
            ProjectError::MarksChanged => "marks_changed",
            ProjectError::InspectionsChanged => "inspections_changed",
            ProjectError::UnsupportedReading(_) => "unsupported_reading",
            ProjectError::Published(_)
            | ProjectError::MarksPublished(_)
            | ProjectError::InspectionsPublished(_) => "not_durable",
        };
    }
    let io = error
        .downcast_ref::<std::io::Error>()
        .map(std::io::Error::kind);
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
        None => match io {
            Some(ErrorKind::PermissionDenied) => "permission",
            Some(ErrorKind::NotFound) => "missing_file",
            Some(ErrorKind::OutOfMemory) => "memory",
            _ => "failed",
        },
    }
}
