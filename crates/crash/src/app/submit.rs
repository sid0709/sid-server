//! The upload handler: the checks in order of cost, then the body, the parts and the stored report.

use super::{
    errors::{not_authorized, not_multipart, refusal, reports_full, storage_full},
    values::{annotations_json, clip, query_value},
    *,
};

pub(super) async fn submit(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    uri: Uri,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let mut body = Some(body);
    match try_submit(&state, peer, &uri, &headers, &mut body).await {
        Ok(id) => {
            state.stats.accepted.fetch_add(1, Ordering::Relaxed);
            ([(CONTENT_TYPE, "text/plain; charset=utf-8")], id).into_response()
        }
        Err(error) => {
            // Refused before the body was read. Answering while the client is still sending
            // makes the connection reset, and the client never sees the answer: read the rest
            // and throw it away first (unless the client waits to be told to send it, or says
            // it is more than a report may be).
            if let Some(unread) = body.take()
                && should_drain(&headers, state.config.max_body())
            {
                ingest::drain(
                    unread,
                    usize::try_from(state.config.max_body()).unwrap_or(usize::MAX),
                    state.config.body_idle_timeout.min(DRAIN_IDLE),
                    state.config.body_total_timeout.min(DRAIN_TOTAL),
                )
                .await;
            }
            let counter = match error.code {
                "rate_limited" => &state.stats.refused_rate,
                "unauthorized" => &state.stats.refused_key,
                "storage_full" | "reports_full" => &state.stats.refused_storage,
                "busy" => &state.stats.refused_busy,
                _ => &state.stats.refused_invalid,
            };
            counter.fetch_add(1, Ordering::Relaxed);
            let mut response = error.into_response();
            // A crash reporter does not log in: there is no challenge to answer.
            response.headers_mut().remove(WWW_AUTHENTICATE);
            response
        }
    }
}

