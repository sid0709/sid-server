//! The service: shared state, the upload handler, the router and the background upkeep.

use std::{
    collections::{BTreeMap, HashMap},
    io,
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use axum::{
    Router,
    body::{Body, Bytes},
    extract::{ConnectInfo, State},
    http::{
        HeaderMap, StatusCode, Uri,
        header::{CONTENT_LENGTH, CONTENT_TYPE, WWW_AUTHENTICATE},
    },
    response::{IntoResponse, Response},
    routing::{get, post},
};
use sid_svc::{
    http::ApiError,
    ip::{AddressKeys, client_ip},
    ratelimit::RateLimiter,
    rusqlite,
    secret::ct_eq,
    shutdown::Shutdown,
    time::unix_now,
};
use tokio::{net::TcpListener, sync::Semaphore};

use crate::{
    admin,
    config::Config,
    ingest::{self, BodyLimits, IngestError, Upload},
    signature,
    store::{NewReport, Store, StoreError, new_report_id, sha256_hex},
};

/// The longest value kept in a column of the reports table.
const COLUMN_MAX: usize = 128;
/// The annotations of one report take at most this much JSON, measured as stored.
pub const ANNOTATIONS_MAX: usize = 16 * 1024;
/// How often the limiters are swept and how often the retention sweep runs.
/// A refused upload's body is read and dropped for at most this long (idle, in all).
const DRAIN_IDLE: Duration = Duration::from_secs(5);
const DRAIN_TOTAL: Duration = Duration::from_secs(60);
const UPKEEP_EVERY: Duration = Duration::from_secs(600);
const RETENTION_EVERY: Duration = Duration::from_secs(3600);

/// What happened to uploads since the start, for the admin's `stats` and the log.
#[derive(Debug, Default)]
pub struct Stats {
    pub accepted: AtomicU64,
    pub refused_rate: AtomicU64,
    pub refused_key: AtomicU64,
    pub refused_invalid: AtomicU64,
    pub refused_storage: AtomicU64,
    pub refused_busy: AtomicU64,
}

/// How many uploads each client has running right now.
struct Inflight {
    max: u32,
    table: Mutex<HashMap<u64, u32>>,
}

/// A running upload of one client; ends when dropped.
struct InflightGuard {
    owner: Arc<Inflight>,
    client: u64,
}

impl Inflight {
    fn enter(self: &Arc<Self>, client: u64) -> Option<InflightGuard> {
        let mut table = self.table.lock().unwrap_or_else(|error| error.into_inner());
        let count = table.entry(client).or_insert(0);
        if *count >= self.max {
            return None;
        }
        *count += 1;
        Some(InflightGuard {
            owner: Arc::clone(self),
            client,
        })
    }
}

impl Drop for InflightGuard {
    fn drop(&mut self) {
        let mut table = self
            .owner
            .table
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(count) = table.get_mut(&self.client) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                table.remove(&self.client);
            }
        }
    }
}

pub struct AppState {
    pub config: Config,
    pub store: Store,
    pub stats: Stats,
    ip_keys: AddressKeys,
    per_ip: RateLimiter<u64>,
    global: RateLimiter<()>,
    pub(crate) admin_failures: RateLimiter<u64>,
    uploads: Semaphore,
    inflight: Arc<Inflight>,
}

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("cannot open the data directory: {0}")]
    Store(#[from] StoreError),
    #[error("the server stopped: {0}")]
    Serve(#[from] io::Error),
}

impl AppState {
    pub fn new(config: Config) -> Result<Arc<Self>, StoreError> {
        let store = Store::open(&config.data_dir)?;
        Ok(Arc::new(Self {
            per_ip: RateLimiter::new(config.rate_per_ip, config.rate_window),
            global: RateLimiter::new(config.rate_global, config.rate_window),
            admin_failures: RateLimiter::new(20, Duration::from_secs(900)),
            uploads: Semaphore::new(config.max_concurrent_uploads),
            inflight: Arc::new(Inflight {
                max: config.max_uploads_per_client,
                table: Mutex::new(HashMap::new()),
            }),
            ip_keys: AddressKeys::new(),
            stats: Stats::default(),
            store,
            config,
        }))
    }

    /// The limiter key of a request's client: a keyed hash, never the address itself.
    pub(crate) fn client_key(&self, peer: SocketAddr, headers: &HeaderMap) -> u64 {
        // Every `X-Forwarded-For` line, in order: a proxy appends to the last one.
        let lines: Vec<&str> = headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|value| value.to_str().ok())
            .collect();
        let forwarded = (!lines.is_empty()).then(|| lines.join(","));
        self.ip_keys.key(client_ip(
            peer.ip(),
            forwarded.as_deref(),
            self.config.trust_proxy_hops,
        ))
    }

    /// The label of the ingest key `presented`, comparing against every key in constant time.
    fn label_for(&self, presented: &str) -> Option<String> {
        let mut found = None;
        for key in &self.config.ingest_keys {
            if ct_eq(key.key().as_bytes(), presented.as_bytes()) && found.is_none() {
                found = Some(key.label.clone());
            }
        }
        found
    }
}

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", post(submit))
        .route("/submit", post(submit))
        .route("/submit/", post(submit))
        .route("/healthz", get(|| async { "ok" }))
        .merge(admin::router(Arc::clone(&state)))
        .with_state(state)
}

