//! The answers for refused uploads: the status and the message of each refusal.

use super::*;

pub(super) fn not_authorized() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        "unauthorized",
        "A valid ingest key is required.",
    )
}

pub(super) fn not_multipart() -> ApiError {
    ApiError::new(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "unsupported_media_type",
        "Send multipart/form-data with a boundary.",
    )
}

pub(super) fn storage_full() -> ApiError {
    ApiError {
        retry_after: Some(3600),
        ..ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "storage_full",
            "The server has no room for more reports at the moment.",
        )
    }
}

pub(super) fn reports_full() -> ApiError {
    ApiError {
        retry_after: Some(3600),
        ..ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "reports_full",
            "The server holds as many reports as it keeps at the moment.",
        )
    }
}

/// The answer for a refused upload.
pub(super) fn refusal(error: IngestError) -> ApiError {
    match error {
        IngestError::TooLarge => ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_large",
            "The report is larger than the server accepts.",
        ),
        IngestError::Timeout => ApiError::new(
            StatusCode::REQUEST_TIMEOUT,
            "timeout",
            "The upload was too slow.",
        ),
        IngestError::BadBody => {
            ApiError::bad_request("bad_body", "The request body could not be read.")
        }
        IngestError::BadEncoding => {
            ApiError::bad_request("bad_encoding", "The gzip data is damaged.")
        }
        IngestError::BadMultipart(why) => ApiError::bad_request(
            "bad_multipart",
            format!("The form is not well formed: {why}."),
        ),
        IngestError::NoMinidump => ApiError::bad_request(
            "no_minidump",
            "The form has no part named upload_file_minidump.",
        ),
        IngestError::DuplicateMinidump => {
            ApiError::bad_request("bad_multipart", "The form has more than one minidump part.")
        }
        IngestError::NotAMinidump => {
            ApiError::bad_request("not_a_minidump", "The upload is not a minidump.")
        }
    }
}
