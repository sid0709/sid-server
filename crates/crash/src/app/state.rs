//! The shared state: the counters, the limiters, the uploads running per client and the ingest keys.

use super::*;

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
pub(super) struct Inflight {
    pub(super) max: u32,
    pub(super) table: Mutex<HashMap<u64, u32>>,
}

/// A running upload of one client; ends when dropped.
pub(super) struct InflightGuard {
    owner: Arc<Inflight>,
    client: u64,
}

impl Inflight {
    pub(super) fn enter(self: &Arc<Self>, client: u64) -> Option<InflightGuard> {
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
    pub(super) per_ip: RateLimiter<u64>,
    pub(super) global: RateLimiter<()>,
    pub(crate) admin_failures: RateLimiter<u64>,
    pub(super) uploads: Semaphore,
    pub(super) inflight: Arc<Inflight>,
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
    pub(super) fn label_for(&self, presented: &str) -> Option<String> {
        let mut found = None;
        for key in &self.config.ingest_keys {
            if ct_eq(key.key().as_bytes(), presented.as_bytes()) && found.is_none() {
                found = Some(key.label.clone());
            }
        }
        found
    }
}
