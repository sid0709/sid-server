//! Reading the body of a request: bounded in size and in time, and the gzip unpacking after it.

use std::io::Read as _;
use std::time::Duration;

use axum::body::{Body, Bytes};
use http_body_util::BodyExt as _;

use super::*;

/// How much of a body is read, and how fast it has to arrive.
#[derive(Clone, Copy, Debug)]
pub struct BodyLimits {
    /// At most this many bytes.
    pub limit: usize,
    /// What the client announced (it only sizes the buffer).
    pub expected: Option<usize>,
    /// No pause longer than this between two pieces.
    pub idle: Duration,
    /// All of it within this time, however steadily it comes.
    pub total: Duration,
    /// After `grace`, at least this many bytes per second on average (0: no such rule).
    pub min_rate: u64,
    pub grace: Duration,
}

impl BodyLimits {
    /// Whether, `elapsed` after the start with `received` bytes in, the body is arriving too
    /// slowly: it has been going for longer than the grace and has less than `min_rate` bytes for
    /// every second beyond it.
    pub(super) fn too_slow(&self, elapsed: Duration, received: usize) -> bool {
        self.min_rate > 0
            && elapsed > self.grace
            && (received as u128) * 1000
                < u128::from(self.min_rate) * (elapsed - self.grace).as_millis()
    }
}

/// How often a body that has gone quiet is looked at again.
const TICK: Duration = Duration::from_millis(250);

/// Reads the body of a request within `limits`. A client that sends one byte now and then (each
/// within the idle time) is cut by the total time and by the minimum rate: a place for an upload
/// is not for it to hold.
pub async fn read_body(mut body: Body, limits: &BodyLimits) -> Result<Bytes, IngestError> {
    let started = tokio::time::Instant::now();
    let deadline = started + limits.total;
    let mut last_piece = started;
    let mut data: Vec<u8> = Vec::with_capacity(limits.expected.unwrap_or(0).min(limits.limit));
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline
            || now.duration_since(last_piece) >= limits.idle
            || limits.too_slow(now.duration_since(started), data.len())
        {
            return Err(IngestError::Timeout);
        }
        let wake = (now + TICK).min(deadline).min(last_piece + limits.idle);
        let frame = match tokio::time::timeout_at(wake, body.frame()).await {
            Err(_) => continue,
            Ok(None) => break,
            Ok(Some(Err(_))) => return Err(IngestError::BadBody),
            Ok(Some(Ok(frame))) => frame,
        };
        last_piece = tokio::time::Instant::now();
        if let Ok(chunk) = frame.into_data() {
            if data.len() + chunk.len() > limits.limit {
                return Err(IngestError::TooLarge);
            }
            data.extend_from_slice(&chunk);
        }
    }
    Ok(Bytes::from(data))
}

/// Reads and drops what is left of a body, within the same kinds of limits as [`read_body`].
/// Nothing is kept, and what goes wrong is of no interest: the answer has been decided.
pub async fn drain(mut body: Body, limit: usize, idle: Duration, total: Duration) {
    let deadline = tokio::time::Instant::now() + total;
    let mut seen = 0usize;
    loop {
        let wait = idle.min(deadline.saturating_duration_since(tokio::time::Instant::now()));
        match tokio::time::timeout(wait, body.frame()).await {
            Ok(Some(Ok(frame))) => {
                seen = seen.saturating_add(frame.data_ref().map_or(0, Bytes::len));
                if seen > limit {
                    return;
                }
            }
            _ => return,
        }
    }
}

/// Unpacks gzip data, producing at most `limit` bytes: a small file that expands to gigabytes is
/// stopped after `limit + 1` bytes of output.
pub fn gunzip_bounded(compressed: &[u8], limit: usize) -> Result<Vec<u8>, IngestError> {
    let mut decoder = flate2::read::GzDecoder::new(compressed).take(limit as u64 + 1);
    let mut data = Vec::new();
    decoder
        .read_to_end(&mut data)
        .map_err(|_| IngestError::BadEncoding)?;
    if data.len() > limit {
        return Err(IngestError::TooLarge);
    }
    Ok(data)
}
