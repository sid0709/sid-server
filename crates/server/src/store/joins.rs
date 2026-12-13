//! Join requests: a device without the account key asks the account's enrolled devices for it, and one of them
//! answers with a grant (the key sealed to the asking device) or a refusal (`docs/federated-sign-in.md` 4.3).
//!
//! Before an answer, the match code is set up in turn: the asking device commits to a nonce, one enrolled device (the
//! approver) gives its own nonce, then the asking device reveals its nonce. Each step happens once.

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use super::{db_int, from_db};
use crate::error::ApiResult;

/// How long a request waits for an answer.
pub const TTL_SECONDS: u64 = 10 * 60;
/// Answered or expired requests are kept this long, so that the asking device can still read its answer.
const KEEP_SECONDS: u64 = 24 * 60 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinState {
    Open,
    Granted,
    Denied,
}

impl JoinState {
    fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Granted => "granted",
            Self::Denied => "denied",
        }
    }

    fn parse(name: &str) -> Self {
        match name {
            "granted" => Self::Granted,
            "denied" => Self::Denied,
            _ => Self::Open,
        }
    }
}

#[derive(Clone, Debug)]
pub struct JoinRow {
    pub id: String,
    pub account_id: String,
    pub device_id: String,
    pub public_key: Vec<u8>,
    /// `SHA-256("sid-join-commit-v1" || 0 || public_key || requester_nonce)`, given with the request.
    pub commitment: Vec<u8>,
    /// The enrolled device that gave its nonce, the one-time X25519 key its grant will be sealed from, and the nonce.
    pub approver: Option<String>,
    pub approver_key: Option<Vec<u8>>,
    pub approver_nonce: Option<Vec<u8>>,
    /// The asking device's nonce, revealed after the approver's.
    pub requester_nonce: Option<Vec<u8>>,
    pub state: JoinState,
    pub sealed: Option<Vec<u8>>,
    pub key_proof: Option<Vec<u8>>,
    pub answered_by: Option<String>,
    pub created_at: u64,
    pub expires_at: u64,
}

impl JoinRow {
    /// What the protocol calls the request's state at `now`: an open request past its time has expired.
    pub fn shown_state(&self, now: u64) -> &'static str {
        match self.state {
            JoinState::Open if self.expires_at <= now => "expired",
            state => state.name(),
        }
    }

    pub fn is_open(&self, now: u64) -> bool {
        self.state == JoinState::Open && self.expires_at > now
    }

    /// How far the request has come, for waiting on it: 0 asked, 1 an approver gave its nonce, 2 the asking device
    /// revealed its nonce, 3 answered or expired.
    pub fn stage(&self, now: u64) -> u8 {
        if !self.is_open(now) {
            3
        } else if self.requester_nonce.is_some() {
            2
        } else if self.approver_nonce.is_some() {
            1
        } else {
            0
        }
    }
}

const COLUMNS: &str = "id, account_id, device_id, public_key, commitment, approver, approver_key, approver_nonce, \
    requester_nonce, state, sealed, key_proof, answered_by, created_at, expires_at";

fn read(row: &Row<'_>) -> rusqlite::Result<JoinRow> {
    Ok(JoinRow {
        id: row.get(0)?,
        account_id: row.get(1)?,
        device_id: row.get(2)?,
        public_key: row.get(3)?,
        commitment: row.get(4)?,
        approver: row.get(5)?,
        approver_key: row.get(6)?,
        approver_nonce: row.get(7)?,
        requester_nonce: row.get(8)?,
        state: JoinState::parse(&row.get::<_, String>(9)?),
        sealed: row.get(10)?,
        key_proof: row.get(11)?,
        answered_by: row.get(12)?,
        created_at: from_db(row.get(13)?),
        expires_at: from_db(row.get(14)?),
    })
}

