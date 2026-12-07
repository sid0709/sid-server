use super::*;

fn config() -> LimitConfig {
    LimitConfig {
        max_per_account: 2,
        max_total: 3,
        rate_bps: 1000,
        daily_bytes: 5000,
        daily_window: Duration::from_secs(100),
        max_preauth: 4,
        max_preauth_per_address: 2,
    }
}

fn account(name: &str) -> Principal {
    Principal::Account(name.into())
}

#[test]
fn the_bucket_lets_a_second_through_then_makes_callers_wait() {
    let start = Instant::now();
    let mut bucket = Bucket::new(1000, start);
    assert_eq!(bucket.reserve(600, start), Duration::ZERO);
    assert_eq!(bucket.reserve(400, start), Duration::ZERO);
    // The bucket is empty: the next 500 bytes wait half a second, the 500 after that a second.
    assert_eq!(bucket.reserve(500, start), Duration::from_millis(500));
    assert_eq!(bucket.reserve(500, start), Duration::from_millis(1000));
    // Time pays the debt back; it never saves more than a second's worth.
    let later = start + Duration::from_secs(10);
    assert_eq!(bucket.reserve(1000, later), Duration::ZERO);
    assert_eq!(bucket.reserve(1, later), Duration::from_millis(1));
    let mut free = Bucket::new(0, start);
    assert_eq!(free.reserve(u64::MAX, start), Duration::ZERO);
}

#[test]
fn the_daily_amount_counts_from_the_first_byte_and_starts_over() {
    let window = Duration::from_secs(100);
    let start = Instant::now();
    let mut daily = Daily::default();
    assert!(!daily.add(3000, 5000, start, window));
    assert!(!daily.add(2000, 5000, start + Duration::from_secs(10), window));
    assert!(daily.exhausted(5000, start + Duration::from_secs(20), window));
    assert!(daily.add(1, 5000, start + Duration::from_secs(20), window));
    assert_eq!(
        daily.resets_in(start + Duration::from_secs(40), window),
        Duration::from_secs(60)
    );
    // The window is over: a new day.
    let next = start + Duration::from_secs(101);
    assert!(!daily.exhausted(5000, next, window));
    assert!(!daily.add(10, 5000, next, window));
    // No cap at all.
    let mut open = Daily::default();
    assert!(!open.add(u64::MAX, 0, start, window));
}

#[test]
fn tunnels_per_account_are_limited_and_given_back() {
    let limits = Limits::new(config());
    let now = Instant::now();
    let first = limits.open_tunnel(&account("a"), now).unwrap();
    let _second = limits.open_tunnel(&account("a"), now).unwrap();
    assert_eq!(
        limits.open_tunnel(&account("a"), now).err(),
        Some(LimitRefusal::AccountConcurrency)
    );
    // Another account has its own.
    let _other = limits.open_tunnel(&account("b"), now).unwrap();
    drop(first);
    let _again = limits.open_tunnel(&account("a"), now).unwrap();
    assert_eq!(limits.accounts(), 2);
}

#[test]
fn tunnels_are_limited_in_total_and_given_back() {
    let limits = Limits::new(config());
    let now = Instant::now();
    let a = limits.open_tunnel(&account("a"), now).unwrap();
    let _b = limits.open_tunnel(&account("a"), now).unwrap();
    let _c = limits.open_tunnel(&account("b"), now).unwrap();
    assert_eq!(
        limits.open_tunnel(&account("c"), now).err(),
        Some(LimitRefusal::Capacity)
    );
    assert_eq!(limits.tunnels(), 3);
    drop(a);
    assert_eq!(limits.tunnels(), 2);
    assert!(limits.open_tunnel(&account("c"), now).is_ok());
}

