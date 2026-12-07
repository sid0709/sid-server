//! Reading the message after `DATA`.

use super::conn::{Conn, Stop};
use super::*;

pub(super) enum Data {
    Complete(Vec<u8>),
    TooBig,
}

/// Where the reader of `DATA` is in the line it is reading.
#[derive(Clone, Copy)]
enum Scan {
    Normal,
    Cr,
    LineStart,
    /// A dot at the start of a line.
    Stuffed,
    /// A dot and a CR at the start of a line: one LF from the end of the data.
    Ending,
}

/// Reads the message after `DATA` up to CRLF "." CRLF, removing the dot-stuffing.
pub(super) async fn read_data(conn: &mut Conn, config: &ServerConfig) -> Result<Data, Stop> {
    let deadline = Instant::now() + config.data_timeout;
    let max = usize::try_from(config.max_size).unwrap_or(usize::MAX);
    // A client that goes on far beyond the limit is cut off rather than read to the end.
    let hard_cap = max.saturating_mul(2).saturating_add(1 << 20);
    let mut out: Vec<u8> = Vec::new();
    let mut overflow = false;
    let mut seen = 0usize;
    let mut state = Scan::LineStart;
    loop {
        if !conn.buffered() {
            match timeout_at(deadline, conn.fill(config.idle_timeout)).await {
                Err(_) => return Err(Stop::Timeout),
                Ok(result) => result?,
            }
        }
        let chunk_len = conn.buf.len() - conn.start;
        let mut used = chunk_len;
        for (offset, byte) in conn.buf[conn.start..].iter().copied().enumerate() {
            let mut emit: [u8; 3] = [0; 3];
            let mut emitted = 0;
            let mut push = |bytes: &[u8]| {
                emit[emitted..emitted + bytes.len()].copy_from_slice(bytes);
                emitted += bytes.len();
            };
            let mut done = false;
            state = match (state, byte) {
                (Scan::Normal, b'\r') => {
                    push(b"\r");
                    Scan::Cr
                }
                (Scan::Normal, other) => {
                    push(&[other]);
                    Scan::Normal
                }
                (Scan::Cr, b'\n') => {
                    push(b"\n");
                    Scan::LineStart
                }
                (Scan::Cr, b'\r') => {
                    push(b"\r");
                    Scan::Cr
                }
                (Scan::Cr, other) => {
                    push(&[other]);
                    Scan::Normal
                }
                (Scan::LineStart, b'.') => Scan::Stuffed,
                (Scan::LineStart, b'\r') => {
                    push(b"\r");
                    Scan::Cr
                }
                (Scan::LineStart, other) => {
                    push(&[other]);
                    Scan::Normal
                }
                (Scan::Stuffed, b'\r') => Scan::Ending,
                (Scan::Stuffed, b'.') => {
                    push(b".");
                    Scan::Normal
                }
                (Scan::Stuffed, other) => {
                    push(&[b'.', other]);
                    Scan::Normal
                }
                (Scan::Ending, b'\n') => {
                    done = true;
                    Scan::LineStart
                }
                (Scan::Ending, b'\r') => {
                    push(b".\r");
                    Scan::Cr
                }
                (Scan::Ending, other) => {
                    push(&[b'.', b'\r', other]);
                    Scan::Normal
                }
            };
            seen += emitted;
            if overflow || seen > max {
                overflow = true;
                out = Vec::new();
            } else {
                out.extend_from_slice(&emit[..emitted]);
            }
            if done {
                used = offset + 1;
                conn.start += used;
                return Ok(if overflow {
                    Data::TooBig
                } else {
                    Data::Complete(out)
                });
            }
            if seen > hard_cap {
                return Err(Stop::TooLong);
            }
        }
        conn.start += used;
    }
}
