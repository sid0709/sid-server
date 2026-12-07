//! A started service: on an ephemeral port, in a temporary data directory, and how it is stopped.

use super::*;

pub struct TestApp {
    pub addr: SocketAddr,
    pub dir: tempfile::TempDir,
    pub shutdown: Shutdown,
    handle: JoinHandle<Result<(), sid_crash::RunError>>,
}

impl TestApp {
    pub fn data_dir(&self) -> &std::path::Path {
        self.dir.path()
    }

    /// Stops the service and waits for it.
    pub async fn stop(self) -> tempfile::TempDir {
        self.shutdown.trigger();
        tokio::time::timeout(Duration::from_secs(10), self.handle)
            .await
            .expect("the service stops")
            .expect("the service task")
            .expect("the service ends well");
        self.dir
    }
}

pub fn base_config(dir: &std::path::Path) -> Config {
    let mut config = Config::new(
        dir.to_path_buf(),
        vec![
            IngestKey::new("macos", KEY).unwrap(),
            IngestKey::new("windows", WINDOWS_KEY).unwrap(),
        ],
    );
    config.admin_token = Some(ADMIN.to_owned());
    // Generous unless a test is about limits.
    config.rate_per_ip = 1000;
    config.rate_global = 100_000;
    config
}

pub async fn start() -> TestApp {
    start_with(|_| {}).await
}

pub async fn start_with(tweak: impl FnOnce(&mut Config)) -> TestApp {
    let dir = tempfile::tempdir().unwrap();
    start_in(dir, tweak).await
}

pub async fn start_in(dir: tempfile::TempDir, tweak: impl FnOnce(&mut Config)) -> TestApp {
    let mut config = base_config(dir.path());
    tweak(&mut config);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let shutdown = Shutdown::new();
    let handle = tokio::spawn(sid_crash::run(config, listener, shutdown.clone()));
    TestApp {
        addr,
        dir,
        shutdown,
        handle,
    }
}
