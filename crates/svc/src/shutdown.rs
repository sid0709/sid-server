//! One switch for "stop now", flipped by SIGINT or SIGTERM (or by a test).

use std::sync::Arc;

use tokio::sync::watch;

/// A cloneable stop signal. Every clone sees the same switch.
#[derive(Clone)]
pub struct Shutdown {
    tx: Arc<watch::Sender<bool>>,
}

impl Default for Shutdown {
    fn default() -> Self {
        Self::new()
    }
}

impl Shutdown {
    pub fn new() -> Self {
        Self {
            tx: Arc::new(watch::channel(false).0),
        }
    }

    /// Stops everything that waits on this signal. Calling it twice does nothing more.
    pub fn trigger(&self) {
        self.tx.send_replace(true);
    }

    pub fn is_triggered(&self) -> bool {
        *self.tx.borrow()
    }

    /// Resolves once the signal has been triggered (at once if it already was).
    pub async fn wait(&self) {
        let mut rx = self.tx.subscribe();
        while !*rx.borrow_and_update() {
            if rx.changed().await.is_err() {
                return;
            }
        }
    }

    /// Triggers this signal when the process gets SIGINT (Ctrl-C) or SIGTERM (what a container
    /// runtime sends). Must be called inside a Tokio runtime.
    pub fn spawn_signal_listener(&self) {
        let this = self.clone();
        tokio::spawn(async move {
            wait_for_signal().await;
            tracing::info!("stop requested, finishing what is running");
            this.trigger();
        });
    }
}

#[cfg(unix)]
async fn wait_for_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let (Ok(mut term), Ok(mut int)) = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
    ) else {
        // No signal handlers: wait forever, the process can still be killed.
        std::future::pending::<()>().await;
        return;
    };
    tokio::select! {
        _ = term.recv() => {}
        _ = int.recv() => {}
    }
}

#[cfg(not(unix))]
async fn wait_for_signal() {
    let _ = tokio::signal::ctrl_c().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn waiters_wake_on_trigger_and_later_waiters_return_at_once() {
        let stop = Shutdown::new();
        let waiter = {
            let stop = stop.clone();
            tokio::spawn(async move { stop.wait().await })
        };
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(!waiter.is_finished());
        assert!(!stop.is_triggered());
        stop.trigger();
        tokio::time::timeout(Duration::from_secs(2), waiter)
            .await
            .expect("woke up")
            .unwrap();
        tokio::time::timeout(Duration::from_secs(2), stop.wait())
            .await
            .expect("already triggered");
        assert!(stop.is_triggered());
    }
}
