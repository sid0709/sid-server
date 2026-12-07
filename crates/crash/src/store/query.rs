//! The admin's reads: counts, lists, groups, details and dump bytes.

use super::*;

impl Store {

    pub async fn count(&self) -> Result<u64, StoreError> {
        Ok(self
            .reader
            .run(|conn| {
                conn.query_row("SELECT COUNT(*) FROM reports", [], |row| {
                    row.get::<_, i64>(0)
                })
            })
            .await??
            .try_into()
            .unwrap_or(0))
    }

    pub async fn get(&self, id: &str) -> Result<Option<ReportDetail>, StoreError> {
        let id = id.to_owned();
        Ok(self
            .reader
            .run(move |conn| {
                conn.query_row(
                    "SELECT seq, id, received_at, key_label, product, version, platform, process_type, \
                     channel, signature, signature_text, size, sha256, client_hash, annotations \
                     FROM reports WHERE id = ?1",
                    [id],
                    |row| {
                        let annotations: String = row.get(14)?;
                        Ok(ReportDetail {
                            summary: summary_from(row)?,
                            sha256: row.get(12)?,
                            client_hash: row.get(13)?,
                            annotations: serde_json::from_str(&annotations)
                                .unwrap_or(serde_json::Value::Null),
                        })
                    },
                )
                .optional()
            })
            .await??)
    }

    pub async fn list(&self, filter: ListFilter) -> Result<Vec<ReportSummary>, StoreError> {
        let limit = match filter.limit {
            0 => 50,
            n => n.min(200),
        };
        Ok(self
            .reader
            .run(move |conn| {
                let mut sql = String::from(
                    "SELECT seq, id, received_at, key_label, product, version, platform, process_type, \
                     channel, signature, signature_text, size FROM reports WHERE 1 = 1",
                );
                let mut args: Vec<Value> = Vec::new();
                if let Some(before) = filter.before {
                    sql.push_str(" AND seq < ?");
                    args.push(Value::Integer(before));
                }
                for (column, wanted) in [
                    ("signature", &filter.signature),
                    ("product", &filter.product),
                    ("version", &filter.version),
                    ("platform", &filter.platform),
                ] {
                    if let Some(wanted) = wanted {
                        sql.push_str(&format!(" AND {column} = ?"));
                        args.push(Value::Text(wanted.clone()));
                    }
                }
                sql.push_str(" ORDER BY seq DESC LIMIT ?");
                args.push(Value::Integer(i64::from(limit)));
                let mut statement = conn.prepare(&sql)?;
                let rows = statement.query_map(params_from_iter(args), summary_from)?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .await??)
    }

    /// Reports grouped by signature, the most recently seen group first (at most 200). A group
    /// shows the alphabetically first text of its reports (they are the same, except for the
    /// reasons that come after `unparsed`).
    pub async fn groups(&self) -> Result<Vec<Group>, StoreError> {
        Ok(self
            .reader
            .run(|conn| {
                let mut statement = conn.prepare(
                    "SELECT signature, MIN(signature_text), COUNT(*), \
                     COUNT(DISTINCT CASE WHEN client_hash <> '' THEN client_hash END), \
                     MIN(received_at), MAX(received_at), GROUP_CONCAT(DISTINCT version) \
                     FROM reports GROUP BY signature \
                     ORDER BY MAX(received_at) DESC, signature LIMIT 200",
                )?;
                let rows = statement.query_map([], |row| {
                    let versions: Option<String> = row.get(6)?;
                    Ok(Group {
                        signature: row.get(0)?,
                        signature_text: row.get(1)?,
                        count: row.get::<_, i64>(2)?.try_into().unwrap_or(0),
                        installs: row.get::<_, i64>(3)?.try_into().unwrap_or(0),
                        first_seen: row.get(4)?,
                        last_seen: row.get(5)?,
                        versions: versions
                            .unwrap_or_default()
                            .split(',')
                            .filter(|version| !version.is_empty())
                            .map(str::to_owned)
                            .collect(),
                    })
                })?;
                rows.collect::<Result<Vec<_>, _>>()
            })
            .await??)
    }

    /// The bytes of a report's minidump.
    pub async fn read_dump(&self, id: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let id = id.to_owned();
        let dumps = Arc::clone(&self.dumps);
        self.reader
            .run(move |conn| {
                let sha: Option<String> = conn
                    .query_row("SELECT sha256 FROM reports WHERE id = ?1", [id], |row| {
                        row.get(0)
                    })
                    .optional()?;
                match sha {
                    None => Ok(None),
                    Some(sha) => match fs::read(dump_path(&dumps, &sha)) {
                        Ok(bytes) => Ok(Some(bytes)),
                        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                        Err(error) => Err(StoreError::Io(error)),
                    },
                }
            })
            .await?
    }

}

fn summary_from(row: &rusqlite::Row<'_>) -> rusqlite::Result<ReportSummary> {
    Ok(ReportSummary {
        seq: row.get(0)?,
        id: row.get(1)?,
        received_at: row.get(2)?,
        key_label: row.get(3)?,
        product: row.get(4)?,
        version: row.get(5)?,
        platform: row.get(6)?,
        process_type: row.get(7)?,
        channel: row.get(8)?,
        signature: row.get(9)?,
        signature_text: row.get(10)?,
        size: row.get::<_, i64>(11)?.try_into().unwrap_or(0),
    })
}