/// Runs the service on `listener` until `shutdown` fires.
pub async fn run(
    config: Config,
    listener: TcpListener,
    shutdown: Shutdown,
) -> Result<(), RunError> {
    let state = AppState::new(config)?;
    tracing::info!(
        keys = state.config.ingest_keys.len(),
        admin = state.config.admin_token.is_some(),
        stackwalk = state.config.stackwalk.is_some(),
        "crash-report service starting"
    );
    let upkeep = tokio::spawn(upkeep(Arc::clone(&state), shutdown.clone()));
    let grace = state.config.shutdown_grace;
    let served = {
        let serving = sid_svc::http::serve(listener, router(state), shutdown.clone());
        tokio::pin!(serving);
        tokio::select! {
            result = &mut serving => result,
            // A stop was asked for and some upload is still going: wait a while, then leave.
            () = async {
                shutdown.wait().await;
                tokio::time::sleep(grace).await;
            } => {
                tracing::warn!("uploads still running at the end of the grace period were dropped");
                Ok(())
            }
        }
    };
    shutdown.trigger();
    let _ = upkeep.await;
    served.map_err(RunError::Serve)
}

/// Retention at the start and every hour; the limiters' tables swept every ten minutes.
async fn upkeep(state: Arc<AppState>, shutdown: Shutdown) {
    let mut last_retention: Option<tokio::time::Instant> = None;
    loop {
        if last_retention.is_none_or(|at| at.elapsed() >= RETENTION_EVERY) {
            last_retention = Some(tokio::time::Instant::now());
            match state
                .store
                .sweep(
                    state.config.retention,
                    i64::try_from(unix_now()).unwrap_or(i64::MAX),
                )
                .await
            {
                Ok(swept) => tracing::info!(
                    reports = swept.reports_removed,
                    files = swept.files_removed,
                    orphans = swept.orphans_removed,
                    temp = swept.temp_removed,
                    freed = swept.bytes_freed,
                    stored = state.store.stored_bytes(),
                    accepted = state.stats.accepted.load(Ordering::Relaxed),
                    refused_storage = state.stats.refused_storage.load(Ordering::Relaxed),
                    "retention sweep"
                ),
                Err(error) => tracing::warn!(%error, "retention sweep failed"),
            }
        }
        state.per_ip.sweep();
        state.global.sweep();
        state.admin_failures.sweep();
        tokio::select! {
            () = tokio::time::sleep(UPKEEP_EVERY) => {}
            () = shutdown.wait() => return,
        }
    }
}

async fn submit(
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
fn should_drain(headers: &HeaderMap, max_body: u64) -> bool {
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

fn not_authorized() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        "unauthorized",
        "A valid ingest key is required.",
    )
}

fn not_multipart() -> ApiError {
    ApiError::new(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "unsupported_media_type",
        "Send multipart/form-data with a boundary.",
    )
}

fn storage_full() -> ApiError {
    ApiError {
        retry_after: Some(3600),
        ..ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "storage_full",
            "The server has no room for more reports at the moment.",
        )
    }
}

