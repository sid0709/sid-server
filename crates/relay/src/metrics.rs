//! Counters for the operator. Counts only: no destination, no address, no account is ever a
//! label or a value here.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

/// How a request ended, as far as the operator is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A tunnel (or a forwarded request) was set up.
    Ok,
    /// No valid credential.
    Auth,
    /// A destination or method that is not allowed.
    Forbidden,
    /// Not a request the relay understands.
    BadRequest,
    /// The destination could not be reached, or the relay failed.
    Error,
    /// A limit was reached.
    Limit,
}

impl Outcome {
    const ALL: [Self; 6] = [
        Self::Ok,
        Self::Auth,
        Self::Forbidden,
        Self::BadRequest,
        Self::Error,
        Self::Limit,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Auth => "auth",
            Self::Forbidden => "forbidden",
            Self::BadRequest => "bad_request",
            Self::Error => "error",
            Self::Limit => "limit",
        }
    }
}

/// Why a request was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Auth,
    WrongScope,
    Method,
    Syntax,
    Port,
    Name,
    Address,
    Denylist,
    AccountLimit,
    Capacity,
    DailyCap,
    HeadTooLarge,
    HeadTimeout,
    Unreachable,
    Upstream,
    /// An origin's answer to a plain request that the relay would not pass on.
    BadResponse,
    /// Too many connections that have not logged in yet from one source.
    SourceLimit,
}

impl Reason {
    const ALL: [Self; 17] = [
        Self::Auth,
        Self::WrongScope,
        Self::Method,
        Self::Syntax,
        Self::Port,
        Self::Name,
        Self::Address,
        Self::Denylist,
        Self::AccountLimit,
        Self::Capacity,
        Self::DailyCap,
        Self::HeadTooLarge,
        Self::HeadTimeout,
        Self::Unreachable,
        Self::Upstream,
        Self::BadResponse,
        Self::SourceLimit,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Auth => "auth",
            Self::WrongScope => "wrong_scope",
            Self::Method => "method",
            Self::Syntax => "syntax",
            Self::Port => "port",
            Self::Name => "name",
            Self::Address => "address",
            Self::Denylist => "denylist",
            Self::AccountLimit => "account_limit",
            Self::Capacity => "capacity",
            Self::DailyCap => "daily_cap",
            Self::HeadTooLarge => "head_too_large",
            Self::HeadTimeout => "head_timeout",
            Self::Unreachable => "unreachable",
            Self::Upstream => "upstream",
            Self::BadResponse => "bad_response",
            Self::SourceLimit => "source_limit",
        }
    }
}

/// Which way bytes went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// From the client toward the destination.
    Up,
    /// From the destination to the client.
    Down,
}

#[derive(Default)]
pub struct Metrics {
    active: AtomicI64,
    tunnels: [AtomicU64; 6],
    refused: [AtomicU64; 17],
    bytes_up: AtomicU64,
    bytes_down: AtomicU64,
    abuse_reports: AtomicU64,
}

impl Metrics {
    pub fn outcome(&self, outcome: Outcome) {
        self.tunnels[outcome as usize].fetch_add(1, Ordering::Relaxed);
    }

    pub fn refused(&self, reason: Reason) {
        self.refused[reason as usize].fetch_add(1, Ordering::Relaxed);
    }

    pub fn bytes(&self, direction: Direction, count: u64) {
        match direction {
            Direction::Up => self.bytes_up.fetch_add(count, Ordering::Relaxed),
            Direction::Down => self.bytes_down.fetch_add(count, Ordering::Relaxed),
        };
    }

    pub fn abuse_report(&self) {
        self.abuse_reports.fetch_add(1, Ordering::Relaxed);
    }

    /// Counts a tunnel as open until the returned guard is dropped.
    pub fn tunnel_open(self: &std::sync::Arc<Self>) -> ActiveGuard {
        self.active.fetch_add(1, Ordering::Relaxed);
        ActiveGuard(std::sync::Arc::clone(self))
    }

    pub fn active(&self) -> i64 {
        self.active.load(Ordering::Relaxed)
    }

    pub fn count(&self, outcome: Outcome) -> u64 {
        self.tunnels[outcome as usize].load(Ordering::Relaxed)
    }

    pub fn refusals(&self, reason: Reason) -> u64 {
        self.refused[reason as usize].load(Ordering::Relaxed)
    }

    pub fn total_bytes(&self, direction: Direction) -> u64 {
        match direction {
            Direction::Up => self.bytes_up.load(Ordering::Relaxed),
            Direction::Down => self.bytes_down.load(Ordering::Relaxed),
        }
    }