/// The whole upload. Returns the new report's id.
async fn try_submit(
    state: &Arc<AppState>,
    peer: SocketAddr,
    uri: &Uri,
    headers: &HeaderMap,
    body: &mut Option<Body>,
) -> Result<String, ApiError> {
    let config = &state.config;

    // 1. Everything that is decided from the request line and the headers, before a byte of the
    //    body is read: the client's rate, the key, the global rate, room on disk, a free slot.
    let client = state.client_key(peer, headers);
    if let Err(limited) = state.per_ip.check(&client) {
        return Err(ApiError::too_many(limited.retry_after_secs()));
    }
    let _running = state.inflight.enter(client).ok_or_else(|| ApiError {
        retry_after: Some(30),
        ..ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "This client has uploads running already, try again shortly.",
        )
    })?;
    let presented = query_value(uri.query(), "key").or_else(|| {
        headers
            .get("x-sid-key")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    });
    let mut label = match presented {
        Some(key) => Some(state.label_for(&key).ok_or_else(not_authorized)?),
        None => None,
    };
    if let Err(limited) = state.global.check(&()) {
        return Err(ApiError::too_many(limited.retry_after_secs()));
    }
    if state.store.stored_bytes() >= config.max_storage {
        return Err(storage_full());
    }
    if state.store.report_count() >= config.max_reports {
        return Err(reports_full());
    }
    let _slot = state.uploads.try_acquire().map_err(|_| ApiError {
        retry_after: Some(30),
        ..ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "busy",
            "The server is receiving other reports, try again shortly.",
        )
    })?;
    let boundary = headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .ok_or_else(not_multipart)
        .and_then(|value| ingest::boundary_of(value).ok_or_else(not_multipart))?;
    let max_body = usize::try_from(config.max_body()).unwrap_or(usize::MAX);
    let announced = headers
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<usize>().ok());
    if announced.is_some_and(|length| length > max_body) {
        return Err(refusal(IngestError::TooLarge));
    }
    let gzip = match headers
        .get("content-encoding")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        None | Some("" | "identity") => false,
        Some("gzip" | "x-gzip") => true,
        Some(_) => {
            return Err(ApiError::new(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "unsupported_encoding",
                "Only gzip or no content encoding is accepted.",
            ));
        }
    };

    // 2. The body, then its parts.
    let body = ingest::read_body(
        body.take().ok_or_else(ApiError::internal)?,
        &BodyLimits {
            limit: max_body,
            expected: announced,
            idle: config.body_idle_timeout,
            total: config.body_total_timeout,
            min_rate: config.min_upload_rate,
            grace: config.rate_grace,
        },
    )
    .await
    .map_err(refusal)?;
    let max_dump = config.max_dump;
    let Upload {
        dump,
        mut fields,
        ignored,
    } = blocking(move || -> Result<Upload, IngestError> {
        let body = if gzip {
            Bytes::from(ingest::gunzip_bounded(&body, max_body)?)
        } else {
            body
        };
        let upload = ingest::parse_multipart(&body, &boundary)?;
        let dump = upload.dump.as_ref().ok_or(IngestError::NoMinidump)?;
        if !ingest::looks_like_minidump(dump) {
            return Err(IngestError::NotAMinidump);
        }
        if dump.len() as u64 > max_dump {
            return Err(IngestError::TooLarge);
        }
        Ok(upload)
    })
    .await?
    .map_err(refusal)?;
    let dump = dump.ok_or_else(|| refusal(IngestError::NoMinidump))?;
    if ignored > 0 {
        tracing::debug!(ignored, "annotations or attachments left out of a report");
    }

    // 3. The key may travel in the form when it was not in the URL or a header.
    let form_key = fields.remove("sid_key");
    if label.is_none() {
        label = Some(
            form_key
                .and_then(|key| state.label_for(&key))
                .ok_or_else(not_authorized)?,
        );
    }
    let label = label.unwrap_or_default();

    // 4. What identifies and groups the report.
    let digest_of = dump.clone();
    let sha256 = blocking(move || sha256_hex(&digest_of)).await?;
    let mut signature = signature::tier1(dump.clone()).await;
    // The tool reads the whole dump, a stranger's: it only gets one that passed the checks of
    // `prescan` (and so was read here).
    if signature.id != "unparsed"
        && let Some(tool) = &config.stackwalk
        && let Some(better) = signature::stackwalk(tool, state.store.tmp_dir(), &dump).await
    {
        signature = better;
    }
    let client_hash = fields
        .remove("guid")
        .filter(|guid| !guid.is_empty())
        .map(|guid| state.store.client_hash(&guid))
        .unwrap_or_default();
    let column = |name: &str| {
        fields
            .get(name)
            .map(|value| clip(value, COLUMN_MAX))
            .unwrap_or_default()
    };
    let mut report = NewReport {
        id: new_report_id(),
        received_at: i64::try_from(unix_now()).unwrap_or(i64::MAX),
        key_label: label,
        sha256,
        size: dump.len() as u64,
        product: column("prod"),
        version: column("ver").replace(',', ";"),
        platform: column("plat"),
        process_type: column("ptype"),
        channel: column("channel"),
        client_hash,
        signature: signature.id,
        signature_text: clip(&signature.text, 512),
        annotations: annotations_json(&fields),
    };

    // 5. Stored, if the dump and what goes with it still fit under the cap. (Uploads running at
    //    the same moment each pass this check, so the cap can be passed by what they bring.)
    if state.store.stored_bytes().saturating_add(report.charge()) > config.max_storage {
        return Err(storage_full());
    }
    //    A clash of two random ids is astronomically unlikely, but costs nothing to retry.
    for _ in 0..3 {
        match state.store.insert(report.clone(), dump.clone()).await {
            Ok(()) => {
                tracing::info!(
                    report = %report.id,
                    size = report.size,
                    signature = %report.signature,
                    "crash report stored"
                );
                return Ok(report.id);
            }
            Err(StoreError::Sqlite(rusqlite::Error::SqliteFailure(failure, _)))
                if failure.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                report.id = new_report_id();
            }
            Err(error) => {
                tracing::error!(%error, "cannot store a crash report");
                return Err(ApiError::internal());
            }
        }
    }
    Err(ApiError::internal())
}

/// Whether the body of a refused upload should be read and dropped before answering.
pub(super) fn should_drain(headers: &HeaderMap, max_body: u64) -> bool {
    let expects_continue = headers
        .get("expect")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.eq_ignore_ascii_case("100-continue"));
    let announced = headers
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok());
    !expects_continue && announced.is_none_or(|length| length <= max_body)
}

/// Runs CPU work off the async threads. A panic there is an internal error, not a dead server.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work).await.map_err(|error| {
        tracing::error!(%error, "an upload task failed");
        ApiError::internal()
    })
}
