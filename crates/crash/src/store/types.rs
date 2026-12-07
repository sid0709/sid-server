//! The values that cross the store's API: what goes in and what comes out.

use serde::Serialize;

use super::ROW_OVERHEAD;

/// What the handler hands over for a new report.
#[derive(Clone, Debug)]
pub struct NewReport {
    pub id: String,
    pub received_at: i64,
    pub key_label: String,
    pub sha256: String,
    pub size: u64,
    pub product: String,
    pub version: String,
    pub platform: String,
    pub process_type: String,
    pub channel: String,
    pub client_hash: String,
    pub signature: String,
    pub signature_text: String,
    /// A JSON object.
    pub annotations: String,
}

impl NewReport {
    /// What the row costs the storage cap, without the dump: [`ROW_OVERHEAD`] and the bytes of
    /// every text it holds (the annotations above all).
    pub fn row_bytes(&self) -> u64 {
        [
            &self.annotations,
            &self.signature_text,
            &self.product,
            &self.version,
            &self.platform,
            &self.process_type,
            &self.channel,
            &self.key_label,
        ]
        .iter()
        .map(|text| text.len() as u64)
        .sum::<u64>()
            + ROW_OVERHEAD
    }

    /// What this report adds to the storage cap, counting its dump as new.
    pub fn charge(&self) -> u64 {
        self.size + self.row_bytes()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReportSummary {
    /// Grows with every report: the cursor of `before`.
    pub seq: i64,
    pub id: String,
    pub received_at: i64,
    pub key_label: String,
    pub product: String,
    pub version: String,
    pub platform: String,
    pub process_type: String,
    pub channel: String,
    pub signature: String,
    pub signature_text: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ReportDetail {
    #[serde(flatten)]
    pub summary: ReportSummary,
    pub sha256: String,
    pub client_hash: String,
    pub annotations: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Group {
    pub signature: String,
    pub signature_text: String,
    pub count: u64,
    /// Distinct installs (by the hashed client id; reports without one are not counted).
    pub installs: u64,
    pub first_seen: i64,
    pub last_seen: i64,
    pub versions: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ListFilter {
    /// At most this many (1 to 200; 0 means 50).
    pub limit: u32,
    /// Only reports with a `seq` below this.
    pub before: Option<i64>,
    pub signature: Option<String>,
    pub product: Option<String>,
    pub version: Option<String>,
    pub platform: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SweepReport {
    pub reports_removed: u64,
    pub files_removed: u64,
    pub orphans_removed: u64,
    pub temp_removed: u64,
    pub bytes_freed: u64,
}