pub fn insert(tx: &Transaction<'_>, join: &JoinRow) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO join_requests (id, account_id, device_id, public_key, commitment, state, created_at, expires_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, 'open', ?6, ?7)",
        params![
            join.id,
            join.account_id,
            join.device_id,
            join.public_key,
            join.commitment,
            db_int(join.created_at),
            db_int(join.expires_at)
        ],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, id: &str) -> ApiResult<Option<JoinRow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM join_requests WHERE id = ?1"),
            [id],
            read,
        )
        .optional()?)
}

/// The device's request that is still waiting, if any.
pub fn open_of_device(conn: &Connection, device: &str, now: u64) -> ApiResult<Option<JoinRow>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM join_requests WHERE device_id = ?1 AND state = 'open' AND expires_at > ?2 \
                 ORDER BY created_at DESC LIMIT 1"
            ),
            params![device, db_int(now)],
            read,
        )
        .optional()?)
}

/// The account's requests still waiting, oldest first.
pub fn open_of_account(conn: &Connection, account: &str, now: u64) -> ApiResult<Vec<JoinRow>> {
    let mut statement = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM join_requests WHERE account_id = ?1 AND state = 'open' AND expires_at > ?2 \
         ORDER BY created_at, id"
    ))?;
    let rows = statement.query_map(params![account, db_int(now)], read)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Since `since`: how many requests the account made, and how many of them were refused or ran out unanswered.