    /// The Prometheus text exposition.
    pub fn render(&self) -> String {
        let mut out = String::with_capacity(2048);
        let _ = writeln!(out, "# HELP sid_relay_tunnels_active Tunnels open now.");
        let _ = writeln!(out, "# TYPE sid_relay_tunnels_active gauge");
        let _ = writeln!(out, "sid_relay_tunnels_active {}", self.active());
        let _ = writeln!(
            out,
            "# HELP sid_relay_tunnels_total Requests by how they ended."
        );
        let _ = writeln!(out, "# TYPE sid_relay_tunnels_total counter");
        for outcome in Outcome::ALL {
            let _ = writeln!(
                out,
                "sid_relay_tunnels_total{{result=\"{}\"}} {}",
                outcome.label(),
                self.count(outcome)
            );
        }
        let _ = writeln!(
            out,
            "# HELP sid_relay_bytes_total Bytes carried, by direction."
        );
        let _ = writeln!(out, "# TYPE sid_relay_bytes_total counter");
        let _ = writeln!(
            out,
            "sid_relay_bytes_total{{direction=\"up\"}} {}",
            self.total_bytes(Direction::Up)
        );
        let _ = writeln!(
            out,
            "sid_relay_bytes_total{{direction=\"down\"}} {}",
            self.total_bytes(Direction::Down)
        );
        let _ = writeln!(
            out,
            "# HELP sid_relay_refused_total Requests refused, by reason."
        );
        let _ = writeln!(out, "# TYPE sid_relay_refused_total counter");
        for reason in Reason::ALL {
            let _ = writeln!(
                out,
                "sid_relay_refused_total{{reason=\"{}\"}} {}",
                reason.label(),
                self.refusals(reason)
            );
        }
        let _ = writeln!(
            out,
            "# HELP sid_relay_abuse_reports_total Abuse reports received."
        );
        let _ = writeln!(out, "# TYPE sid_relay_abuse_reports_total counter");
        let _ = writeln!(
            out,
            "sid_relay_abuse_reports_total {}",
            self.abuse_reports.load(Ordering::Relaxed)
        );
        let _ = writeln!(
            out,
            "# HELP sid_relay_build_info The version that is running."
        );
        let _ = writeln!(out, "# TYPE sid_relay_build_info gauge");
        let _ = writeln!(
            out,
            "sid_relay_build_info{{version=\"{}\"}} 1",
            env!("CARGO_PKG_VERSION")
        );
        out
    }
}

/// Keeps the gauge of open tunnels right.
pub struct ActiveGuard(std::sync::Arc<Metrics>);

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn every_kind_has_a_counter() {
        let metrics = Metrics::default();
        assert_eq!(Outcome::ALL.len(), metrics.tunnels.len());
        assert_eq!(Reason::ALL.len(), metrics.refused.len());
        for (index, outcome) in Outcome::ALL.iter().enumerate() {
            assert_eq!(*outcome as usize, index);
        }
        for (index, reason) in Reason::ALL.iter().enumerate() {
            assert_eq!(*reason as usize, index);
        }
    }

    #[test]
    fn counters_render_in_the_prometheus_text_format() {
        let metrics = Arc::new(Metrics::default());
        metrics.outcome(Outcome::Ok);
        metrics.outcome(Outcome::Ok);
        metrics.outcome(Outcome::Auth);
        metrics.refused(Reason::Port);
        metrics.bytes(Direction::Up, 10);
        metrics.bytes(Direction::Down, 25);
        metrics.abuse_report();
        let guard = metrics.tunnel_open();
        let text = metrics.render();
        assert!(text.contains("sid_relay_tunnels_active 1\n"), "{text}");
        assert!(text.contains("sid_relay_tunnels_total{result=\"ok\"} 2\n"));
        assert!(text.contains("sid_relay_tunnels_total{result=\"auth\"} 1\n"));
        assert!(text.contains("sid_relay_tunnels_total{result=\"limit\"} 0\n"));
        assert!(text.contains("sid_relay_bytes_total{direction=\"up\"} 10\n"));
        assert!(text.contains("sid_relay_bytes_total{direction=\"down\"} 25\n"));
        assert!(text.contains("sid_relay_refused_total{reason=\"port\"} 1\n"));
        assert!(text.contains("sid_relay_abuse_reports_total 1\n"));
        assert!(text.contains("sid_relay_build_info{version=\""));
        drop(guard);
        assert_eq!(metrics.active(), 0);
        // Every line is a comment or "name{labels} value".
        for line in metrics.render().lines() {
            assert!(
                line.starts_with('#')
                    || line
                        .rsplit_once(' ')
                        .is_some_and(|(_, value)| value.parse::<f64>().is_ok()),
                "{line}"
            );
        }
    }
}
