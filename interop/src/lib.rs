//! A real `sid-server` in this process, for tests that drive it with the real client library.

use std::sync::{Arc, mpsc};

use account::AccountConfig;
use sid_server::{
    AppState, Config, RunningServer, build_state_with, error::ApiResult, mail::MemoryMailer,
    push::NoPush, rusqlite::Connection,
};

pub struct TestServer {
    pub url: String,
    pub state: AppState,
    pub mailer: Arc<MemoryMailer>,
    runtime: tokio::runtime::Handle,
    stop: Option<mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl TestServer {
    pub fn start() -> Self {
        Self::with(|_| {})
    }

    /// Starts a service on a free port with a fresh in-memory database. `adjust` changes the configuration first.
    pub fn with(adjust: impl FnOnce(&mut Config) + Send + 'static) -> Self {
        let (ready_tx, ready_rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let thread = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .expect("a runtime can be built");
            let handle = runtime.handle().clone();
            runtime.block_on(async move {
                let mut config = Config::for_tests();
                // The cheapest key derivation the protocol allows, so that tests stay quick.
                config.kdf = (19_456, 2, 1);
                adjust(&mut config);
                let mailer = Arc::new(MemoryMailer::default());
                let state = build_state_with(config, mailer.clone(), Arc::new(NoPush))
                    .expect("the state builds");
                let server = RunningServer::start(state.clone())
                    .await
                    .expect("the server starts");
                ready_tx
                    .send((server.base_url.clone(), state, mailer, handle))
                    .expect("the test is waiting");
                let _ = tokio::task::spawn_blocking(move || stop_rx.recv()).await;
                server.stop().await;
            });
        });
        let (url, state, mailer, runtime) =
            ready_rx.recv().expect("the server reports its address");
        Self {
            url,
            state,
            mailer,
            runtime,
            stop: Some(stop_tx),
            thread: Some(thread),
        }
    }

    /// Runs SQL against the service's database: what a malicious operator could do.
    pub fn sql<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Connection) -> T + Send + 'static,
    ) -> T {
        let state = self.state.clone();
        self.runtime
            .block_on(async move { state.db.run(move |conn| ApiResult::Ok(work(conn))).await })
            .expect("the database answers")
    }

    /// One pass of the service's housekeeping (old tombstones, expired messages, spent tokens).
    pub fn run_maintenance(&self) -> sid_server::maintenance::Removed {
        let state = self.state.clone();
        self.runtime
            .block_on(async move { sid_server::maintenance::run_once(&state).await })
            .expect("maintenance runs")
    }

    /// Moves the service's clock (and that of every client made with [`TestServer::config`]).
    pub fn advance(&self, seconds: i64) {
        self.state.clock.advance(seconds);
    }

    /// A client configuration for a device called `name`; its clock follows the server's.
    pub fn config(&self, name: &str) -> AccountConfig {
        let mut config = AccountConfig::new(self.url.clone(), name, "macos");
        let clock = self.state.clock.clone();
        config.clock = Some(Arc::new(move || clock.now()));
        config
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
