//! The read-only HTML page of the admin: groups and the latest reports.
//!
//! Plain HTML and a little inline CSS: no script, no font, no image, nothing fetched from
//! anywhere. Every value that came from a client is escaped.

use std::fmt::Write as _;

use crate::store::{Group, ReportSummary};

/// Text for an HTML text node or a quoted attribute.
pub fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// Text for a URL query value: everything but letters, digits and `-_.~` as `%XX`.
pub fn url_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// `2026-12-06 11:42:07Z` for a Unix time in seconds.
pub fn format_utc(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let time = seconds.rem_euclid(86_400);
    // Days since 1970-01-01 to a calendar date (Howard Hinnant's algorithm).
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        time / 3600,
        time % 3600 / 60,
        time % 60
    )
}

/// `812 B`, `3.4 KiB`, `20.0 MiB`.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

const STYLE: &str = "body{font:14px/1.45 system-ui,sans-serif;margin:2rem;color:#1b1b1f;background:#fff}\
h1{font-size:1.4rem}h2{font-size:1.1rem;margin-top:2rem}\
table{border-collapse:collapse;width:100%}th,td{text-align:left;padding:.3rem .6rem;border-bottom:1px solid #ddd;vertical-align:top}\
th{background:#f3f3f6}code,.mono{font:12px ui-monospace,monospace}.muted{color:#666}td.n{text-align:right}";

/// The page.
pub fn render(
    total_reports: u64,
    stored_bytes: u64,
    groups: &[Group],
    reports: &[ReportSummary],
) -> String {
    let mut page = String::with_capacity(16 * 1024);
    page.push_str(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"robots\" content=\"noindex\"><title>Sid crash reports</title><style>",
    );
    page.push_str(STYLE);
    page.push_str("</style></head><body><h1>Sid crash reports</h1>");
    let _ = write!(
        page,
        "<p class=\"muted\">Read-only. {total_reports} reports, {} of dumps stored. \
         JSON: <a href=\"/admin/reports\">reports</a>, <a href=\"/admin/groups\">groups</a>, \
         <a href=\"/admin/stats\">stats</a>. Deleting goes through the API.</p>",
        escape(&format_size(stored_bytes))
    );

    page.push_str(
        "<h2>Groups</h2><table><tr><th>Signature</th><th>What</th><th class=\"n\">Reports</th>\
         <th class=\"n\">Installs</th><th>First seen</th><th>Last seen</th><th>Versions</th></tr>",
    );
    for group in groups {
        let _ = write!(
            page,
            "<tr><td class=\"mono\"><a href=\"/admin/reports?signature={}\">{}</a></td><td>{}</td>\
             <td class=\"n\">{}</td><td class=\"n\">{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            url_encode(&group.signature),
            escape(&group.signature),
            escape(&group.signature_text),
            group.count,
            group.installs,
            escape(&format_utc(group.first_seen)),
            escape(&format_utc(group.last_seen)),
            escape(&group.versions.join(", ")),
        );
    }
    if groups.is_empty() {
        page.push_str("<tr><td colspan=\"7\" class=\"muted\">No reports yet.</td></tr>");
    }
    page.push_str("</table>");

    page.push_str(
        "<h2>Latest reports</h2><table><tr><th>Received (UTC)</th><th>Product</th><th>Version</th>\
         <th>Platform</th><th>Process</th><th>Signature</th><th class=\"n\">Size</th><th>Report</th></tr>",
    );
    for report in reports {
        let _ = write!(
            page,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td>\
             <td class=\"n\">{}</td><td class=\"mono\"><a href=\"/admin/reports/{id}\">{id}</a> \
             <a href=\"/admin/reports/{id}/minidump\">dump</a></td></tr>",
            escape(&format_utc(report.received_at)),
            escape(&report.product),
            escape(&report.version),
            escape(&report.platform),
            escape(&report.process_type),
            escape(&report.signature_text),
            escape(&format_size(report.size)),
            id = escape(&report.id),
        );
    }
    if reports.is_empty() {
        page.push_str("<tr><td colspan=\"8\" class=\"muted\">No reports yet.</td></tr>");
    }
    page.push_str("</table></body></html>");
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_is_escaped_everywhere_it_matters() {
        assert_eq!(
            escape(r#"<script>alert("x")</script> & 'y'"#),
            "&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt; &amp; &#39;y&#39;"
        );
        assert_eq!(escape("plain text"), "plain text");
        assert_eq!(url_encode("a b&c=d/é"), "a%20b%26c%3Dd%2F%C3%A9");
        assert_eq!(url_encode("abc-123_x.y~z"), "abc-123_x.y~z");
    }

    #[test]
    fn times_and_sizes_read_well() {
        assert_eq!(format_utc(0), "1970-01-01 00:00:00Z");
        assert_eq!(format_utc(86_399), "1970-01-01 23:59:59Z");
        assert_eq!(format_utc(1_800_000_000), "2027-01-15 08:00:00Z");
        assert_eq!(format_utc(1_709_164_800), "2024-02-29 00:00:00Z");
        assert_eq!(format_utc(951_782_400), "2000-02-29 00:00:00Z");
        assert_eq!(format_utc(-1), "1969-12-31 23:59:59Z");
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1536), "1.5 KiB");
        assert_eq!(format_size(20 << 20), "20.0 MiB");
        assert_eq!(format_size(5 << 30), "5.0 GiB");
    }

    fn hostile_report() -> ReportSummary {
        ReportSummary {
            seq: 1,
            id: "0123456789abcdef".into(),
            received_at: 1_800_000_000,
            key_label: "macos".into(),
            product: "<b>Sid</b>".into(),
            version: "1\"><script>x</script>".into(),
            platform: "Mac & PC".into(),
            process_type: "gpu'proc".into(),
            channel: String::new(),
            signature: "aaaabbbbccccdddd".into(),
            signature_text: "<img src=x onerror=alert(1)> | libcef+0x1".into(),
            size: 2048,
        }
    }

    #[test]
    fn the_page_escapes_what_clients_sent_and_has_no_script_or_external_reference() {
        let group = Group {
            signature: "a\"b".into(),
            signature_text: "<i>x</i>".into(),
            count: 3,
            installs: 2,
            first_seen: 100,
            last_seen: 200,
            versions: vec!["1.0".into(), "<2.0>".into()],
        };
        let html = render(1, 2048, &[group], &[hostile_report()]);
        for needle in ["<script", "<img", "<b>Sid", "<i>x", "onerror=alert(1)>"] {
            assert!(!html.contains(needle), "{needle} in {html}");
        }
        assert!(html.contains("&lt;b&gt;Sid&lt;/b&gt;"));
        assert!(html.contains("&lt;img src=x onerror=alert(1)&gt;"));
        assert!(html.contains("signature=a%22b"));
        assert!(html.contains("/admin/reports/0123456789abcdef/minidump"));
        assert!(!html.contains("http://") && !html.contains("https://"));
        assert!(html.contains("2.0 KiB"));
    }

    #[test]
    fn an_empty_page_says_so() {
        let html = render(0, 0, &[], &[]);
        assert_eq!(html.matches("No reports yet.").count(), 2);
    }
}
