//! Removing reports: one by id, and the retention sweep in small steps.

use super::{
    files::{is_stale_file, list_dump_files, remove_empty_parents, remove_stale_files},
    open::{row_count, stored_bytes},
    *,
};

impl Store {

    /// Removes a report, and its dump when no other report shares it. False when there is none.
    pub async fn delete(&self, id: &str) -> Result<bool, StoreError> {
        let id = id.to_owned();
        let store = self.clone();
        self.db
            .run(move |conn| {
                let row: Option<(String, i64, i64)> = conn
                    .query_row(
                        &format!(
                            "SELECT sha256, size, {ROW_CHARGE_SQL} FROM reports WHERE id = ?1"
                        ),
                        [&id],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                    )
                    .optional()?;
                let Some((sha, size, charge)) = row else {
                    return Ok(false);
                };
                conn.execute("DELETE FROM reports WHERE id = ?1", [&id])?;
                store.forget_row(charge);
                store.remove_unreferenced(conn, &sha, size)?;
                Ok(true)
            })
            .await?
    }

    /// Takes one row, which cost `charge` bytes, off the counters.
    fn forget_row(&self, charge: i64) {
        let charge = u64::try_from(charge).unwrap_or(0);
        let _ = self
            .stored
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |now| {
                Some(now.saturating_sub(charge))
            });
        let _ = self
            .rows
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |now| {
                Some(now.saturating_sub(1))
            });
    }

    /// Removes rows older than `retention` (counted back from `now`, in Unix seconds), the dumps
    /// nothing refers to any more, files left behind by a crash between file and row, and stale
    /// temporary files.
    ///
    /// It works in small steps and lets the database go between them, so that a sweep over a
    /// large table or a large tree never holds up uploads for longer than one step.
    pub async fn sweep(&self, retention: Duration, now: i64) -> Result<SweepReport, StoreError> {
        let mut report = SweepReport::default();
        let cutoff = now.saturating_sub(i64::try_from(retention.as_secs()).unwrap_or(i64::MAX));

        // 1. Expired rows, a batch at a time.
        loop {
            let store = self.clone();
            let step = self
                .db
                .run(move |conn| store.expire_batch(conn, cutoff))
                .await??;
            report.reports_removed += step.rows;
            report.files_removed += step.files;
            report.bytes_freed += step.freed;
            if step.rows < SWEEP_BATCH as u64 {
                break;
            }
            tokio::time::sleep(BATCH_PAUSE).await;
        }

        // 2. Files that no row names: the tree is listed without the lock, and each batch of
        //    what was found is checked against the table under it.
        let dumps = Arc::clone(&self.dumps);
        let files = tokio::task::spawn_blocking(move || list_dump_files(&dumps))
            .await
            .map_err(|error| StoreError::Io(io::Error::other(error.to_string())))?;
        for chunk in files.chunks(ORPHAN_BATCH) {
            let (store, chunk) = (self.clone(), chunk.to_vec());
            let step = self
                .db
                .run(move |conn| store.remove_orphans(conn, &chunk))
                .await??;
            report.orphans_removed += step.orphans;
            report.temp_removed += step.temp;
            report.bytes_freed += step.freed;
            tokio::time::sleep(BATCH_PAUSE).await;
        }

        // 3. The stack-walking tool's stale copies (nothing else uses that directory).
        let tmp = Arc::clone(&self.tmp);
        report.temp_removed += tokio::task::spawn_blocking(move || remove_stale_files(&tmp))
            .await
            .unwrap_or(0);

        // 4. The counters are made again from the table, in one short step.
        let store = self.clone();
        self.db.run(move |conn| store.recount(conn)).await?;
        Ok(report)
    }

    /// Removes up to [`SWEEP_BATCH`] expired rows, and the dumps nothing else refers to.
    pub(super) fn expire_batch(&self, conn: &Connection, cutoff: i64) -> Result<Step, StoreError> {
        let removed: Vec<(String, i64, i64)> = {
            let mut statement = conn.prepare(&format!(
                "DELETE FROM reports WHERE seq IN (SELECT seq FROM reports WHERE received_at < ?1 \
                 ORDER BY received_at LIMIT {SWEEP_BATCH}) RETURNING sha256, size, {ROW_CHARGE_SQL}"
            ))?;
            statement
                .query_map([cutoff], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                .collect::<Result<_, _>>()?
        };
        let mut step = Step {
            rows: removed.len() as u64,
            ..Step::default()
        };
        let mut seen = std::collections::HashSet::new();
        for (sha, size, charge) in removed {
            self.forget_row(charge);
            if seen.insert(sha.clone()) && self.remove_unreferenced(conn, &sha, size)? {
                step.files += 1;
                step.freed += u64::try_from(size).unwrap_or(0);
            }
        }
        Ok(step)
    }

    /// Sets the counters from the table.
    fn recount(&self, conn: &Connection) {
        self.stored.store(stored_bytes(conn), Ordering::Relaxed);
        self.rows.store(row_count(conn), Ordering::Relaxed);
    }

    /// Removes the file of `sha` when no row refers to it. True when a file was removed.
    fn remove_unreferenced(
        &self,
        conn: &Connection,
        sha: &str,
        size: i64,
    ) -> Result<bool, StoreError> {
        let remaining: i64 = conn.query_row(
            "SELECT COUNT(*) FROM reports WHERE sha256 = ?1",
            [sha],
            |row| row.get(0),
        )?;
        if remaining > 0 || !is_sha256_hex(sha) {
            return Ok(false);
        }
        let path = dump_path(&self.dumps, sha);
        match fs::remove_file(&path) {
            Ok(()) => {
                let size = u64::try_from(size).unwrap_or(0);
                let _ = self
                    .stored
                    .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |now| {
                        Some(now.saturating_sub(size))
                    });
                remove_empty_parents(&path, &self.dumps);
                Ok(true)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    /// Of `files` (found in the dump tree a moment ago), removes the dumps no row names and the
    /// leftover temporary files. Runs under the database lock, so a file that an upload has just
    /// made is either already named by its row or not in the list.
    fn remove_orphans(&self, conn: &Connection, files: &[PathBuf]) -> Result<Step, StoreError> {
        let mut step = Step::default();
        for path in files {
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let removed = if let Some(sha) =
                name.strip_suffix(".dmp").filter(|sha| is_sha256_hex(sha))
            {
                let used: bool = conn
                    .query_row(
                        "SELECT EXISTS (SELECT 1 FROM reports WHERE sha256 = ?1)",
                        [sha],
                        |row| row.get(0),
                    )
                    .unwrap_or(true);
                let size = fs::metadata(path).map_or(0, |meta| meta.len());
                if !used && fs::remove_file(path).is_ok() {
                    step.orphans += 1;
                    step.freed += size;
                    true
                } else {
                    false
                }
            } else if name.ends_with(".tmp") && is_stale_file(path) && fs::remove_file(path).is_ok()
            {
                step.temp += 1;
                true
            } else {
                false
            };
            if removed {
                remove_empty_parents(path, &self.dumps);
            }
        }
        Ok(step)
    }

}

/// What one step of the sweep did.
#[derive(Default)]
pub(super) struct Step {
    pub(super) rows: u64,
    pub(super) files: u64,
    orphans: u64,
    temp: u64,
    freed: u64,
}