#[test]
fn connections_that_have_not_logged_in_have_their_own_budget_in_total_and_per_source() {
    let limits = Limits::new(config());
    let now = Instant::now();
    // They do not use up the tunnels' places, nor the other way round.
    let _tunnels: Vec<_> = (0..3)
        .map(|n| limits.open_tunnel(&account(&format!("t{n}")), now).unwrap())
        .collect();
    let first = limits.try_preauth(1).unwrap();
    let _second = limits.try_preauth(1).unwrap();
    // The source has its two.
    assert_eq!(limits.try_preauth(1).err(), Some(PreauthRefusal::Source));
    let _other = limits.try_preauth(2).unwrap();
    let _another = limits.try_preauth(3).unwrap();
    // Four in all is the budget.
    assert_eq!(limits.try_preauth(4).err(), Some(PreauthRefusal::Busy));
    assert_eq!(limits.preauth_open(), 4);
    assert_eq!(limits.preauth_sources(), 3);
    // A refusal takes nothing; giving one back opens a place for that source again.
    drop(first);
    assert_eq!(limits.preauth_open(), 3);
    assert!(limits.try_preauth(1).is_ok());
}

#[test]
fn no_trace_of_a_source_is_left_when_its_connections_are_gone() {
    let limits = Limits::new(config());
    let permits: Vec<_> = (0..4u64)
        .map(|source| limits.try_preauth(source).unwrap())
        .collect();
    assert_eq!(limits.preauth_sources(), 4);
    drop(permits);
    assert_eq!(limits.preauth_sources(), 0);
    assert_eq!(limits.preauth_open(), 0);
}

#[test]
fn a_tunnel_is_charged_for_its_bytes_and_stopped_at_the_daily_cap() {
    let limits = Limits::new(config());
    let now = Instant::now();
    let guard = limits.open_tunnel(&account("a"), now).unwrap();
    assert_eq!(guard.charge(1000, now), Charge::Wait(Duration::ZERO));
    assert_eq!(
        guard.charge(1000, now),
        Charge::Wait(Duration::from_secs(1))
    );
    assert_eq!(
        guard.charge(3000, now),
        Charge::Wait(Duration::from_secs(4))
    );
    assert_eq!(guard.charge(1, now), Charge::DailyCapReached);
    // No new tunnel for the account until the day is over, and the answer says when.
    match limits.open_tunnel(&account("a"), now + Duration::from_secs(40)) {
        Err(LimitRefusal::DailyCap { retry_after }) => assert_eq!(retry_after, 60),
        other => panic!("{:?}", other.err()),
    }
    assert!(
        limits
            .open_tunnel(&account("a"), now + Duration::from_secs(101))
            .is_ok()
    );
    // Another account is not affected.
    assert!(limits.open_tunnel(&account("b"), now).is_ok());
}

#[test]
fn peers_have_no_per_account_limit_but_the_total() {
    let limits = Limits::new(config());
    let now = Instant::now();
    let guards: Vec<_> = (0..3)
        .map(|_| limits.open_tunnel(&Principal::Peer, now).unwrap())
        .collect();
    assert_eq!(
        guards[0].charge(10_000_000, now),
        Charge::Wait(Duration::ZERO)
    );
    assert_eq!(
        limits.open_tunnel(&Principal::Peer, now).err(),
        Some(LimitRefusal::Capacity)
    );
}

#[test]
fn idle_accounts_are_swept_when_their_day_is_over() {
    let limits = Limits::new(config());
    let now = Instant::now();
    let busy = limits.open_tunnel(&account("busy"), now).unwrap();
    let idle = limits.open_tunnel(&account("idle"), now).unwrap();
    assert_eq!(idle.charge(10, now), Charge::Wait(Duration::ZERO));
    drop(idle);
    limits.sweep(now + Duration::from_secs(50));
    assert_eq!(limits.accounts(), 2);
    limits.sweep(now + Duration::from_secs(150));
    // The idle one is gone; the one with a tunnel open stays.
    assert_eq!(limits.accounts(), 1);
    drop(busy);
}