fn reports_full() -> ApiError {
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
fn refusal(error: IngestError) -> ApiError {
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

/// The value of `name` in a query string, with `%XX` escapes decoded.
fn query_value(query: Option<&str>, name: &str) -> Option<String> {
    query?
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .and_then(|(_, value)| percent_decode(value))
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let digits = text.get(at + 1..at + 3)?;
            decoded.push(u8::from_str_radix(digits, 16).ok()?);
            at += 3;
        } else {
            decoded.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

/// `text` cut to at most `max` characters.
fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// The annotations as a JSON object of at most [`ANNOTATIONS_MAX`] bytes *as written* (a control
/// character costs six bytes there, not one). An annotation that does not fit is left out and the
/// next, smaller one still gets its chance.
fn annotations_json(fields: &BTreeMap<String, String>) -> String {
    let mut kept = serde_json::Map::new();
    // `{}`, then for each pair `"name":"value"` and a comma between pairs.
    let mut size = 2;
    for (name, value) in fields {
        let pair = json_len(name) + 1 + json_len(value);
        let comma = usize::from(!kept.is_empty());
        if size + comma + pair > ANNOTATIONS_MAX {
            continue;
        }
        size += comma + pair;
        kept.insert(name.clone(), serde_json::Value::String(value.clone()));
    }
    serde_json::Value::Object(kept).to_string()
}

/// The length of `text` as a JSON string, quotes and escapes included.
fn json_len(text: &str) -> usize {
    serde_json::to_string(text).map_or(usize::MAX / 4, |json| json.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_values_are_found_and_decoded() {
        assert_eq!(query_value(Some("key=abc"), "key").as_deref(), Some("abc"));
        assert_eq!(
            query_value(Some("a=1&key=x%7Ey&b=2"), "key").as_deref(),
            Some("x~y")
        );
        assert_eq!(query_value(Some("a=1"), "key"), None);
        assert_eq!(query_value(None, "key"), None);
        assert_eq!(query_value(Some("key=%zz"), "key"), None);
        assert_eq!(query_value(Some("key=%4"), "key"), None);
        assert_eq!(query_value(Some("key"), "key"), None);
        assert_eq!(
            query_value(Some("keyx=1&key=2"), "key").as_deref(),
            Some("2")
        );
    }

    #[test]
    fn columns_and_annotations_are_bounded() {
        assert_eq!(clip("abcdef", 3), "abc");
        assert_eq!(clip("häß", 2), "hä");
        let fields: BTreeMap<String, String> = (0..100)
            .map(|n| (format!("k{n:03}"), "v".repeat(4096)))
            .collect();
        let json = annotations_json(&fields);
        assert!(json.len() <= ANNOTATIONS_MAX, "{}", json.len());
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        let count = parsed.as_object().unwrap().len();
        assert_eq!(count, 3, "three values of 4 KiB fit in 16 KiB");
        assert_eq!(annotations_json(&BTreeMap::new()), "{}");
    }

    #[test]
    fn the_annotation_budget_is_measured_on_the_json_as_stored() {
        // A control character is one byte in the form and six in JSON (`\u0001`).
        let escaped: BTreeMap<String, String> = [
            ("a_big".to_owned(), "\u{1}".repeat(4096)),
            ("b_big".to_owned(), "\u{1}".repeat(4096)),
            ("z_small".to_owned(), "ok".to_owned()),
        ]
        .into_iter()
        .collect();
        let json = annotations_json(&escaped);
        assert!(json.len() <= ANNOTATIONS_MAX, "{}", json.len());
        // The two that cannot fit (24 KiB each as written) are left out; the small one is kept.
        assert_eq!(json, r#"{"z_small":"ok"}"#);

        // Quotes, backslashes and non-ASCII cost what they cost in JSON.
        let mixed: BTreeMap<String, String> = (0..40)
            .map(|n| {
                (
                    format!("k{n:02}"),
                    format!(
                        "\"quoted\" \\ back\u{7f}\u{1}\n h\u{e9}llo \u{2713} {}",
                        "y".repeat(200)
                    ),
                )
            })
            .collect();
        let json = annotations_json(&mixed);
        assert!(json.len() <= ANNOTATIONS_MAX, "{}", json.len());
        let kept: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(kept.as_object().unwrap().len() >= 30);

        // What fits is kept whole and in the order of the names, exactly as JSON writes it.
        let few: BTreeMap<String, String> = [("a", "1"), ("b", "two \"2\"")]
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect();
        assert_eq!(annotations_json(&few), serde_json::to_string(&few).unwrap());
    }

    #[test]
    fn a_client_has_only_so_many_uploads_running_and_a_finished_one_makes_room() {
        let inflight = Arc::new(Inflight {
            max: 2,
            table: Mutex::new(HashMap::new()),
        });
        let first = inflight.enter(7).unwrap();
        let second = inflight.enter(7).unwrap();
        assert!(inflight.enter(7).is_none());
        assert!(
            inflight.enter(8).is_some(),
            "another client has its own share"
        );
        drop(first);
        let third = inflight.enter(7).unwrap();
        assert!(inflight.enter(7).is_none());
        drop((second, third));
        assert!(
            inflight.table.lock().unwrap().is_empty(),
            "no entry is kept for a client with nothing running"
        );
    }

    #[test]
    fn a_refused_body_is_only_read_when_that_helps_the_client() {
        let max = 1000;
        let with = |pairs: &[(&str, &str)]| {
            let mut headers = HeaderMap::new();
            for (name, value) in pairs {
                headers.insert(
                    axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                    axum::http::HeaderValue::from_str(value).unwrap(),
                );
            }
            headers
        };
        assert!(should_drain(&with(&[("content-length", "500")]), max));
        assert!(
            should_drain(&with(&[]), max),
            "no length announced: chunked"
        );
        assert!(!should_drain(&with(&[("content-length", "1001")]), max));
        assert!(!should_drain(
            &with(&[("content-length", "500"), ("expect", "100-continue")]),
            max
        ));
    }

    #[test]
    fn refusals_map_to_the_documented_statuses() {
        let status = |error: IngestError| refusal(error).status.as_u16();
        assert_eq!(status(IngestError::TooLarge), 413);
        assert_eq!(status(IngestError::Timeout), 408);
        assert_eq!(status(IngestError::BadBody), 400);
        assert_eq!(status(IngestError::BadEncoding), 400);
        assert_eq!(status(IngestError::BadMultipart("x")), 400);
        assert_eq!(status(IngestError::NoMinidump), 400);
        assert_eq!(status(IngestError::NotAMinidump), 400);
        assert_eq!(not_multipart().status.as_u16(), 415);
        assert_eq!(storage_full().retry_after, Some(3600));
    }
}