pub fn made_and_refused(
    conn: &Connection,
    account: &str,
    since: u64,
    now: u64,
) -> ApiResult<(usize, usize)> {
    let (made, refused): (i64, i64) = conn.query_row(
        "SELECT COUNT(*), \
                COALESCE(SUM(state = 'denied' OR (state = 'open' AND expires_at <= ?3)), 0) \
         FROM join_requests WHERE account_id = ?1 AND created_at >= ?2",
        params![account, db_int(since), db_int(now)],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok((made as usize, refused as usize))
}

/// The first enrolled device to look at the request gives its nonce; false when another did already or the request
/// is not open.
pub fn set_approver(
    tx: &Transaction<'_>,
    id: &str,
    approver: &str,
    key: &[u8],
    nonce: &[u8],
    now: u64,
) -> rusqlite::Result<bool> {
    Ok(tx.execute(
        "UPDATE join_requests SET approver = ?2, approver_key = ?3, approver_nonce = ?4 \
         WHERE id = ?1 AND state = 'open' AND expires_at > ?5 AND approver IS NULL",
        params![id, approver, key, nonce, db_int(now)],
    )? > 0)
}

/// The asking device reveals its nonce, once an approver gave one; false otherwise.
pub fn reveal(tx: &Transaction<'_>, id: &str, nonce: &[u8], now: u64) -> rusqlite::Result<bool> {
    Ok(tx.execute(
        "UPDATE join_requests SET requester_nonce = ?2 \
         WHERE id = ?1 AND state = 'open' AND expires_at > ?3 AND approver IS NOT NULL \
         AND requester_nonce IS NULL",
        params![id, nonce, db_int(now)],
    )? > 0)
}

/// Answers a request that is still waiting; false when it is not (answered already, expired, or not there).
pub fn answer(
    tx: &Transaction<'_>,
    id: &str,
    state: JoinState,
    grant: Option<(&[u8], &[u8])>,
    by: &str,
    now: u64,
) -> rusqlite::Result<bool> {
    let (sealed, proof) = grant.unzip();
    Ok(tx.execute(
        "UPDATE join_requests SET state = ?2, sealed = ?3, key_proof = ?4, answered_by = ?5, answered_at = ?6 \
         WHERE id = ?1 AND state = 'open' AND expires_at > ?6",
        params![id, state.name(), sealed, proof, by, db_int(now)],
    )? > 0)
}

/// Removes every request of the account (it starts over with new keys).
pub fn delete_of_account(tx: &Transaction<'_>, account: &str) -> rusqlite::Result<usize> {
    tx.execute("DELETE FROM join_requests WHERE account_id = ?1", [account])
}

/// Removes requests answered or expired more than a day ago.
pub fn prune(conn: &Connection, now: u64) -> ApiResult<usize> {
    let cutoff = db_int(now.saturating_sub(KEEP_SECONDS));
    Ok(conn.execute(
        "DELETE FROM join_requests WHERE expires_at < ?1 OR (state != 'open' AND answered_at < ?1)",
        [cutoff],
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::DatabaseLocation,
        db::Db,
        store::{
            accounts::{self, tests::sample},
            devices::{self, DeviceRow},
        },
    };

    fn request(id: &str, created_at: u64) -> JoinRow {
        JoinRow {
            id: id.into(),
            account_id: "a1".into(),
            device_id: "d2".into(),
            public_key: vec![2; 32],
            commitment: vec![3; 32],
            approver: None,
            approver_key: None,
            approver_nonce: None,
            requester_nonce: None,
            state: JoinState::Open,
            sealed: None,
            key_proof: None,
            answered_by: None,
            created_at,
            expires_at: created_at + TTL_SECONDS,
        }
    }

    #[tokio::test]
    async fn requests_go_through_their_steps_once_and_are_counted() {
        let db = Db::open(&DatabaseLocation::Memory).unwrap();
        db.run(|conn| {
            let tx = conn.transaction()?;
            accounts::insert(&tx, &sample("a1", "kim@example.com"))?;
            devices::insert(
                &tx,
                &DeviceRow {
                    id: "d2".into(),
                    account_id: "a1".into(),
                    name: "Phone".into(),
                    platform: "ios".into(),
                    public_key: vec![2; 32],
                    key_proof: None,
                    created_at: 0,
                    last_seen_at: 0,
                    push_provider: None,
                    push_token: None,
                    enrolled: false,
                },
            )?;
            insert(&tx, &request("j1", 1_000))?;
            insert(&tx, &request("j2", 1_100))?;
            tx.commit()?;
            assert_eq!(open_of_device(conn, "d2", 1_200)?.unwrap().id, "j2");
            assert_eq!(open_of_account(conn, "a1", 1_200)?.len(), 2);
            let tx = conn.transaction()?;
            // The asking device cannot reveal before an approver gave its nonce; a second approver is refused.
            assert!(!reveal(&tx, "j1", &[5; 32], 1_200)?);
            assert!(set_approver(&tx, "j1", "d1", &[1; 32], &[4; 32], 1_200)?);
            assert!(!set_approver(&tx, "j1", "d9", &[1; 32], &[9; 32], 1_200)?);
            assert!(reveal(&tx, "j1", &[5; 32], 1_200)?);
            assert!(!reveal(&tx, "j1", &[6; 32], 1_200)?);
            tx.commit()?;
            let stepped = get(conn, "j1")?.unwrap();
            assert_eq!(stepped.stage(1_200), 2);
            assert_eq!(stepped.approver.as_deref(), Some("d1"));
            let tx = conn.transaction()?;
            assert!(answer(
                &tx,
                "j1",
                JoinState::Granted,
                Some((&[7; 105], &[8; 32])),
                "d1",
                1_200
            )?);
            // An answered request takes no second answer.
            assert!(!answer(&tx, "j1", JoinState::Denied, None, "d1", 1_201)?);
            tx.commit()?;
            let granted = get(conn, "j1")?.unwrap();
            assert_eq!(granted.shown_state(1_300), "granted");
            assert_eq!(granted.stage(1_300), 3);
            assert_eq!(granted.sealed, Some(vec![7; 105]));
            // j2 runs out unanswered, and an expired request takes no answer either.
            let later = 1_100 + TTL_SECONDS + 1;
            assert_eq!(get(conn, "j2")?.unwrap().shown_state(later), "expired");
            let tx = conn.transaction()?;
            assert!(!answer(
                &tx,
                "j2",
                JoinState::Granted,
                Some((&[7; 105], &[8; 32])),
                "d1",
                later
            )?);
            tx.commit()?;
            assert_eq!(made_and_refused(conn, "a1", 0, later)?, (2, 1));
            assert_eq!(prune(conn, later + KEEP_SECONDS + 1)?, 2);
            Ok(())
        })
        .await
        .unwrap();
    }
}
