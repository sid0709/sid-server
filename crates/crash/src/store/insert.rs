//! Storing a new report: the dump file first, then the row.

use std::{fs, sync::atomic::Ordering};

use axum::body::Bytes;
use sid_svc::rusqlite::{Connection, params};

use super::{NewReport, Store, StoreError, dump_path, files::write_dump};

impl Store {

    /// Stores the dump (once per distinct content) and the row.
    pub async fn insert(&self, report: NewReport, dump: Bytes) -> Result<(), StoreError> {
        let store = self.clone();
        self.db
            .run(move |conn| store.insert_now(conn, &report, &dump))
            .await?
    }

    fn insert_now(
        &self,
        conn: &Connection,
        report: &NewReport,
        dump: &[u8],
    ) -> Result<(), StoreError> {
        let path = dump_path(&self.dumps, &report.sha256);
        let created = write_dump(&path, dump)?;
        let size = i64::try_from(report.size).unwrap_or(i64::MAX);
        let inserted = conn.execute(
            "INSERT INTO reports (id, received_at, key_label, sha256, size, product, version, platform, \
             process_type, channel, client_hash, signature, signature_text, annotations) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                report.id,
                report.received_at,
                report.key_label,
                report.sha256,
                size,
                report.product,
                report.version,
                report.platform,
                report.process_type,
                report.channel,
                report.client_hash,
                report.signature,
                report.signature_text,
                report.annotations,
            ],
        );
        match inserted {
            Ok(_) => {
                let dump_bytes = if created { report.size } else { 0 };
                self.stored
                    .fetch_add(dump_bytes + report.row_bytes(), Ordering::Relaxed);
                self.rows.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
            Err(error) => {
                if created {
                    let _ = fs::remove_file(&path);
                }
                Err(error.into())
            }
        }
    }

}
